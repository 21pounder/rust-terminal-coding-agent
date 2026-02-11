//! CoordinatorAgent - Dispatches tasks to specialized agents

use crate::agents::base::{BaseMultiAgent, MultiAgent};
use crate::agents::types::{
    AgentResult, DispatchCommand, MessageTarget, MessageType, SubagentType, TokenUsageSummary,
};
use crate::runtime::bus::MessageBus;
use crate::runtime::shared::SharedContext;
use async_trait::async_trait;
use regex::Regex;
use std::sync::Arc;

/// Agent that coordinates work by dispatching to specialized agents
pub struct CoordinatorAgent {
    base: BaseMultiAgent,
    pending_dispatches: Vec<DispatchCommand>,
    dispatch_regex: Regex,
}

impl CoordinatorAgent {
    pub async fn new(
        llm_config: crate::config::ResolvedLlmConfig,
        bus: Arc<MessageBus>,
        shared_context: Arc<SharedContext>,
        project_path: String,
    ) -> crate::error::Result<Self> {
        let configs = crate::config::agents::get_agent_configs();
        let config = configs
            .get(&SubagentType::Coordinator)
            .cloned()
            .expect("Coordinator config must exist");

        let base = BaseMultiAgent::new(config, llm_config, bus, shared_context, project_path).await?;

        Ok(Self {
            base,
            pending_dispatches: Vec::new(),
            dispatch_regex: Regex::new(r"\[DISPATCH:(\w+)\]\s*(.+)").unwrap(),
        })
    }

    /// Parse dispatch commands from agent output
    pub fn parse_dispatches(&mut self, output: &str) -> Vec<DispatchCommand> {
        let mut dispatches = Vec::new();
        for cap in self.dispatch_regex.captures_iter(output) {
            if let (Some(agent_str), Some(task)) = (cap.get(1), cap.get(2)) {
                if let Ok(agent) = agent_str.as_str().parse::<SubagentType>() {
                    dispatches.push(DispatchCommand {
                        agent,
                        task: task.as_str().to_string(),
                    });
                }
            }
        }
        self.pending_dispatches.extend(dispatches.clone());
        dispatches
    }

    /// Take all pending dispatches (drains the queue)
    pub fn take_dispatches(&mut self) -> Vec<DispatchCommand> {
        std::mem::take(&mut self.pending_dispatches)
    }

    /// Summarize results from sub-agents into a coherent response
    pub fn summarize_results(results: &[AgentResult]) -> String {
        let mut summary = String::from("## Agent Results Summary\n\n");
        for result in results {
            summary.push_str(&format!(
                "### {} ({})\n{}\n\n",
                result.agent,
                if result.success { "success" } else { "failed" },
                result.output
            ));
        }
        summary
    }
}

#[async_trait]
impl MultiAgent for CoordinatorAgent {
    async fn execute(
        &mut self,
        task: &str,
        project_path: &str,
    ) -> crate::error::Result<AgentResult> {
        let start = std::time::Instant::now();

        self.base
            .send_message(
                MessageTarget::Broadcast,
                MessageType::StatusUpdate,
                format!("Coordinator starting: {}", task),
            )
            .await;

        let execution = self
            .base
            .agent_core
            .execute_task_with_context(task, std::path::Path::new(project_path))
            .await?;

        // Parse any dispatch commands from the output
        self.parse_dispatches(&execution.final_result);

        Ok(AgentResult {
            agent: SubagentType::Coordinator,
            task: task.to_string(),
            output: execution.final_result,
            success: execution.success,
            duration_ms: start.elapsed().as_millis() as u64,
            token_usage: TokenUsageSummary::default(),
        })
    }

    fn agent_type(&self) -> SubagentType {
        SubagentType::Coordinator
    }

    fn name(&self) -> &str {
        &self.base.config.name
    }

    fn description(&self) -> &str {
        &self.base.config.description
    }

    fn can_dispatch(&self) -> bool {
        true
    }

    fn allowed_tools(&self) -> &[String] {
        &self.base.config.allowed_tools
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_dispatches() {
        let regex = Regex::new(r"\[DISPATCH:(\w+)\]\s*(.+)").unwrap();
        let output = "[DISPATCH:reader] Analyze the code\n[DISPATCH:coder] Fix the bug\n[DISPATCH:reviewer] Review changes";

        let mut dispatches = Vec::new();
        for cap in regex.captures_iter(output) {
            if let (Some(agent_str), Some(task)) = (cap.get(1), cap.get(2)) {
                if let Ok(agent) = agent_str.as_str().parse::<SubagentType>() {
                    dispatches.push(DispatchCommand {
                        agent,
                        task: task.as_str().to_string(),
                    });
                }
            }
        }

        assert_eq!(dispatches.len(), 3);
        assert_eq!(dispatches[0].agent, SubagentType::Reader);
        assert_eq!(dispatches[1].agent, SubagentType::Coder);
        assert_eq!(dispatches[2].agent, SubagentType::Reviewer);
    }

    #[test]
    fn test_summarize_results() {
        let results = vec![AgentResult {
            agent: SubagentType::Reader,
            task: "analyze".to_string(),
            output: "Found 3 files".to_string(),
            success: true,
            duration_ms: 100,
            token_usage: TokenUsageSummary::default(),
        }];
        let summary = CoordinatorAgent::summarize_results(&results);
        assert!(summary.contains("reader"));
        assert!(summary.contains("Found 3 files"));
    }
}
