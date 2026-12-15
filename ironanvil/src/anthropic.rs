use crate::client::{Call, Function, Message, StreamAnswer};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};

pub fn request(model: &str, messages: &[Message], tools: &[Value], stream: bool) -> Value {
    let mut system = Vec::new();
    let mut conversation: Vec<(String, Vec<Value>)> = Vec::new();
    for message in messages {
        if message.role == "system" {
            system.push(message.content.as_deref().unwrap_or_default());
            continue;
        }
        let content = message.content.as_deref().unwrap_or_default();
        let mut blocks = Vec::new();
        let role = if message.role == "tool" {
            blocks.push(
                json!({"type":"tool_result","tool_use_id": message.tool_call_id,"content":content}),
            );
            "user"
        } else {
            if !content.is_empty() {
                blocks.push(json!({"type":"text","text":content}));
            }
            blocks.extend(message.tool_calls.iter().map(|call| {
                let parsed = serde_json::from_str::<Value>(&call.function.arguments)
                    .ok()
                    .filter(Value::is_object)
                    .unwrap_or_else(|| json!({}));
                json!({"type":"tool_use","id":call.id,"name":call.function.name,"input":parsed})
            }));
            &message.role
        };
        if blocks.is_empty() {
            continue;
        }
        if let Some((previous, previous_blocks)) = conversation.last_mut() {
            if role == previous {
                previous_blocks.extend(blocks);
                continue;
            }
        }
        conversation.push((role.into(), blocks));
    }
    let messages: Vec<_> = conversation
        .into_iter()
        .map(|(role, blocks)| json!({"role":role,"content":blocks}))
        .collect();
    let mut body = json!({"model":model,"system":system.join("\n\n"),"messages":messages,"max_tokens":8192,"stream":stream});
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools.iter().map(|tool| json!({
            "name":tool["function"]["name"],"description":tool["function"]["description"],
            "input_schema":tool["function"]["parameters"]
        })).collect());
    }
    body
}

pub fn response(value: Value) -> Result<Message> {
    ensure!(
        value["role"] == "assistant",
        "Invalid Messages API response"
    );
    let mut answer = StreamAnswer::default();
    let blocks = value["content"]
        .as_array()
        .context("Missing Messages API content")?;
    for (index, block) in blocks.iter().enumerate() {
        start(&mut answer, index as u64, block, &mut |_| Ok(()))?;
    }
    answer.finish_reason = reason(&value["stop_reason"]);
    answer.finish()
}

pub fn event(
    answer: &mut StreamAnswer,
    event: Value,
    display: &mut impl FnMut(&str) -> Result<()>,
) -> Result<bool> {
    match event["type"].as_str() {
        Some("content_block_start") => {
            let index = event["index"].as_u64().context("Missing content index")?;
            start(answer, index, &event["content_block"], display)?;
        }
        Some("content_block_delta") => {
            let delta = &event["delta"];
            if let Some(text) = delta["text"].as_str() {
                answer.text.get_or_insert_with(String::new).push_str(text);
                display(text)?;
            } else if let Some(args) = delta["partial_json"].as_str() {
                let index = event["index"].as_u64().context("Missing tool index")?;
                let call = answer.calls.get_mut(&index).context("Missing tool start")?;
                call.function.arguments.push_str(args);
            }
        }
        Some("content_block_stop") => {
            if let Some(index) = event["index"].as_u64() {
                if let Some(call) = answer.calls.get_mut(&index) {
                    if call.function.arguments.is_empty() {
                        call.function.arguments = "{}".into();
                    }
                }
            }
        }
        Some("message_delta") => answer.finish_reason = reason(&event["delta"]["stop_reason"]),
        Some("message_stop") => return Ok(true),
        Some("error") => anyhow::bail!("Messages API reported a stream error"),
        _ => {}
    }
    Ok(false)
}

fn start(
    answer: &mut StreamAnswer,
    index: u64,
    block: &Value,
    display: &mut impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    match block["type"].as_str() {
        Some("text") => {
            if let Some(text) = block["text"].as_str() {
                answer.text.get_or_insert_with(String::new).push_str(text);
                display(text)?;
            }
        }
        Some("tool_use") => {
            let id = block["id"].as_str().context("Missing tool ID")?;
            let name = block["name"].as_str().context("Missing tool name")?;
            let arguments = if block["input"].as_object().is_some_and(|o| !o.is_empty()) {
                block["input"].to_string()
            } else {
                String::new()
            };
            answer.calls.insert(
                index,
                Call {
                    id: id.into(),
                    kind: "function".into(),
                    function: Function {
                        name: name.into(),
                        arguments,
                    },
                },
            );
        }
        _ => {}
    }
    Ok(())
}

fn reason(value: &Value) -> Option<String> {
    value.as_str().map(|value| {
        match value {
            "max_tokens" | "model_context_window_exceeded" => "length",
            "refusal" => "content_filter",
            other => other,
        }
        .into()
    })
}
