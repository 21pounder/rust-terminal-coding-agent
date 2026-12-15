use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};

#[derive(Deserialize)]
struct Config {
    #[serde(rename = "mcpServers")]
    servers: BTreeMap<String, ServerConfig>,
}

#[derive(Deserialize)]
struct ServerConfig {
    command: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

struct Connection {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    id: u64,
}

impl Connection {
    async fn start(config: ServerConfig, cwd: &Path) -> Result<Self> {
        let mut command = Command::new(config.command);
        crate::tools::remove_secret_env(&mut command);
        let mut child = command
            .args(config.args)
            .envs(config.env)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let mut connection = Self {
            input: child.stdin.take().context("Missing MCP stdin")?,
            output: BufReader::new(child.stdout.take().context("Missing MCP stdout")?),
            _child: child,
            id: 0,
        };
        let initialized = connection
            .request(
                "initialize",
                json!({
                    "protocolVersion":"2024-11-05","capabilities":{},
                    "clientInfo":{"name":"ironanvil","version":env!("CARGO_PKG_VERSION")}
                }),
            )
            .await?;
        ensure!(
            initialized["capabilities"]["tools"].is_object(),
            "MCP server does not advertise tools"
        );
        tokio::time::timeout(
            Duration::from_secs(10),
            connection.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"})),
        )
        .await??;
        Ok(connection)
    }

    async fn send(&mut self, message: Value) -> Result<()> {
        let mut message = serde_json::to_vec(&message)?;
        message.push(b'\n');
        self.input.write_all(&message).await?;
        self.input.flush().await?;
        Ok(())
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        let id = self.id;
        tokio::time::timeout(Duration::from_secs(30), async {
            self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
                .await?;
            loop {
                let mut line = Vec::new();
                let read = (&mut self.output)
                    .take(2 * 1024 * 1024)
                    .read_until(b'\n', &mut line)
                    .await?;
                ensure!(
                    read > 0 && line.ends_with(b"\n"),
                    "MCP response ended or exceeded 2 MiB"
                );
                let response: Value =
                    serde_json::from_slice(&line).context("Invalid MCP response")?;
                if response.get("method").is_some() {
                    if let Some(request_id) = response.get("id") {
                        self.send(json!({"jsonrpc":"2.0","id":request_id,
                            "error":{"code":-32601,"message":"Method unavailable"}}))
                            .await?;
                    }
                    continue;
                }
                if response["id"] != id {
                    continue;
                }
                if let Some(error) = response.get("error") {
                    bail!("MCP request failed with code {}", error["code"]);
                }
                return response
                    .get("result")
                    .cloned()
                    .context("Missing MCP response result");
            }
        })
        .await
        .context("MCP request timed out")?
    }
}

#[derive(Default)]
pub struct Mcp {
    servers: BTreeMap<String, Connection>,
    tools: BTreeMap<String, (String, String, Value)>,
}

impl Mcp {
    pub async fn load(paths: &[PathBuf], cwd: &Path) -> Result<Self> {
        let mut configs = BTreeMap::new();
        for path in paths {
            let config: Config = serde_json::from_str(&crate::tools::read_text(path)?)
                .with_context(|| format!("Invalid MCP configuration in {}", path.display()))?;
            configs.extend(config.servers);
        }
        let mut manager = Self::default();
        for (name, config) in configs {
            let mut connection = Connection::start(config, cwd)
                .await
                .with_context(|| format!("MCP server {name:?} failed to start"))?;
            let mut cursor = None;
            for _ in 0..32 {
                let params = cursor
                    .take()
                    .map_or_else(|| json!({}), |cursor| json!({"cursor":cursor}));
                let result = connection.request("tools/list", params).await?;
                for tool in result["tools"]
                    .as_array()
                    .context("Missing MCP tool list")?
                {
                    let original = tool["name"].as_str().context("MCP tool has no name")?;
                    let alias = format!("mcp__{name}__{original}");
                    ensure!(
                        alias.len() <= 64
                            && alias
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
                        "Invalid MCP tool alias {alias:?}"
                    );
                    ensure!(
                        !manager.tools.contains_key(&alias),
                        "Duplicate MCP alias {alias:?}"
                    );
                    ensure!(tool["inputSchema"].is_object(), "Missing MCP input schema");
                    let schema = json!({"type":"function","function":{
                        "name":alias,"description":tool["description"].as_str().unwrap_or("MCP tool"),
                        "parameters":tool["inputSchema"]
                    }});
                    manager
                        .tools
                        .insert(alias, (name.clone(), original.into(), schema));
                }
                cursor = result["nextCursor"]
                    .as_str()
                    .filter(|cursor| !cursor.is_empty())
                    .map(str::to_owned);
                if cursor.is_none() {
                    break;
                }
            }
            ensure!(cursor.is_none(), "MCP tools/list pagination limit exceeded");
            manager.servers.insert(name, connection);
        }
        Ok(manager)
    }

    pub fn schema(&self) -> impl Iterator<Item = Value> + '_ {
        self.tools.values().map(|(_, _, schema)| schema.clone())
    }

    pub fn contains(&self, alias: &str) -> bool {
        self.tools.contains_key(alias)
    }

    pub async fn call(&mut self, alias: &str, args: Value) -> Result<String> {
        let (server, name, _) = self.tools.get(alias).context("Unknown MCP tool")?;
        let connection = self
            .servers
            .get_mut(server)
            .context("MCP server unavailable")?;
        let result = connection
            .request("tools/call", json!({"name":name,"arguments":args}))
            .await;
        let result = match result {
            Ok(result) => result,
            Err(err) => {
                let server = server.clone();
                self.servers.remove(&server);
                self.tools
                    .retain(|_, (registered, _, _)| registered != &server);
                return Err(err);
            }
        };
        ensure!(
            result["isError"] != true,
            "MCP tool reported an error: {result}"
        );
        Ok(result.to_string())
    }
}
