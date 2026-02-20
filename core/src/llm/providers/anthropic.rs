//! Anthropic Claude client implementation

use crate::config::ResolvedLlmConfig;
use crate::error::{LlmError, Result};
use crate::llm::{
    ChatOptions, ContentBlock, FinishReason, LlmClient, LlmMessage, LlmResponse, LlmStreamChunk,
    MessageContent, MessageRole, ToolDefinition, Usage,
};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Anthropic Claude client
pub struct AnthropicClient {
    client: Client,
    api_key: String,
    base_url: String,
    model: String,
    #[allow(dead_code)]
    headers: std::collections::HashMap<String, String>,
}

impl AnthropicClient {
    /// Create a new Anthropic client from resolved LLM config
    pub fn new(config: &ResolvedLlmConfig) -> Result<Self> {
        if config.api_key.is_empty() {
            return Err(crate::error::Error::Llm(LlmError::Authentication {
                message: "No API key found for Anthropic".to_string(),
            }));
        }

        let client = Client::new();

        Ok(Self {
            client,
            api_key: config.api_key.clone(),
            base_url: config.base_url.clone(),
            model: config.model.clone(),
            headers: config.headers.clone(),
        })
    }

    /// Check if the model is a thinking model
    fn is_thinking_model(&self) -> bool {
        self.model.contains("thinking")
    }
}

#[async_trait]
impl LlmClient for AnthropicClient {
    async fn chat_completion(
        &self,
        messages: Vec<LlmMessage>,
        tools: Option<Vec<ToolDefinition>>,
        options: Option<ChatOptions>,
    ) -> Result<LlmResponse> {
        let request = self.build_request(messages, tools, options)?;

        let mut req_builder = self
            .client
            .post(format!("{}/v1/messages", self.base_url))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json");

        // Thinking models need the beta header
        if self.is_thinking_model() {
            req_builder = req_builder.header("anthropic-beta", "interleaved-thinking-2025-05-14");
        }

        let response = req_builder
            .json(&request)
            .send()
            .await
            .map_err(|e| LlmError::Network {
                message: e.to_string(),
            })?;

        if !response.status().is_success() {
            let status = response.status().as_u16();
            let error_text = response.text().await.unwrap_or_default();
            return Err((LlmError::ApiError {
                status,
                message: error_text,
            })
            .into());
        }

        let anthropic_response: AnthropicResponse =
            response.json().await.map_err(|e| LlmError::Network {
                message: format!("Failed to parse response: {}", e),
            })?;

        Ok(self.convert_response(anthropic_response))
    }

    fn model_name(&self) -> &str {
        &self.model
    }

    fn provider_name(&self) -> &str {
        "anthropic"
    }

    fn supports_streaming(&self) -> bool {
        false
    }

    async fn chat_completion_stream(
        &self,
        _messages: Vec<LlmMessage>,
        _tools: Option<Vec<ToolDefinition>>,
        _options: Option<ChatOptions>,
    ) -> Result<Box<dyn futures::Stream<Item = Result<LlmStreamChunk>> + Send + Unpin + '_>> {
        Err((LlmError::InvalidRequest {
            message: "Streaming not yet implemented for Anthropic".to_string(),
        })
        .into())
    }
}

impl AnthropicClient {
    /// Convert internal LlmMessage list to Anthropic API message format
    fn convert_messages(&self, messages: Vec<LlmMessage>) -> Vec<AnthropicMessage> {
        let mut result = Vec::new();

        for msg in messages {
            match msg.role {
                MessageRole::System => {
                    // System messages are handled separately, skip here
                    continue;
                }
                MessageRole::User => {
                    let content = match msg.content {
                        MessageContent::Text(text) => {
                            AnthropicMessageContent::String(text)
                        }
                        MessageContent::MultiModal(blocks) => {
                            let parts: Vec<Value> = blocks
                                .into_iter()
                                .filter_map(|b| match b {
                                    ContentBlock::Text { text } => Some(serde_json::json!({
                                        "type": "text",
                                        "text": text,
                                    })),
                                    _ => None,
                                })
                                .collect();
                            AnthropicMessageContent::Blocks(parts)
                        }
                    };
                    result.push(AnthropicMessage {
                        role: "user".to_string(),
                        content,
                    });
                }
                MessageRole::Assistant => {
                    let content = match msg.content {
                        MessageContent::Text(text) => {
                            AnthropicMessageContent::String(text)
                        }
                        MessageContent::MultiModal(blocks) => {
                            let parts: Vec<Value> = blocks
                                .into_iter()
                                .filter_map(|b| match b {
                                    ContentBlock::Text { text } => Some(serde_json::json!({
                                        "type": "text",
                                        "text": text,
                                    })),
                                    ContentBlock::ToolUse { id, name, input } => {
                                        Some(serde_json::json!({
                                            "type": "tool_use",
                                            "id": id,
                                            "name": name,
                                            "input": input,
                                        }))
                                    }
                                    _ => None,
                                })
                                .collect();
                            AnthropicMessageContent::Blocks(parts)
                        }
                    };
                    result.push(AnthropicMessage {
                        role: "assistant".to_string(),
                        content,
                    });
                }
                MessageRole::Tool => {
                    // Anthropic has no "tool" role. Tool results go as "user" messages
                    // with tool_result content blocks.
                    let blocks = match msg.content {
                        MessageContent::MultiModal(blocks) => blocks,
                        _ => continue,
                    };
                    let parts: Vec<Value> = blocks
                        .into_iter()
                        .filter_map(|b| match b {
                            ContentBlock::ToolResult {
                                tool_use_id,
                                is_error,
                                content,
                            } => Some(serde_json::json!({
                                "type": "tool_result",
                                "tool_use_id": tool_use_id,
                                "is_error": is_error.unwrap_or(false),
                                "content": content,
                            })),
                            _ => None,
                        })
                        .collect();
                    if !parts.is_empty() {
                        result.push(AnthropicMessage {
                            role: "user".to_string(),
                            content: AnthropicMessageContent::Blocks(parts),
                        });
                    }
                }
            }
        }

        result
    }

    fn build_request(
        &self,
        messages: Vec<LlmMessage>,
        tools: Option<Vec<ToolDefinition>>,
        options: Option<ChatOptions>,
    ) -> Result<AnthropicRequest> {
        let options = options.unwrap_or_default();

        // Extract system message
        let mut system_message = None;
        let mut conversation_messages = Vec::new();

        for message in messages {
            match message.role {
                MessageRole::System => {
                    if let Some(text) = message.get_text() {
                        system_message = Some(text);
                    }
                }
                _ => conversation_messages.push(message),
            }
        }

        // Convert to Anthropic message format
        let anthropic_messages = self.convert_messages(conversation_messages);

        let max_tokens = options.max_tokens.unwrap_or(16000);

        // Thinking models need budget_tokens and temperature must be 1
        let (temperature, thinking) = if self.is_thinking_model() {
            let budget = (max_tokens as u32).saturating_sub(1000).max(1024);
            (
                1.0f32,
                Some(ThinkingConfig {
                    thinking_type: "enabled".to_string(),
                    budget_tokens: budget,
                }),
            )
        } else {
            (options.temperature.unwrap_or(0.5), None)
        };

        Ok(AnthropicRequest {
            model: self.model.clone(),
            max_tokens: max_tokens as u32,
            temperature,
            system: system_message,
            messages: anthropic_messages,
            tools: tools.map(|t| {
                t.into_iter()
                    .map(|tool| AnthropicToolDefinition {
                        name: tool.function.name,
                        description: tool.function.description,
                        input_schema: tool.function.parameters,
                    })
                    .collect()
            }),
            stop_sequences: options.stop,
            thinking,
        })
    }

    fn convert_response(&self, response: AnthropicResponse) -> LlmResponse {
        let mut blocks = Vec::new();

        for content in &response.content {
            match content {
                AnthropicContent::Text { text } => {
                    blocks.push(ContentBlock::Text {
                        text: text.clone(),
                    });
                }
                AnthropicContent::ToolUse { id, name, input } => {
                    blocks.push(ContentBlock::ToolUse {
                        id: id.clone(),
                        name: name.clone(),
                        input: input.clone(),
                    });
                }
                AnthropicContent::Thinking { .. } => {
                    // Skip thinking blocks — they are internal reasoning
                }
            }
        }

        let message = if blocks.len() == 1 {
            if let ContentBlock::Text { text } = &blocks[0] {
                LlmMessage::assistant(text.clone())
            } else {
                LlmMessage {
                    role: MessageRole::Assistant,
                    content: MessageContent::MultiModal(blocks),
                    metadata: None,
                }
            }
        } else if blocks.is_empty() {
            LlmMessage::assistant(String::new())
        } else {
            LlmMessage {
                role: MessageRole::Assistant,
                content: MessageContent::MultiModal(blocks),
                metadata: None,
            }
        };

        let usage = response.usage.map(|u| Usage {
            prompt_tokens: u.input_tokens,
            completion_tokens: u.output_tokens,
            total_tokens: u.input_tokens + u.output_tokens,
        });

        let finish_reason = match response.stop_reason.as_deref() {
            Some("end_turn") => Some(FinishReason::Stop),
            Some("max_tokens") => Some(FinishReason::Length),
            Some("tool_use") => Some(FinishReason::ToolCalls),
            Some(other) => Some(FinishReason::Other(other.to_string())),
            None => None,
        };

        LlmResponse {
            message,
            usage,
            model: response.model,
            finish_reason,
            metadata: None,
        }
    }
}

// ── Anthropic API request/response types ──

#[derive(Debug, Serialize)]
struct AnthropicRequest {
    model: String,
    max_tokens: u32,
    temperature: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    messages: Vec<AnthropicMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<AnthropicToolDefinition>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop_sequences: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thinking: Option<ThinkingConfig>,
}

#[derive(Debug, Serialize)]
struct ThinkingConfig {
    #[serde(rename = "type")]
    thinking_type: String,
    budget_tokens: u32,
}

#[derive(Debug, Serialize)]
struct AnthropicMessage {
    role: String,
    content: AnthropicMessageContent,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum AnthropicMessageContent {
    String(String),
    Blocks(Vec<Value>),
}

#[derive(Debug, Serialize)]
struct AnthropicToolDefinition {
    name: String,
    description: String,
    input_schema: Value,
}

// ── Response types ──

#[derive(Debug, Deserialize)]
struct AnthropicResponse {
    #[allow(dead_code)]
    id: String,
    model: String,
    #[serde(rename = "type")]
    #[allow(dead_code)]
    response_type: String,
    #[allow(dead_code)]
    role: String,
    content: Vec<AnthropicContent>,
    stop_reason: Option<String>,
    #[allow(dead_code)]
    stop_sequence: Option<String>,
    usage: Option<AnthropicUsage>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
enum AnthropicContent {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    #[serde(rename = "thinking")]
    Thinking {
        thinking: String,
        #[allow(dead_code)]
        #[serde(default)]
        signature: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
struct AnthropicUsage {
    input_tokens: u32,
    output_tokens: u32,
}
