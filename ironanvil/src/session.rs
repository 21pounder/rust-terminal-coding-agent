use crate::{client::Message, tools::write_text};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

#[derive(Deserialize)]
struct LegacyState {
    cwd: PathBuf,
    model: String,
    messages: Vec<Message>,
}

#[derive(Serialize, Deserialize)]
pub struct State {
    pub id: Uuid,
    pub cwd: PathBuf,
    pub provider: String,
    pub model: String,
    pub messages: Vec<Message>,
    pub summary: Option<String>,
    #[serde(default)]
    pub todos: Value,
    updated_ms: u128,
}

pub struct Session {
    file: PathBuf,
    _lock: File,
    pub state: State,
}

impl Session {
    pub fn open(
        home: &Path,
        cwd: &Path,
        resume: Option<Option<Uuid>>,
        provider: &str,
        model: &str,
    ) -> Result<Self> {
        let dir = home.join("sessions");
        fs::create_dir_all(&dir)?;
        let id = match resume {
            None => Uuid::new_v4(),
            Some(Some(id)) => id,
            Some(None) => {
                list(home, cwd)?
                    .first()
                    .context("No session found for this directory")?
                    .id
            }
        };
        let file = dir.join(format!("{id}.json"));
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join(format!("{id}.lock")))?;
        lock.try_lock().context("This session is already open")?;
        let mut state = if resume.is_some() {
            let state: State =
                serde_json::from_slice(&fs::read(&file).context("Cannot find session")?)?;
            ensure!(
                state.id == id && state.cwd == cwd,
                "Session belongs to a different workspace"
            );
            state
        } else {
            State {
                id,
                cwd: cwd.to_owned(),
                provider: provider.into(),
                model: model.into(),
                messages: Vec::new(),
                summary: None,
                todos: Value::Null,
                updated_ms: 0,
            }
        };
        recover(&mut state.messages);
        Ok(Self {
            file,
            _lock: lock,
            state,
        })
    }

    pub fn save(&mut self) -> Result<()> {
        self.state.updated_ms = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
        write_text(&self.file, &serde_json::to_string(&self.state)?).context("Cannot save session")
    }
}

pub fn list(home: &Path, cwd: &Path) -> Result<Vec<State>> {
    let entries = match fs::read_dir(home.join("sessions")) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err.into()),
    };
    let mut states = Vec::new();
    for entry in entries {
        let file = entry?.path();
        if file.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let Ok(state) = serde_json::from_slice::<State>(&fs::read(file)?) else {
            continue;
        };
        if state.cwd == cwd {
            states.push(state);
        }
    }
    states.sort_by_key(|state| std::cmp::Reverse((state.updated_ms, state.id)));
    Ok(states)
}

pub fn import(home: &Path, cwd: &Path, file: &Path) -> Result<Uuid> {
    let legacy: LegacyState = serde_json::from_slice(&fs::read(file)?)
        .context("Expected an Anvil v2 state.json with text-only messages")?;
    ensure!(
        legacy.cwd.canonicalize()? == cwd,
        "Run the import from the session's original workspace"
    );
    ensure!(
        !legacy.model.is_empty(),
        "The imported session is missing its model"
    );
    let mut session = Session::open(home, cwd, None, "", &legacy.model)?;
    session.state.messages = legacy
        .messages
        .into_iter()
        .filter(|message| message.role != "system")
        .collect();
    recover(&mut session.state.messages);
    session.save()?;
    Ok(session.state.id)
}

pub(crate) fn recover(messages: &mut Vec<Message>) {
    let Some(index) = messages.iter().rposition(|m| m.role == "assistant") else {
        return;
    };
    if messages[index + 1..].iter().any(|m| m.role != "tool") {
        return;
    }
    let answered: HashSet<&str> = messages[index + 1..]
        .iter()
        .filter_map(|m| m.tool_call_id.as_deref())
        .collect();
    let missing: Vec<_> = messages[index]
        .tool_calls
        .iter()
        .filter(|call| !answered.contains(call.id.as_str()))
        .map(|call| {
            let mut message = Message::text(
                "tool",
                "Tool interrupted. Its effects are unknown. Inspect the workspace before retrying.",
            );
            message.tool_call_id = Some(call.id.clone());
            message
        })
        .collect();
    messages.extend(missing);
}
