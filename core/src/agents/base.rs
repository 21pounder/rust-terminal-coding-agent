//! MultiAgent trait and BaseMultiAgent implementation

use crate::agents::types::{AgentResult, SubagentType};
use crate::runtime::bus::MessageBus;
use crate::runtime::shared::SharedContext;
use async_trait::async_trait;
use std::sync::Arc;

/// Trait for all multi-agent implementations
#[async_trait]
pub trait MultiAgent: Send + Sync {
    /// Execute a task and return the result
    async fn execute(&mut self, task: &str, project_path: &str) -> crate::error::Result<AgentResult>;

    /// Get the agent type
    fn agent_type(&self) -> SubagentType;

    /// Get the agent name
    fn name(&self) -> &str;

    /// Get the agent description
    fn description(&self) -> &str;

    /// Whether this agent can dispatch to other agents
    fn can_dispatch(&self) -> bool;

    /// Get the list of allowed tools
    fn allowed_tools(&self) -> &[String];
}

/// Base implementation that wraps an AgentCore with multi-agent infrastructure
pub struct BaseMultiAgent {
    pub agent_core: crate::agent::AgentCore,
    pub config: crate::agents::types::MultiAgentConfig,
    pub bus: Arc<MessageBus>,
    pub shared_context: Arc<SharedContext>,
    pub project_path: String,
}

impl BaseMultiAgent {
    /// Create a new BaseMultiAgent from a resolved LLM config and multi-agent config
    pub async fn new(
        multi_config: crate::agents::types::MultiAgentConfig,
        llm_config: crate::config::ResolvedLlmConfig,
        bus: Arc<MessageBus>,
        shared_context: Arc<SharedContext>,
        project_path: String,
    ) -> crate::error::Result<Self> {
        let agent_config = crate::agent::AgentConfig {
            max_steps: multi_config.max_steps,
            enable_lakeview: false,
            tools: multi_config.allowed_tools.clone(),
            output_mode: crate::agent::OutputMode::Normal,
            system_prompt: Some(multi_config.system_prompt.clone()),
        };

        let agent_core = crate::agent::AgentBuilder::new(llm_config)
            .with_agent_config(agent_config)
            .build()
            .await?;

        Ok(Self {
            agent_core,
            config: multi_config,
            bus,
            shared_context,
            project_path,
        })
    }

    /// Send a message via the bus
    pub async fn send_message(
        &self,
        to: crate::agents::types::MessageTarget,
        msg_type: crate::agents::types::MessageType,
        content: String,
    ) {
        let msg = crate::agents::types::AgentMessage::new(
            crate::agents::types::MessageSender::Agent(self.config.agent_type),
            to,
            msg_type,
            content,
        );
        self.bus.send(msg).await;
    }

    /// Broadcast a message to all agents
    pub async fn broadcast_message(&self, content: String) {
        self.bus
            .broadcast(
                crate::agents::types::MessageSender::Agent(self.config.agent_type),
                crate::agents::types::MessageType::StatusUpdate,
                content,
            )
            .await;
    }

    /// Read a value from shared context
    pub async fn read_context(&self, key: &str) -> Option<serde_json::Value> {
        self.shared_context.get(key).await
    }

    /// Write a value to shared context
    pub async fn write_context(&self, key: String, value: serde_json::Value) {
        self.shared_context
            .set(key, value, self.config.agent_type)
            .await;
    }
}
