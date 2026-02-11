//! ReviewerAgent - Specialized in code review

use crate::agents::base::{BaseMultiAgent, MultiAgent};
use crate::agents::types::{
    AgentResult, MessageTarget, MessageType, SubagentType, TokenUsageSummary,
};
use crate::runtime::bus::MessageBus;
use crate::runtime::shared::SharedContext;
use async_trait::async_trait;
use std::sync::Arc;

/// Agent specialized in reviewing code
pub struct ReviewerAgent {
    base: BaseMultiAgent,
}

impl ReviewerAgent {
    pub async fn new(
        llm_config: crate::config::ResolvedLlmConfig,
        bus: Arc<MessageBus>,
        shared_context: Arc<SharedContext>,
        project_path: String,
    ) -> crate::error::Result<Self> {
        let configs = crate::config::agents::get_agent_configs();
        let config = configs
            .get(&SubagentType::Reviewer)
            .cloned()
            .expect("Reviewer config must exist");

        let base = BaseMultiAgent::new(config, llm_config, bus, shared_context, project_path).await?;
        Ok(Self { base })
    }
}

#[async_trait]
impl MultiAgent for ReviewerAgent {
    async fn execute(
        &mut self,
        task: &str,
        project_path: &str,
    ) -> crate::error::Result<AgentResult> {
        let start = std::time::Instant::now();

        // Read any context from Coder agent
        if let Some(coder_ctx) = self.base.read_context("coder_result").await {
            tracing::debug!("Reviewer received coder context: {:?}", coder_ctx);
        }

        self.base
            .send_message(
                MessageTarget::Orchestrator,
                MessageType::StatusUpdate,
                format!("Reviewer checking: {}", task),
            )
            .await;

        let execution = self
            .base
            .agent_core
            .execute_task_with_context(task, std::path::Path::new(project_path))
            .await?;

        // Write review results to shared context
        self.base
            .write_context(
                format!("reviewer_result_{}", uuid::Uuid::new_v4()),
                serde_json::json!({
                    "task": task,
                    "output": &execution.final_result,
                    "success": execution.success,
                }),
            )
            .await;

        Ok(AgentResult {
            agent: SubagentType::Reviewer,
            task: task.to_string(),
            output: execution.final_result,
            success: execution.success,
            duration_ms: start.elapsed().as_millis() as u64,
            token_usage: TokenUsageSummary::default(),
        })
    }

    fn agent_type(&self) -> SubagentType {
        SubagentType::Reviewer
    }

    fn name(&self) -> &str {
        &self.base.config.name
    }

    fn description(&self) -> &str {
        &self.base.config.description
    }

    fn can_dispatch(&self) -> bool {
        false
    }

    fn allowed_tools(&self) -> &[String] {
        &self.base.config.allowed_tools
    }
}
