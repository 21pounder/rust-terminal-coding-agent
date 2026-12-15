use crate::client::{Call, Function, Message};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};

pub fn request(model: &str, messages: &[Message], tools: &[Value], stream: bool) -> Value {
    let mut input = Vec::new();
    for message in messages {
        match message.role.as_str() {
            "tool" => input.push(json!({
                "type":"function_call_output","call_id":message.tool_call_id,"output":message.content
            })),
            "assistant" => {
                input.extend(message.response_items.iter().cloned());
                if let Some(text) = &message.content {
                    input.push(json!({"role":"assistant","content":text}));
                }
                input.extend(message.tool_calls.iter().map(|call| json!({
                    "type":"function_call","call_id":call.id,
                    "name":call.function.name,"arguments":call.function.arguments
                })));
            }
            role => input.push(json!({"role":role,"content":message.content})),
        }
    }
    let mut body = json!({
        "model":model,"input":input,"stream":stream,"store":false,
        "include":["reasoning.encrypted_content"]
    });
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools.iter().map(|tool| json!({
            "type":"function","name":tool["function"]["name"],"description":tool["function"]["description"],
            "parameters":tool["function"]["parameters"],"strict":false
        })).collect());
    }
    body
}

pub fn response(value: Value) -> Result<Message> {
    ensure!(
        value["status"] == "completed",
        "Responses API did not return a completed response"
    );
    let output = value["output"]
        .as_array()
        .context("Responses API output is missing")?;
    let mut message = Message::text("assistant", "");
    message.content = None;
    for item in output {
        match item["type"].as_str() {
            Some("message") => {
                if let Some(parts) = item["content"].as_array() {
                    for part in parts {
                        if let Some(text) =
                            part["text"].as_str().or_else(|| part["refusal"].as_str())
                        {
                            message
                                .content
                                .get_or_insert_with(String::new)
                                .push_str(text);
                        }
                    }
                }
            }
            Some("reasoning") => message.response_items.push(item.clone()),
            Some("function_call") => {
                message.tool_calls.push(Call {
                    id: item["call_id"].as_str().context("Missing call ID")?.into(),
                    kind: "function".into(),
                    function: Function {
                        name: item["name"].as_str().context("Missing tool name")?.into(),
                        arguments: item["arguments"]
                            .as_str()
                            .context("Missing tool arguments")?
                            .into(),
                    },
                });
            }
            _ => {}
        }
    }
    Ok(message)
}
