//! Ink owns the terminal. Its Rust child exchanges newline-delimited JSON over pipes.
use crate::{agent::Agent, dispatch, session, skills::Commands, tools::printable};
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    sync::{mpsc, oneshot},
};

pub fn launch(home: &Path) -> Result<()> {
    let entry = frontend(home)?;
    let status = Command::new("node")
        .arg(entry)
        .arg(env::current_exe()?)
        .args(env::args_os().skip(1))
        .status()
        .context("Interactive mode requires Node.js 22 or newer")?;
    ensure!(status.success(), "Ink exited with {status}");
    Ok(())
}

// cargo install ships a single executable. Cache the pinned frontend separately from
// the project being edited. A failed or concurrent install never exposes a partial tree.
fn frontend(home: &Path) -> Result<PathBuf> {
    let manifest = include_str!("../tui/package.json");
    let lock = include_str!("../tui/package-lock.json");
    let app = include_str!("../tui/app.mjs");
    let keyboard = include_str!("../tui/keyboard.mjs");
    let source = [manifest, lock, app, keyboard].concat();
    let version = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, source.as_bytes());
    let root = home.join("tui");
    fs::create_dir_all(&root)?;
    let deps = root.join(version.to_string());
    let entry = deps.join("app.mjs");
    if !entry.is_file() {
        eprintln!("Installing IronAnvil's Ink dependencies with npm…");
        let stage = tempfile::tempdir_in(&root)?;
        fs::write(stage.path().join("package.json"), manifest)?;
        fs::write(stage.path().join("package-lock.json"), lock)?;
        fs::write(stage.path().join("app.mjs"), app)?;
        fs::write(stage.path().join("keyboard.mjs"), keyboard)?;
        let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
        let status = Command::new(npm)
            .args([
                "ci",
                "--ignore-scripts",
                "--no-audit",
                "--no-fund",
                "--prefer-offline",
            ])
            .current_dir(stage.path())
            .status()
            .context("Interactive mode requires Node.js 22 or newer and npm")?;
        ensure!(status.success(), "Failed to install Ink dependencies");
        if let Err(err) = fs::rename(stage.path(), &deps) {
            if !entry.is_file() {
                return Err(err.into());
            }
        }
    }
    Ok(entry)
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Input {
    Submit { text: String },
    Answer { id: u64, text: String },
    Cancel,
    Exit,
}

pub struct Prompt {
    label: String,
    confirm: bool,
    reply: oneshot::Sender<String>,
}

#[derive(Default)]
pub struct Ui(Option<mpsc::UnboundedSender<Prompt>>);

impl Ui {
    pub fn new(interactive: bool) -> (Self, mpsc::UnboundedReceiver<Prompt>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self(interactive.then_some(tx)), rx)
    }

    pub fn interactive(&self) -> bool {
        self.0.is_some()
    }

    pub fn notice(&self, text: impl AsRef<str>) {
        if self.interactive() {
            let _ = emit(json!({"type":"notice","text":text.as_ref()}));
        } else {
            eprintln!("{}", text.as_ref());
        }
    }

    pub fn chunk(&self, text: &str) -> Result<()> {
        if self.interactive() {
            emit(json!({"type":"chunk","text":text}))
        } else {
            print!("{text}");
            Ok(io::stdout().flush()?)
        }
    }

    pub fn end_message(&self) -> Result<()> {
        if self.interactive() {
            emit(json!({"type":"end"}))
        } else {
            println!();
            Ok(())
        }
    }

    pub async fn ask(&self, label: String, confirm: bool) -> Result<String> {
        let tx = self
            .0
            .as_ref()
            .context("Interactive input is unavailable")?;
        let (reply, answer) = oneshot::channel();
        tx.send(Prompt {
            label,
            confirm,
            reply,
        })
        .map_err(|_| anyhow::anyhow!("Ink disconnected"))?;
        answer.await.context("Question cancelled")
    }
}

fn emit(event: Value) -> Result<()> {
    Ok(writeln!(io::stdout().lock(), "{event}")?)
}

pub async fn run(
    agent: &mut Agent,
    commands: &Commands,
    mut prompts: mpsc::UnboundedReceiver<Prompt>,
) -> Result<()> {
    let mut input = BufReader::new(tokio::io::stdin()).lines();
    let mut prompt_id = 0u64;
    emit(json!({"type":"session","id":agent.session.state.id,"model":agent.client.model}))?;
    loop {
        emit(json!({"type":"ready","model":agent.client.model}))?;
        let Some(line) = input.next_line().await? else {
            return Ok(());
        };
        let text = match serde_json::from_str(&line)? {
            Input::Submit { text } => text,
            Input::Exit => return Ok(()),
            _ => continue,
        };
        let text = text.trim();
        if matches!(text, "/quit" | "/exit") {
            return Ok(());
        }
        if text.is_empty() {
            continue;
        }
        let outcome = {
            let operation = dispatch(agent, commands, text);
            tokio::pin!(operation);
            let mut waiting = None;
            loop {
                tokio::select! {
                    result = &mut operation => break Some(result),
                    Some(prompt) = prompts.recv() => {
                        if prompt.reply.is_closed() {
                            continue;
                        }
                        prompt_id += 1;
                        emit(json!({"type":"prompt","id":prompt_id,"label":prompt.label,"confirm":prompt.confirm}))?;
                        waiting = Some(prompt.reply);
                    }
                    line = input.next_line() => {
                        let Some(line) = line? else { return Ok(()) };
                        match serde_json::from_str(&line)? {
                            Input::Answer { id, text } if id == prompt_id => {
                                if let Some(reply) = waiting.take() {
                                    let _ = reply.send(text.trim().to_owned());
                                }
                            }
                            Input::Answer { .. } => continue,
                            Input::Cancel => break None,
                            Input::Exit => return Ok(()),
                            Input::Submit { .. } => bail!("Unexpected submission during a turn"),
                        }
                    }
                }
            }
        };
        match outcome {
            Some(Ok(())) => {}
            Some(Err(error)) => agent.tools.ui.notice(printable(&format!("{error:#}"))),
            None => {
                // Dropping the turn stops streaming and releases any pending approval.
                // Fill missing tool results before a new request can reuse this history.
                session::recover(&mut agent.session.state.messages);
                agent.session.save()?;
                agent.tools.ui.notice("Interrupted");
            }
        }
    }
}
