use crate::tools::read_text;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub provider: Option<String>,
    pub providers: BTreeMap<String, Provider>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Provider {
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub api_key_env: Option<String>,
}

pub fn home() -> Result<PathBuf> {
    let path = env::var_os("IRONANVIL_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|dir| dir.join(".ironanvil")))
        .context("Home directory unavailable. Set IRONANVIL_HOME.")?;
    Ok(env::current_dir()?.join(path))
}

pub fn load(home: &Path) -> Result<Settings> {
    let path = home.join("settings.json");
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .with_context(|| format!("Invalid settings in {}", path.display())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(err) => Err(err.into()),
    }
}

pub fn endpoint(
    settings: &Settings,
    provider: &str,
    base_url: Option<String>,
    model: Option<String>,
    api_key: Option<String>,
) -> Result<(String, String, Option<String>)> {
    let profile = settings.providers.get(provider);
    let (default_url, key_env, default_model) = match provider {
        "deepseek" => (
            "https://api.deepseek.com",
            "DEEPSEEK_API_KEY",
            "deepseek-v4-pro",
        ),
        "openai" => ("https://api.openai.com/v1", "OPENAI_API_KEY", "gpt-6-astra"),
        "anthropic" => (
            "https://api.anthropic.com/v1",
            "ANTHROPIC_API_KEY",
            "claude-haiku-4-5",
        ),
        "zhipu" => (
            "https://open.bigmodel.cn/api/coding/paas/v4",
            "ZHIPU_API_KEY",
            "glm-5.3",
        ),
        "volcengine" => (
            "https://ark.cn-beijing.volces.com/api/coding/v3",
            "ARK_API_KEY",
            "deepseek-v4-pro",
        ),
        "qianfan" => (
            "https://qianfan.baidubce.com/v2/tokenplan/personal",
            "QIANFAN_API_KEY",
            "deepseek-v4-pro",
        ),
        "custom" => ("", "IRONANVIL_API_KEY", ""),
        _ if profile.is_some() => ("", "IRONANVIL_API_KEY", ""),
        _ => bail!("Unknown provider {provider:?}"),
    };
    let base = base_url
        .or_else(|| env::var("IRONANVIL_BASE_URL").ok())
        .or_else(|| profile.and_then(|p| p.base_url.clone()))
        .or_else(|| {
            (provider == "openai")
                .then(|| env::var("OPENAI_BASE_URL").ok())
                .flatten()
        })
        .unwrap_or_else(|| default_url.into());
    let model = model
        .or_else(|| env::var("IRONANVIL_MODEL").ok())
        .or_else(|| profile.and_then(|p| p.model.clone()))
        .or_else(|| Some(default_model.into()))
        .filter(|m| !m.trim().is_empty())
        .context("Set --model or IRONANVIL_MODEL")?;
    let key = api_key
        .or_else(|| env::var("IRONANVIL_API_KEY").ok())
        .or_else(|| {
            let configured = profile.and_then(|p| p.base_url.as_deref());
            if base.trim_end_matches('/') == default_url || configured == Some(base.as_str()) {
                if let Some(name) = profile.and_then(|p| p.api_key_env.as_deref()) {
                    configured_key(name)
                } else {
                    env::var(key_env).ok()
                }
            } else {
                None
            }
        })
        .filter(|key| !key.is_empty());
    Ok((base, model, key))
}

fn configured_key(name: &str) -> Option<String> {
    if let Ok(value) = env::var(name) {
        return Some(value);
    }
    #[cfg(windows)]
    {
        // An open terminal may predate a change to Windows user environment variables.
        windows_registry::CURRENT_USER
            .open("Environment")
            .ok()?
            .get_string(name)
            .ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn instructions(home: &Path, cwd: &Path) -> String {
    let mut chain: Vec<_> = cwd.ancestors().collect();
    if let Some(index) = chain.iter().position(|dir| dir.join(".git").exists()) {
        chain.truncate(index + 1);
    } else {
        chain.truncate(1);
    }
    chain.reverse();
    let mut seen = HashSet::new();
    let mut documents = Vec::new();
    let files =
        std::iter::once(home.join("IRONANVIL.md")).chain(chain.into_iter().flat_map(|dir| {
            let primary = ["IRONANVIL.md", "ANVIL.md", "AGENTS.md", "DAO.md"]
                .into_iter()
                .map(|file| dir.join(file))
                .find(|file| file.is_file());
            let local = ["IRONANVIL.local.md", "ANVIL.local.md", "DAO.local.md"]
                .into_iter()
                .map(|file| dir.join(file))
                .find(|file| file.is_file());
            primary.into_iter().chain(local)
        }));
    for file in files {
        if let Ok(text) = read_text(&file) {
            let text = text.trim().to_owned();
            if !text.is_empty() && seen.insert(text.clone()) {
                documents.push(format!("### {}\n{text}", file.display()));
            }
        }
    }
    documents.join("\n\n")
}

pub fn project_root(cwd: &Path) -> &Path {
    cwd.ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(cwd)
}

pub fn memory_file(home: &Path, cwd: &Path) -> PathBuf {
    let root = project_root(cwd).to_string_lossy();
    let id = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, root.as_bytes());
    home.join("projects").join(id.to_string()).join("MEMORY.md")
}
