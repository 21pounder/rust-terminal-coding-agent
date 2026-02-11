//! Dify workflow client tool
//!
//! Rust port of the TypeScript dify-client.ts - calls Dify workflow API
//! with SSE streaming, parsing node events and workflow results.

use crate::config::DifyConfig;
use crate::error::Result;
use crate::tools::base::{Tool, ToolCall, ToolExample, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::RwLock;

/// Response from a Dify research workflow
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DifyResearchResponse {
    pub success: bool,
    pub data: Option<DifyResearchData>,
    pub metadata: Option<DifyResearchMetadata>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DifyResearchData {
    pub analysis: String,
    pub guide: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DifyResearchMetadata {
    pub duration_ms: u64,
    pub workflow_run_id: String,
}

/// Dify workflow client
pub struct DifyClient {
    config: DifyConfig,
    http_client: reqwest::Client,
}

impl DifyClient {
    pub fn new(config: DifyConfig) -> Self {
        Self {
            config,
            http_client: reqwest::Client::new(),
        }
    }

    /// Execute a research workflow via SSE streaming
    pub async fn research(
        &self,
        coding_task: &str,
        tech_stack: &str,
        depth: u32,
    ) -> DifyResearchResponse {
        let valid_depth = depth.clamp(1, 5);
        let start = std::time::Instant::now();

        let url = format!("{}/workflows/run", self.config.base_url);

        let body = serde_json::json!({
            "inputs": {
                "coding_task": coding_task,
                "tech_stack": tech_stack,
                "max_iterations": valid_depth.to_string(),
            },
            "response_mode": "streaming",
            "user": "terminal-agent",
        });

        let response = match self
            .http_client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.config.api_key))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                return DifyResearchResponse {
                    success: false,
                    data: None,
                    metadata: None,
                    error: Some(format!("HTTP request failed: {}", e)),
                };
            }
        };

        if !response.status().is_success() {
            let status = response.status();
            let error_text = response.text().await.unwrap_or_default();
            return DifyResearchResponse {
                success: false,
                data: None,
                metadata: None,
                error: Some(format!("Dify API error: {} - {}", status, error_text)),
            };
        }

        // Parse SSE stream
        self.parse_sse_stream(response, start).await
    }

    /// Parse SSE streaming response from Dify workflow API
    async fn parse_sse_stream(
        &self,
        response: reqwest::Response,
        start: std::time::Instant,
    ) -> DifyResearchResponse {
        let mut analysis = String::new();
        let mut guide = String::new();
        let mut workflow_run_id = String::new();
        let mut buffer = String::new();

        let mut stream = response.bytes_stream();
        use futures::StreamExt;

        while let Some(chunk) = stream.next().await {
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!("SSE stream error: {}", e);
                    break;
                }
            };

            buffer.push_str(&String::from_utf8_lossy(&chunk));
            let lines: Vec<&str> = buffer.split('\n').collect();
            let last = lines.last().cloned().unwrap_or("");

            // Process all complete lines, keep incomplete last line in buffer
            for line in &lines[..lines.len() - 1] {
                if let Some(json_str) = line.strip_prefix("data: ") {
                    let json_str = json_str.trim();
                    if json_str.is_empty() || json_str == "[DONE]" {
                        continue;
                    }

                    if let Ok(event) = serde_json::from_str::<serde_json::Value>(json_str) {
                        // Capture workflow_run_id
                        if let Some(id) = event.get("workflow_run_id").and_then(|v| v.as_str()) {
                            workflow_run_id = id.to_string();
                        }

                        let event_type = event.get("event").and_then(|v| v.as_str()).unwrap_or("");

                        match event_type {
                            "node_started" => {
                                if let Some(title) = event.pointer("/data/title").and_then(|v| v.as_str()) {
                                    tracing::info!("[Dify] ▶ {}", title);
                                }
                            }
                            "node_finished" => {
                                if let Some(title) = event.pointer("/data/title").and_then(|v| v.as_str()) {
                                    tracing::info!("[Dify] ✓ {}", title);
                                }
                            }
                            "workflow_finished" => {
                                if let Some(outputs) = event.pointer("/data/outputs") {
                                    if let Some(a) = outputs.get("analysis").and_then(|v| v.as_str()) {
                                        analysis = a.to_string();
                                    }
                                    if let Some(g) = outputs.get("guide").and_then(|v| v.as_str()) {
                                        guide = g.to_string();
                                    }
                                }
                                tracing::info!("[Dify] ✓ Workflow finished");
                            }
                            _ => {}
                        }
                    }
                }
            }

            buffer = last.to_string();
        }

        let duration_ms = start.elapsed().as_millis() as u64;

        if analysis.is_empty() && guide.is_empty() {
            return DifyResearchResponse {
                success: false,
                data: None,
                metadata: None,
                error: Some("Workflow completed but no outputs received".to_string()),
            };
        }

        DifyResearchResponse {
            success: true,
            data: Some(DifyResearchData { analysis, guide }),
            metadata: Some(DifyResearchMetadata {
                duration_ms,
                workflow_run_id,
            }),
            error: None,
        }
    }
}

/// Dify research tool - wraps DifyClient as a Tool
pub struct DifyTool {
    client: Arc<RwLock<Option<DifyClient>>>,
}

impl DifyTool {
    pub fn new() -> Self {
        Self {
            client: Arc::new(RwLock::new(None)),
        }
    }

    pub fn with_config(config: DifyConfig) -> Self {
        let client = DifyClient::new(config);
        Self {
            client: Arc::new(RwLock::new(Some(client))),
        }
    }

    async fn get_or_init_client(&self) -> std::result::Result<(), String> {
        let guard = self.client.read().await;
        if guard.is_some() {
            return Ok(());
        }
        drop(guard);

        // Try to load from environment
        let api_key = std::env::var("DIFY_API_KEY").unwrap_or_default();
        let base_url = std::env::var("DIFY_BASE_URL")
            .unwrap_or_else(|_| "https://api.dify.ai/v1".to_string());

        if api_key.is_empty() {
            return Err("DIFY_API_KEY not configured".to_string());
        }

        let config = DifyConfig::new(api_key, base_url);
        let client = DifyClient::new(config);
        let mut guard = self.client.write().await;
        *guard = Some(client);
        Ok(())
    }
}

#[async_trait]
impl Tool for DifyTool {
    fn name(&self) -> &str {
        "dify_research"
    }

    fn description(&self) -> &str {
        "Execute a Dify-powered deep research workflow. Searches documentation, analyzes with AI, and returns structured implementation guides."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "coding_task": {
                    "type": "string",
                    "description": "The coding task or question to research (required)"
                },
                "tech_stack": {
                    "type": "string",
                    "description": "Technology stack context (e.g., 'React 18, TypeScript')"
                },
                "depth": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 5,
                    "description": "Research depth (1=quick, 3=standard, 5=comprehensive)"
                }
            },
            "required": ["coding_task"]
        })
    }

    async fn execute(&self, call: ToolCall) -> Result<ToolResult> {
        // Initialize client if needed
        if let Err(e) = self.get_or_init_client().await {
            return Ok(ToolResult::error(&call.id, &e));
        }

        let coding_task: String = call.get_parameter("coding_task")?;
        let tech_stack: String = call.get_parameter_or("tech_stack", String::new());
        let depth: u32 = call.get_parameter_or("depth", 3);

        let guard = self.client.read().await;
        let client = guard.as_ref().unwrap();

        let response = client.research(&coding_task, &tech_stack, depth).await;

        if response.success {
            let content = serde_json::to_string_pretty(&response)
                .unwrap_or_else(|_| "Failed to serialize response".to_string());
            let duration = response.metadata.as_ref().map(|m| m.duration_ms).unwrap_or(0);
            Ok(ToolResult::success(&call.id, &content).with_duration(duration))
        } else {
            let err = response.error.unwrap_or_else(|| "Unknown error".to_string());
            Ok(ToolResult::error(&call.id, &err))
        }
    }

    fn examples(&self) -> Vec<ToolExample> {
        vec![ToolExample {
            description: "Research OAuth2 implementation".to_string(),
            parameters: serde_json::json!({
                "coding_task": "How to implement OAuth2 in Next.js",
                "tech_stack": "Next.js 14, TypeScript",
                "depth": 3
            }),
            expected_result: "JSON with analysis and implementation guide".to_string(),
        }]
    }
}

/// Factory for creating DifyTool instances
pub struct DifyToolFactory;

impl crate::tools::ToolFactory for DifyToolFactory {
    fn create(&self) -> Box<dyn Tool> {
        Box::new(DifyTool::new())
    }

    fn tool_name(&self) -> &str {
        "dify_research"
    }

    fn tool_description(&self) -> &str {
        "Execute a Dify-powered deep research workflow"
    }
}
