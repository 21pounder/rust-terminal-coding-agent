//! PubSub MessageBus for async inter-agent communication

use crate::agents::types::{AgentMessage, MessageSender, MessageTarget, MessageType};
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex};

const MAX_HISTORY: usize = 100;
const CHANNEL_CAPACITY: usize = 64;

/// Filter for querying message history
#[derive(Debug, Default, Clone)]
pub struct MessageFilter {
    pub from: Option<MessageSender>,
    pub to: Option<MessageTarget>,
    pub msg_type: Option<MessageType>,
    pub since: Option<chrono::DateTime<chrono::Utc>>,
}

/// Async message bus using tokio broadcast channels
pub struct MessageBus {
    sender: broadcast::Sender<AgentMessage>,
    history: Arc<Mutex<Vec<AgentMessage>>>,
}

impl MessageBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(CHANNEL_CAPACITY);
        Self {
            sender,
            history: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Send a message to a specific target
    pub async fn send(&self, message: AgentMessage) {
        let mut history = self.history.lock().await;
        history.push(message.clone());
        if history.len() > MAX_HISTORY {
            let excess = history.len() - MAX_HISTORY;
            history.drain(0..excess);
        }
        drop(history);
        let _ = self.sender.send(message);
    }

    /// Broadcast a message to all subscribers
    pub async fn broadcast(
        &self,
        from: MessageSender,
        msg_type: MessageType,
        content: String,
    ) {
        let msg = AgentMessage::new(from, MessageTarget::Broadcast, msg_type, content);
        self.send(msg).await;
    }

    /// Send a reply to a previous message
    pub async fn reply(
        &self,
        original: &AgentMessage,
        from: MessageSender,
        content: String,
    ) {
        let to = match &original.from {
            MessageSender::Agent(t) => MessageTarget::Agent(*t),
            MessageSender::Orchestrator => MessageTarget::Orchestrator,
            MessageSender::User => MessageTarget::Orchestrator,
        };
        let mut msg = AgentMessage::new(from, to, MessageType::Response, content);
        msg.metadata.insert(
            "reply_to".to_string(),
            serde_json::Value::String(original.id.clone()),
        );
        self.send(msg).await;
    }

    /// Subscribe to the message stream
    pub fn subscribe(&self) -> broadcast::Receiver<AgentMessage> {
        self.sender.subscribe()
    }

    /// Wait for a message matching a predicate
    pub async fn wait_for_message<F>(
        &self,
        mut predicate: F,
        timeout: std::time::Duration,
    ) -> Option<AgentMessage>
    where
        F: FnMut(&AgentMessage) -> bool,
    {
        let mut rx = self.subscribe();
        tokio::select! {
            _ = tokio::time::sleep(timeout) => None,
            result = async {
                loop {
                    match rx.recv().await {
                        Ok(msg) if predicate(&msg) => return Some(msg),
                        Err(_) => return None,
                        _ => continue,
                    }
                }
            } => result,
        }
    }

    /// Wait for a reply to a specific message
    pub async fn wait_for_reply(
        &self,
        message_id: &str,
        timeout: std::time::Duration,
    ) -> Option<AgentMessage> {
        let id = message_id.to_string();
        self.wait_for_message(
            move |msg| {
                msg.metadata
                    .get("reply_to")
                    .and_then(|v| v.as_str())
                    .map(|r| r == id)
                    .unwrap_or(false)
            },
            timeout,
        )
        .await
    }

    /// Get message history, optionally filtered
    pub async fn get_history(&self, filter: Option<&MessageFilter>) -> Vec<AgentMessage> {
        let history = self.history.lock().await;
        match filter {
            None => history.clone(),
            Some(f) => history
                .iter()
                .filter(|msg| {
                    if let Some(ref from) = f.from {
                        if &msg.from != from {
                            return false;
                        }
                    }
                    if let Some(ref to) = f.to {
                        if &msg.to != to {
                            return false;
                        }
                    }
                    if let Some(ref mt) = f.msg_type {
                        if &msg.msg_type != mt {
                            return false;
                        }
                    }
                    if let Some(since) = f.since {
                        if msg.timestamp < since {
                            return false;
                        }
                    }
                    true
                })
                .cloned()
                .collect(),
        }
    }
}

impl Default for MessageBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::types::SubagentType;

    #[tokio::test]
    async fn test_send_and_history() {
        let bus = MessageBus::new();
        let msg = AgentMessage::new(
            MessageSender::Agent(SubagentType::Reader),
            MessageTarget::Orchestrator,
            MessageType::TaskResult,
            "done".to_string(),
        );
        bus.send(msg).await;
        let history = bus.get_history(None).await;
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].content, "done");
    }

    #[tokio::test]
    async fn test_history_cap() {
        let bus = MessageBus::new();
        for i in 0..120 {
            let msg = AgentMessage::new(
                MessageSender::Orchestrator,
                MessageTarget::Broadcast,
                MessageType::StatusUpdate,
                format!("msg-{}", i),
            );
            bus.send(msg).await;
        }
        let history = bus.get_history(None).await;
        assert_eq!(history.len(), MAX_HISTORY);
    }

    #[tokio::test]
    async fn test_filtered_history() {
        let bus = MessageBus::new();
        bus.send(AgentMessage::new(
            MessageSender::Agent(SubagentType::Reader),
            MessageTarget::Orchestrator,
            MessageType::TaskResult,
            "from reader".to_string(),
        ))
        .await;
        bus.send(AgentMessage::new(
            MessageSender::Agent(SubagentType::Coder),
            MessageTarget::Orchestrator,
            MessageType::TaskResult,
            "from coder".to_string(),
        ))
        .await;

        let filter = MessageFilter {
            from: Some(MessageSender::Agent(SubagentType::Reader)),
            ..Default::default()
        };
        let results = bus.get_history(Some(&filter)).await;
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].content, "from reader");
    }
}
