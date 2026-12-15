use crate::client::Call;
use anyhow::{bail, ensure, Context, Result};
use globset::GlobBuilder;
use ignore::WalkBuilder;
use regex::RegexBuilder;
use serde_json::{json, Value};
use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    fs::{self, File},
    hash::{Hash, Hasher},
    io::{self, IsTerminal, Read, Write},
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncReadExt};

const OUTPUT_LIMIT: usize = 24_000;
const FILE_LIMIT: u64 = 2 * 1024 * 1024;

pub struct Tools {
    pub cwd: PathBuf,
    pub roots: Vec<PathBuf>,
    pub allow: Vec<String>,
    pub prompt: bool,
    pub allow_writes: bool,
    pub todos: Value,
    pub skills: crate::skills::Skills,
    pub mcp: crate::mcp::Mcp,
    pub allow_mcp: Vec<String>,
    pub read_versions: HashMap<PathBuf, u64>,
    pub lock_dir: PathBuf,
}

pub fn schema(include_skills: bool) -> Vec<Value> {
    let mut entries = vec![
        ("Read", "Read UTF-8 text with line numbers", json!({"file_path":{"type":"string"},"offset":{"type":"integer","minimum":1},"limit":{"type":"integer","minimum":1}}), vec!["file_path"]),
        ("Glob", "Find workspace files by glob relative to path", json!({"pattern":{"type":"string"},"path":{"type":"string"}}), vec!["pattern"]),
        ("Grep", "Search UTF-8 workspace files by Rust regex", json!({"pattern":{"type":"string"},"path":{"type":"string"},"glob":{"type":"string"}}), vec!["pattern"]),
        ("Write", "Create a UTF-8 file or replace a previously read file", json!({"file_path":{"type":"string"},"content":{"type":"string"}}), vec!["file_path","content"]),
        ("Edit", "Replace an exact string in a previously read file", json!({"file_path":{"type":"string"},"old_string":{"type":"string"},"new_string":{"type":"string"},"replace_all":{"type":"boolean"}}), vec!["file_path","old_string","new_string"]),
        ("Bash", "Run a local development command in the workspace, using PowerShell on Windows and sh elsewhere", json!({"command":{"type":"string"},"timeout_ms":{"type":"integer","minimum":1,"maximum":300000}}), vec!["command"]),
        ("TodoWrite", "Replace the task checklist", json!({"todos":{"type":"array","items":{"type":"object","properties":{"content":{"type":"string"},"status":{"enum":["pending","in_progress","completed"]}},"required":["content","status"]}}}), vec!["todos"]),
        ("AskUserQuestion", "Ask the user a short question during an interactive session", json!({"question":{"type":"string"}}), vec!["question"]),
    ];
    if include_skills {
        entries.push((
            "Skill",
            "Load the instructions for a skill listed in the catalog",
            json!({"name":{"type":"string"}}),
            vec!["name"],
        ));
    }
    entries.into_iter()
    .map(|(name, description, props, required)| json!({
        "type":"function","function":{"name":name,"description":description,
        "parameters":{"type":"object","properties":props,"required":required,"additionalProperties":false}}
    }))
    .collect()
}

impl Tools {
    pub async fn execute(&mut self, call: &Call) -> (bool, String) {
        eprintln!("[{}]", printable(&call.function.name));
        match self.run(call).await {
            Ok(output) => (true, bounded(output)),
            Err(err) => (false, bounded(format!("Tool error: {err:#}"))),
        }
    }

    async fn run(&mut self, call: &Call) -> Result<String> {
        let args: Value =
            serde_json::from_str(&call.function.arguments).context("Invalid tool arguments")?;
        ensure!(args.is_object(), "Expected a JSON object");
        match call.function.name.as_str() {
            "Read" => {
                let path = self.resolve(field(&args, "file_path")?, false)?;
                let offset = number(&args, "offset", 1, usize::MAX as u64)? as usize;
                let limit = number(&args, "limit", 200, 2_000)? as usize;
                let contents = read_text(&path)?;
                self.read_versions.insert(path, fingerprint(&contents));
                Ok(read_lines(&contents, offset, limit))
            }
            "Glob" | "Grep" => self.search(&call.function.name, &args),
            "Write" => {
                let requested = field(&args, "file_path")?;
                let path = self.resolve(requested, true)?;
                let content = field(&args, "content")?;
                ensure!(content.len() as u64 <= FILE_LIMIT, "File exceeds 2 MiB");
                self.approve("Write", &path.display().to_string(), self.allow_writes)?;
                let _lock = self.lock(&path)?;
                ensure!(
                    path == self.resolve(requested, true)?,
                    "Path changed before write"
                );
                let exists = path.try_exists()?;
                if exists {
                    self.check_version(&path, &read_text(&path)?)?;
                }
                atomic_write(&path, content, exists)?;
                self.read_versions.insert(path, fingerprint(content));
                Ok(format!("Wrote {} bytes", content.len()))
            }
            "Edit" => {
                let requested = field(&args, "file_path")?;
                let path = self.resolve(requested, false)?;
                let original = read_text(&path)?;
                self.check_version(&path, &original)?;
                let old = field(&args, "old_string")?;
                let new = field(&args, "new_string")?;
                let replace_all = optional_bool(&args, "replace_all")?;
                ensure!(!old.is_empty(), "old_string cannot be empty");
                let count = original.matches(old).count();
                ensure!(count == 1 || (count > 0 && replace_all),
                    "Found {count} matches for old_string. Read the file and provide a unique exact match, or set replace_all.");
                let size = (original.len() - count * old.len())
                    .saturating_add(count.saturating_mul(new.len()));
                ensure!(size as u64 <= FILE_LIMIT, "File would exceed 2 MiB");
                self.approve("Edit", &path.display().to_string(), self.allow_writes)?;
                let _lock = self.lock(&path)?;
                ensure!(
                    self.resolve(requested, false)? == path && read_text(&path)? == original,
                    "File changed before edit"
                );
                let content = original.replace(old, new);
                write_text(&path, &content)?;
                self.read_versions.insert(path, fingerprint(&content));
                Ok(format!("Replaced {count} occurrence(s)"))
            }
            "Bash" => {
                ensure!(
                    args.as_object().expect("validated object").keys()
                        .all(|key| matches!(key.as_str(), "command" | "description" | "timeout_ms")),
                    "Bash supports only foreground execution with command, description and timeout_ms"
                );
                let command = field(&args, "command")?;
                ensure!(!command.trim().is_empty(), "Expected a command");
                let timeout = number(&args, "timeout_ms", 120_000, 300_000)?;
                let approved = self.allow.iter().any(|rule| rule == command);
                self.approve("Bash", command, approved)?;
                run_command(&self.cwd, command, Duration::from_millis(timeout)).await
            }
            "TodoWrite" => {
                let todos = args["todos"].as_array().context("todos must be an array")?;
                for todo in todos {
                    field(todo, "content")?;
                    ensure!(
                        matches!(
                            todo["status"].as_str(),
                            Some("pending" | "in_progress" | "completed")
                        ),
                        "Invalid todo status"
                    );
                }
                self.todos = args["todos"].clone();
                Ok(format!("Updated {} task(s)", todos.len()))
            }
            "AskUserQuestion" => {
                ensure!(self.prompt, "Interactive input is unavailable");
                let answer = ask(&printable(field(&args, "question")?))?;
                ensure!(!answer.is_empty(), "The user did not provide an answer");
                Ok(answer)
            }
            "Skill" => crate::skills::invoke(&self.skills, field(&args, "name")?, false)
                .context("Unknown or user-only skill"),
            name if self.mcp.contains(name) => {
                ensure!(
                    args.to_string().len() <= OUTPUT_LIMIT,
                    "MCP arguments exceed the approval display limit"
                );
                self.approve(
                    name,
                    &args.to_string(),
                    self.allow_mcp.iter().any(|rule| rule == name),
                )?;
                self.mcp.call(name, args).await
            }
            name => bail!("Unknown tool {name:?}"),
        }
    }

    fn lock(&self, path: &Path) -> Result<File> {
        fs::create_dir_all(&self.lock_dir)?;
        let key = uuid::Uuid::new_v5(
            &uuid::Uuid::NAMESPACE_URL,
            path.as_os_str().as_encoded_bytes(),
        );
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.lock_dir.join(key.to_string()))?;
        lock.try_lock()
            .context("Another IronAnvil session is modifying this file")?;
        Ok(lock)
    }

    fn check_version(&self, path: &Path, contents: &str) -> Result<()> {
        ensure!(
            self.read_versions.get(path) == Some(&fingerprint(contents)),
            "Read the current version of this file before replacing it"
        );
        Ok(())
    }

    fn approve(&self, tool: &str, target: &str, allowed: bool) -> Result<()> {
        if allowed
            || (self.prompt
                && ask(&format!("{tool} {} [y/N]", printable(target)))?.eq_ignore_ascii_case("y"))
        {
            return Ok(());
        }
        bail!("Permission denied")
    }

    fn resolve(&self, input: &str, may_create: bool) -> Result<PathBuf> {
        let candidate = self.cwd.join(input);
        ensure!(
            !protected(&candidate),
            "Access to credential or internal files is denied"
        );
        let path = match candidate.canonicalize() {
            Ok(path) => path,
            Err(err) if may_create && err.kind() == io::ErrorKind::NotFound => {
                ensure!(
                    candidate
                        .symlink_metadata()
                        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound),
                    "Cannot replace an unresolved link"
                );
                let parent = candidate
                    .parent()
                    .context("No parent directory")?
                    .canonicalize()?;
                parent.join(candidate.file_name().context("No file name")?)
            }
            Err(err) => return Err(err).context("Cannot resolve workspace path"),
        };
        ensure!(
            self.roots.iter().any(|root| path.starts_with(root)) && !protected(&path),
            "Path is outside the allowed workspace or is protected"
        );
        Ok(path)
    }

    fn search(&self, tool: &str, args: &Value) -> Result<String> {
        let root = self.resolve(optional_string(args, "path")?.unwrap_or("."), false)?;
        let glob = if tool == "Glob" {
            Some(field(args, "pattern")?)
        } else {
            optional_string(args, "glob")?
        };
        let matcher = glob
            .map(|pattern| GlobBuilder::new(pattern).literal_separator(true).build())
            .transpose()?
            .map(|g| g.compile_matcher());
        let pattern = if tool == "Grep" {
            Some(
                RegexBuilder::new(field(args, "pattern")?)
                    .size_limit(2 * 1024 * 1024)
                    .build()?,
            )
        } else {
            None
        };
        let mut output = String::new();
        let mut visited_bytes = 0;
        let mut matches = 0;
        for (index, entry) in WalkBuilder::new(&root)
            .follow_links(false)
            .sort_by_file_path(|a, b| a.cmp(b))
            .filter_entry(|e| !protected(e.path()))
            .build()
            .enumerate()
        {
            if index >= 50_000 {
                output.push_str("[search limit reached]\n");
                break;
            }
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                continue;
            }
            let relative = if root.is_file() {
                Path::new(root.file_name().unwrap())
            } else {
                entry.path().strip_prefix(&root)?
            };
            let matched_path = if tool == "Grep" {
                Path::new(entry.file_name())
            } else {
                relative
            };
            if matcher.as_ref().is_some_and(|g| !g.is_match(matched_path)) {
                continue;
            }
            let display = entry
                .path()
                .strip_prefix(&self.cwd)
                .unwrap_or(entry.path())
                .display();
            if let Some(pattern) = &pattern {
                let Ok(text) = read_text(entry.path()) else {
                    continue;
                };
                visited_bytes += text.len();
                for (index, line) in text
                    .lines()
                    .enumerate()
                    .filter(|(_, line)| pattern.is_match(line))
                {
                    output.push_str(&format!("{display}:{}: {line}\n", index + 1));
                    matches += 1;
                    if matches >= 100 || output.len() >= OUTPUT_LIMIT {
                        break;
                    }
                }
            } else {
                output.push_str(&format!("{display}\n"));
                matches += 1;
            }
            if matches >= 100 || output.len() >= OUTPUT_LIMIT || visited_bytes > 32 * 1024 * 1024 {
                output.push_str("[search limit reached]\n");
                break;
            }
        }
        Ok(if output.is_empty() {
            "No matches".into()
        } else {
            output
        })
    }
}

fn read_lines(contents: &str, offset: usize, limit: usize) -> String {
    let mut output = String::new();
    for (index, line) in contents.lines().enumerate().skip(offset - 1) {
        let preview: String = line.chars().take(2000).collect();
        let suffix = if preview.len() < line.len() {
            " [line truncated]"
        } else {
            ""
        };
        if index - (offset - 1) >= limit || output.len() + preview.len() > OUTPUT_LIMIT - 128 {
            output.push_str(&format!("[continue with offset {}]\n", index + 1));
            break;
        }
        output.push_str(&format!("{}: {preview}{suffix}\n", index + 1));
    }
    output
}

pub fn ask(prompt: &str) -> Result<String> {
    ensure!(
        io::stdin().is_terminal(),
        "Interactive input is unavailable"
    );
    eprint!("{prompt} ");
    io::stderr().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim().to_owned())
}

pub fn printable(text: &str) -> String {
    let mut clean = String::new();
    for ch in text.chars() {
        if ch.is_control() || matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            clean.extend(ch.escape_default());
        } else {
            clean.push(ch);
        }
    }
    clean
}

pub fn read_text(path: &Path) -> Result<String> {
    ensure!(fs::metadata(path)?.is_file(), "Expected a regular file");
    let mut bytes = Vec::new();
    File::open(path)?
        .take(FILE_LIMIT + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= FILE_LIMIT && !bytes.contains(&0),
        "Expected a text file up to 2 MiB"
    );
    Ok(String::from_utf8(bytes)?)
}

fn protected(path: &Path) -> bool {
    path.components().any(|part| match part {
        Component::Normal(part) => {
            let name = part.to_string_lossy().to_ascii_lowercase();
            matches!(
                name.as_str(),
                ".git" | ".ssh" | ".aws" | ".env" | ".npmrc" | ".netrc" | ".ironanvil"
            ) || (name.starts_with(".env.")
                && !matches!(name.as_str(), ".env.example" | ".env.sample"))
        }
        _ => false,
    })
}

pub fn write_text(path: &Path, text: &str) -> Result<()> {
    atomic_write(path, text, true)
}

fn atomic_write(path: &Path, text: &str, replace: bool) -> Result<()> {
    let original = match fs::metadata(path) {
        Ok(metadata) => {
            ensure!(
                metadata.is_file() && !metadata.permissions().readonly(),
                "Expected a writable regular file"
            );
            Some(metadata.permissions())
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err.into()),
    };
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().context("No parent directory")?)?;
    if let Some(permissions) = original {
        temp.as_file().set_permissions(permissions)?;
    }
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    if replace {
        temp.persist(path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}

fn fingerprint(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn field<'a>(args: &'a Value, name: &str) -> Result<&'a str> {
    args[name]
        .as_str()
        .with_context(|| format!("Expected string field {name}"))
}

fn optional_string<'a>(args: &'a Value, name: &str) -> Result<Option<&'a str>> {
    args.get(name).map(|_| field(args, name)).transpose()
}

fn optional_bool(args: &Value, name: &str) -> Result<bool> {
    args.get(name).map_or(Ok(false), |v| {
        v.as_bool()
            .with_context(|| format!("Expected boolean field {name}"))
    })
}

fn number(args: &Value, name: &str, default: u64, max: u64) -> Result<u64> {
    args.get(name).map_or(Ok(default), |v| {
        v.as_u64()
            .filter(|n| (1..=max).contains(n))
            .with_context(|| format!("Expected {name} between 1 and {max}"))
    })
}

fn bounded(mut output: String) -> String {
    if output.len() > OUTPUT_LIMIT {
        let mut end = OUTPUT_LIMIT;
        while !output.is_char_boundary(end) {
            end -= 1;
        }
        output.truncate(end);
        output.push_str("\n[output truncated]");
    }
    output
}

async fn capture(mut reader: impl AsyncRead + Unpin) -> io::Result<String> {
    let mut buffer = [0; 4096];
    let mut output = Vec::new();
    let mut truncated = false;
    loop {
        let len = reader.read(&mut buffer).await?;
        if len == 0 {
            break;
        }
        let keep = len.min(OUTPUT_LIMIT.saturating_sub(output.len()));
        output.extend_from_slice(&buffer[..keep]);
        truncated |= keep < len;
    }
    let mut output = String::from_utf8_lossy(&output).into_owned();
    if truncated {
        output.push_str("\n[output truncated]");
    }
    Ok(output)
}

async fn run_command(cwd: &Path, command: &str, timeout: Duration) -> Result<String> {
    let mut shell = if cfg!(windows) {
        let mut shell = tokio::process::Command::new("powershell.exe");
        shell.args(["-NoProfile", "-NonInteractive", "-Command"]);
        shell
    } else {
        let mut shell = tokio::process::Command::new("sh");
        shell.arg("-c");
        shell
    };
    remove_secret_env(&mut shell);
    let mut child = shell
        .arg(command)
        .current_dir(cwd)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().context("Missing stdout pipe")?;
    let stderr = child.stderr.take().context("Missing stderr pipe")?;
    let (status, stdout, stderr) = tokio::time::timeout(timeout, async {
        tokio::try_join!(child.wait(), capture(stdout), capture(stderr))
    })
    .await
    .context("Command timed out")??;
    let output = format!("{status}\n{stdout}\n{stderr}");
    if status.success() {
        Ok(output)
    } else {
        bail!("{}", bounded(output))
    }
}

pub fn remove_secret_env(shell: &mut tokio::process::Command) {
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.contains("API_KEY")
            || name.contains("TOKEN")
            || name.contains("SECRET")
            || name.contains("PASSWORD")
        {
            shell.env_remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Function;

    #[tokio::test]
    async fn write_detects_a_change_since_read() {
        let temp = tempfile::tempdir().unwrap();
        let cwd = temp.path().canonicalize().unwrap();
        let path = cwd.join("note.txt");
        fs::write(&path, "original").unwrap();
        let mut tools = Tools {
            cwd: cwd.clone(),
            roots: vec![cwd.clone()],
            allow: Vec::new(),
            prompt: false,
            allow_writes: true,
            todos: Value::Null,
            skills: Default::default(),
            mcp: Default::default(),
            allow_mcp: Vec::new(),
            read_versions: Default::default(),
            lock_dir: cwd.join("locks"),
        };
        let call = |name: &str, args: Value| Call {
            id: name.into(),
            kind: "function".into(),
            function: Function {
                name: name.into(),
                arguments: args.to_string(),
            },
        };
        assert!(tools
            .run(&call("Read", json!({"file_path":"note.txt"})))
            .await
            .is_ok());
        fs::write(&path, "changed elsewhere").unwrap();
        let err = tools
            .run(&call(
                "Write",
                json!({"file_path":"note.txt","content":"replacement"}),
            ))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Read the current version"));
        assert_eq!(fs::read_to_string(path).unwrap(), "changed elsewhere");
    }
}
