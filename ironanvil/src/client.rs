use anyhow::{ensure, Context, Result};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, time::Duration};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Function {
    pub name: String,
    pub arguments: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Call {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: Function,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<Call>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(alias = "reasoningContent", skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>,
    #[serde(
        default,
        alias = "responseItems",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub response_items: Vec<Value>,
}

impl Message {
    pub fn text(role: &str, text: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: Some(text.into()),
            tool_calls: Vec::new(),
            tool_call_id: None,
            reasoning_content: None,
            response_items: Vec::new(),
        }
    }
}

pub struct Client {
    http: reqwest::Client,
    endpoint: reqwest::Url,
    api_key: Option<String>,
    pub model: String,
    stream: bool,
    anthropic: bool,
    responses: bool,
    send_reasoning: bool,
    provider: String,
    base_url: String,
}

impl Client {
    pub fn new(
        base_url: &str,
        api_key: Option<String>,
        model: String,
        stream: bool,
        provider: &str,
    ) -> Result<Self> {
        let base = base_url.trim_end_matches('/');
        let anthropic = provider == "anthropic";
        let send_reasoning = provider == "deepseek"
            && (model.starts_with("deepseek-v4") || model == "deepseek-reasoner");
        let responses = !anthropic
            && (base.ends_with("/responses")
                || (base == "https://api.openai.com/v1"
                    && (model == "gpt-6"
                        || model.starts_with("gpt-6-")
                        || model.starts_with("gpt-6."))));
        let route = if anthropic {
            "/messages"
        } else if responses {
            "/responses"
        } else {
            "/chat/completions"
        };
        let url = if base.ends_with(route) {
            base.to_owned()
        } else {
            format!("{base}{route}")
        };
        let endpoint = reqwest::Url::parse(&url).context("Invalid model API URL")?;
        ensure!(
            matches!(endpoint.scheme(), "http" | "https") && endpoint.host().is_some(),
            "The model API URL must use HTTP or HTTPS"
        );
        ensure!(
            endpoint.username().is_empty()
                && endpoint.password().is_none()
                && endpoint.query().is_none()
                && endpoint.fragment().is_none(),
            "Use a base URL without credentials, query, or fragment"
        );
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(300))
            .build()?;
        Ok(Self {
            http,
            endpoint,
            api_key,
            model,
            stream,
            anthropic,
            responses,
            send_reasoning,
            provider: provider.into(),
            base_url: base.into(),
        })
    }

    pub fn switch_model(&mut self, model: String) -> Result<()> {
        *self = Self::new(
            &self.base_url,
            self.api_key.clone(),
            model,
            self.stream,
            &self.provider,
        )?;
        Ok(())
    }

    pub async fn complete(
        &self,
        messages: &[Message],
        tools: &[Value],
        mut display: impl FnMut(&str) -> Result<()>,
    ) -> Result<Message> {
        let body = if self.anthropic {
            crate::anthropic::request(&self.model, messages, tools, self.stream)
        } else if self.responses {
            crate::responses::request(&self.model, messages, tools, self.stream)
        } else {
            let wire: Vec<_> = messages
                .iter()
                .map(|message| {
                    let mut value = json!(message);
                    let fields = value
                        .as_object_mut()
                        .expect("message serializes to an object");
                    fields.remove("response_items");
                    if !self.send_reasoning {
                        fields.remove("reasoning_content");
                    }
                    value
                })
                .collect();
            let mut body = json!({"model":self.model,"messages":wire,"stream":self.stream});
            if !tools.is_empty() {
                body["tools"] = json!(tools);
            }
            body
        };
        let mut request = self.http.post(self.endpoint.clone()).json(&body);
        if self.anthropic {
            request = request.header("anthropic-version", "2023-06-01");
            if let Some(key) = &self.api_key {
                request = request.header("x-api-key", key);
            }
        } else if let Some(key) = &self.api_key {
            request = request.bearer_auth(key);
        }
        let response = request.send().await.context("Model API request failed")?;
        let status = response.status();
        ensure!(status.is_success(), "Model API returned HTTP {status}");
        if !self.stream {
            let response: Value = response.json().await?;
            let message: Message = if self.anthropic {
                crate::anthropic::response(response)?
            } else if self.responses {
                crate::responses::response(response)?
            } else {
                let choice = &response["choices"][0];
                check_finish(choice["finish_reason"].as_str())?;
                serde_json::from_value(choice["message"].clone())
                    .context("Missing or invalid assistant message")?
            };
            validate(&message)?;
            if let Some(content) = &message.content {
                display(content)?;
            }
            return Ok(message);
        }

        let mut chunks = response.bytes_stream();
        let mut pending = Vec::new();
        let mut event = Vec::new();
        let mut answer = StreamAnswer::default();
        let mut ended = false;
        let mut had_text = false;
        'stream: while let Some(chunk) = chunks.next().await {
            pending.extend_from_slice(&chunk?);
            let mut consumed = 0;
            for line in pending.split_inclusive(|b| *b == b'\n') {
                if !line.ends_with(b"\n") {
                    break;
                }
                consumed += line.len();
                let line = line.strip_suffix(b"\n").unwrap_or(line);
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                if let Some(data) = line.strip_prefix(b"data:") {
                    if !event.is_empty() {
                        event.push(b'\n');
                    }
                    event.extend_from_slice(data.strip_prefix(b" ").unwrap_or(data));
                } else if line.is_empty() && !event.is_empty() {
                    if event == b"[DONE]" {
                        ended = true;
                        break 'stream;
                    }
                    let data: Value = serde_json::from_slice(&event)?;
                    if self.anthropic {
                        if crate::anthropic::event(&mut answer, data, &mut display)? {
                            ended = true;
                            break 'stream;
                        }
                    } else if self.responses {
                        match data["type"].as_str() {
                            Some("response.output_text.delta" | "response.refusal.delta") => {
                                if let Some(delta) = data["delta"].as_str() {
                                    display(delta)?;
                                    had_text |= !delta.is_empty();
                                }
                            }
                            Some("response.completed") => {
                                let message = crate::responses::response(data["response"].clone())?;
                                validate(&message)?;
                                if !had_text {
                                    if let Some(text) = &message.content {
                                        display(text)?;
                                    }
                                }
                                return Ok(message);
                            }
                            Some("error" | "response.failed" | "response.incomplete") => {
                                anyhow::bail!(
                                    "Responses API stream failed or returned incomplete output"
                                );
                            }
                            _ => {}
                        }
                    } else {
                        answer.push(data, &mut display)?;
                    }
                    event.clear();
                }
            }
            pending.drain(..consumed);
            ensure!(
                pending.len() + event.len() <= 8 * 1024 * 1024,
                "Model stream event exceeded 8 MiB"
            );
        }
        ensure!(
            !self.anthropic || ended,
            "Messages API stream ended before message_stop"
        );
        answer.finish()
    }
}

fn check_finish(reason: Option<&str>) -> Result<()> {
    match reason {
        Some("length" | "content_filter") => {
            anyhow::bail!("Model response ended with {}", reason.unwrap())
        }
        _ => Ok(()),
    }
}

fn validate(message: &Message) -> Result<()> {
    ensure!(message.role == "assistant", "Invalid response role");
    ensure!(
        message.content.is_some() || !message.tool_calls.is_empty(),
        "The model returned an empty response"
    );
    let mut ids = std::collections::HashSet::new();
    for call in &message.tool_calls {
        ensure!(
            call.kind == "function"
                && !call.function.name.is_empty()
                && !call.id.is_empty()
                && ids.insert(&call.id),
            "Invalid tool call in model response"
        );
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct StreamAnswer {
    pub(crate) text: Option<String>,
    reasoning: Option<String>,
    pub(crate) calls: BTreeMap<u64, Call>,
    pub(crate) finish_reason: Option<String>,
}

impl StreamAnswer {
    fn push(&mut self, value: Value, display: &mut impl FnMut(&str) -> Result<()>) -> Result<()> {
        ensure!(
            value["error"].is_null(),
            "Model stream reported an API error"
        );
        let choice = &value["choices"][0];
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finish_reason = Some(reason.into());
        }
        let delta = &choice["delta"];
        if let Some(text) = delta["content"].as_str() {
            self.text.get_or_insert_with(String::new).push_str(text);
            display(text)?;
        }
        if let Some(text) = delta["reasoning_content"].as_str() {
            self.reasoning
                .get_or_insert_with(String::new)
                .push_str(text);
        }
        if let Some(calls) = delta["tool_calls"].as_array() {
            for call in calls {
                let index = call["index"].as_u64().context("Tool delta has no index")?;
                let entry = self.calls.entry(index).or_insert_with(|| Call {
                    id: String::new(),
                    kind: "function".into(),
                    function: Function {
                        name: String::new(),
                        arguments: String::new(),
                    },
                });
                if let Some(id) = call["id"].as_str() {
                    entry.id.push_str(id);
                }
                if let Some(name) = call["function"]["name"].as_str() {
                    entry.function.name.push_str(name);
                }
                if let Some(args) = call["function"]["arguments"].as_str() {
                    entry.function.arguments.push_str(args);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<Message> {
        ensure!(
            self.finish_reason.is_some(),
            "Model stream ended before the final chunk"
        );
        check_finish(self.finish_reason.as_deref())?;
        for call in self.calls.values_mut() {
            if call.function.arguments.is_empty() {
                call.function.arguments = "{}".into();
            }
        }
        let message = Message {
            role: "assistant".into(),
            content: self.text,
            tool_calls: self.calls.into_values().collect(),
            tool_call_id: None,
            reasoning_content: self.reasoning,
            response_items: Vec::new(),
        };
        validate(&message)?;
        Ok(message)
    }
}
