use crate::tools::read_text;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
struct Metadata {
    name: String,
    description: String,
    disable_model_invocation: bool,
    user_invocable: Option<bool>,
}

pub struct Skill {
    path: PathBuf,
    metadata: Metadata,
    body: String,
}

pub type Skills = BTreeMap<String, Skill>;
pub type Commands = BTreeMap<String, String>;

pub fn load(home: &Path, cwd: &Path) -> Skills {
    let mut skills = Skills::new();
    for location in locations(home, cwd, "skills") {
        let Ok(root) = location.canonicalize() else {
            continue;
        };
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        let mut candidates: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        candidates.sort();
        for entry in candidates {
            let path = if entry.is_dir() {
                entry.join("SKILL.md")
            } else if entry.extension().is_some_and(|ext| ext == "md") {
                entry.clone()
            } else {
                continue;
            };
            let Some(slug) = entry.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            if !slug
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
            {
                continue;
            }
            let Ok(path) = path.canonicalize() else {
                continue;
            };
            if !path.starts_with(&root) {
                continue;
            }
            let Ok(raw) = read_text(&path) else { continue };
            let text = raw.replace("\r\n", "\n");
            let (metadata, body) = frontmatter(&text);
            let metadata = metadata
                .and_then(|value| serde_yaml::from_str(value).ok())
                .unwrap_or_default();
            if !body.trim().is_empty() {
                skills.insert(
                    slug.into(),
                    Skill {
                        path,
                        metadata,
                        body: body.trim().into(),
                    },
                );
            }
        }
    }
    skills
}

fn locations(home: &Path, cwd: &Path, kind: &str) -> [PathBuf; 3] {
    let project = crate::config::project_root(cwd);
    [
        home.join(kind),
        project.join(".anvil").join(kind),
        project.join(".ironanvil").join(kind),
    ]
}

fn frontmatter(text: &str) -> (Option<&str>, &str) {
    text.strip_prefix("---\n")
        .and_then(|text| text.split_once("\n---\n"))
        .map_or((None, text), |(header, body)| (Some(header), body))
}

pub fn commands(home: &Path, cwd: &Path) -> Commands {
    let mut commands = Commands::new();
    for location in locations(home, cwd, "commands") {
        let Ok(root) = location.canonicalize() else {
            continue;
        };
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let candidate = entry.path();
            if candidate.extension().is_none_or(|ext| ext != "md") {
                continue;
            }
            let Some(name) = candidate.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            if !name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
            {
                continue;
            }
            let Ok(path) = candidate.canonicalize() else {
                continue;
            };
            if !path.starts_with(&root) {
                continue;
            }
            let Ok(text) = read_text(&path) else { continue };
            let text = text.replace("\r\n", "\n");
            let (_, body) = frontmatter(&text);
            if !body.trim().is_empty() {
                commands.insert(name.into(), body.trim().into());
            }
        }
    }
    commands
}

pub fn expand_command(body: &str, args: &str) -> String {
    static PLACEHOLDERS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\$ARGUMENTS\b|\$(\d+)").expect("valid placeholders")
    });
    let parts: Vec<_> = args.split_whitespace().collect();
    PLACEHOLDERS
        .replace_all(body, |capture: &regex::Captures| {
            if let Some(number) = capture.get(1) {
                number
                    .as_str()
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|i| parts.get(i).copied())
                    .unwrap_or("")
            } else {
                args.trim()
            }
        })
        .into_owned()
}

pub fn catalog(skills: &Skills) -> String {
    skills
        .iter()
        .filter(|(_, skill)| !skill.metadata.disable_model_invocation)
        .map(|(slug, skill)| {
            format!(
                "- {slug}: {} {}\n",
                skill.metadata.name, skill.metadata.description
            )
        })
        .collect()
}

pub fn invoke(skills: &Skills, slug: &str, user: bool) -> Option<String> {
    skills
        .get(slug)
        .filter(|skill| {
            if user {
                skill.metadata.user_invocable != Some(false)
            } else {
                !skill.metadata.disable_model_invocation
            }
        })
        .map(|skill| format!("Skill {slug} ({})\n{}", skill.path.display(), skill.body))
}
