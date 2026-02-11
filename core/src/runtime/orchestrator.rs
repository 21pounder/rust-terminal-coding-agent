//! Orchestrator - Execution mode coordinator

use crate::agents::registry::AgentRegistry;
use crate::agents::router::Router;
use crate::agents::types::{
    AgentResult, AgentTask, ExecutionMode, SubagentType,
};
use crate::config::ResolvedLlmConfig;
use crate::runtime::bus::MessageBus;
use crate::runtime::pool::AgentPool;
use crate::runtime::shared::SharedContext;
use std::collections::HashMap;
use std::sync::Arc;

/// Result from orchestrator execution
#[derive(Debug, Clone)]
pub struct OrchestratorResult {
    pub mode: ExecutionMode,
    pub results: Vec<AgentResult>,
    pub success: bool,
    pub duration_ms: u64,
}

/// Orchestrator ties together pool, bus, shared_context, and router
pub struct Orchestrator {
    registry: AgentRegistry,
    pool: AgentPool,
    #[allow(dead_code)]
    bus: Arc<MessageBus>,
    shared_context: Arc<SharedContext>,
    router: Router,
    project_path: String,
}

impl Orchestrator {
    pub fn new(
        llm_config: ResolvedLlmConfig,
        project_path: String,
    ) -> Self {
        let bus = Arc::new(MessageBus::new());
        let shared_context = Arc::new(SharedContext::new());
        let registry = AgentRegistry::new(
            llm_config,
            bus.clone(),
            shared_context.clone(),
            project_path.clone(),
        );

        Self {
            registry,
            pool: AgentPool::new(),
            bus,
            shared_context,
            router: Router::new(),
            project_path,
        }
    }

    /// Detect the best agent for a task
    pub fn detect_agent(&self, task: &str) -> SubagentType {
        self.router.route(task)
    }

    /// Detect the best execution mode for a task
    pub fn detect_mode(&self, task: &str) -> ExecutionMode {
        self.router.recommend_mode(task)
    }

    /// Execute a task with the given mode, or auto-detect mode
    pub async fn execute(
        &mut self,
        task: &str,
        mode: Option<ExecutionMode>,
        context: HashMap<String, String>,
    ) -> crate::error::Result<OrchestratorResult> {
        let start = std::time::Instant::now();
        let mode = mode.unwrap_or_else(|| self.detect_mode(task));

        // Store context in shared state
        for (k, v) in &context {
            self.shared_context
                .set(
                    k.clone(),
                    serde_json::Value::String(v.clone()),
                    SubagentType::Coordinator,
                )
                .await;
        }

        let results = match mode {
            ExecutionMode::Single => self.execute_single(task).await?,
            ExecutionMode::Parallel => self.execute_parallel(task).await?,
            ExecutionMode::Coordinator => self.execute_coordinator(task).await?,
        };

        let success = results.iter().all(|r| r.success);
        Ok(OrchestratorResult {
            mode,
            results,
            success,
            duration_ms: start.elapsed().as_millis() as u64,
        })
    }

    /// Route to one agent and execute directly
    async fn execute_single(&mut self, task: &str) -> crate::error::Result<Vec<AgentResult>> {
        let agent_type = self.detect_agent(task);
        let agent = self.registry.get(agent_type).await?;
        let result = agent.execute(task, &self.project_path).await?;
        Ok(vec![result])
    }

    /// Create multiple tasks and run them in parallel via the pool
    async fn execute_parallel(&mut self, task: &str) -> crate::error::Result<Vec<AgentResult>> {
        // For parallel mode, we create tasks for reader and coder
        let reader_task = AgentTask::new(SubagentType::Reader, task.to_string()).with_priority(1);
        let coder_task = AgentTask::new(SubagentType::Coder, task.to_string()).with_priority(1);

        self.pool.submit(reader_task).await;
        self.pool.submit(coder_task).await;

        // Execute via pool with a simple executor that delegates to registry
        // For now, run sequentially since registry requires &mut self
        let mut results = Vec::new();
        let reader = self.registry.get(SubagentType::Reader).await?;
        let r1 = reader.execute(task, &self.project_path).await?;
        results.push(r1);

        let coder = self.registry.get(SubagentType::Coder).await?;
        let r2 = coder.execute(task, &self.project_path).await?;
        results.push(r2);

        self.pool.clear().await;
        Ok(results)
    }

    /// Run Coordinator -> parse dispatches -> execute sub-tasks -> synthesize
    async fn execute_coordinator(
        &mut self,
        task: &str,
    ) -> crate::error::Result<Vec<AgentResult>> {
        let mut all_results = Vec::new();

        // Step 1: Run coordinator to get dispatch commands
        let coordinator = self.registry.get(SubagentType::Coordinator).await?;
        let coord_result = coordinator.execute(task, &self.project_path).await?;

        // Parse dispatches from coordinator output
        let dispatch_regex = regex::Regex::new(r"\[DISPATCH:(\w+)\]\s*(.+)").unwrap();
        let mut dispatches = Vec::new();
        for cap in dispatch_regex.captures_iter(&coord_result.output) {
            if let (Some(agent_str), Some(sub_task)) = (cap.get(1), cap.get(2)) {
                if let Ok(agent) = agent_str.as_str().parse::<SubagentType>() {
                    dispatches.push((agent, sub_task.as_str().to_string()));
                }
            }
        }

        all_results.push(coord_result);

        // Step 2: Execute dispatched sub-tasks
        for (agent_type, sub_task) in dispatches {
            let agent = self.registry.get(agent_type).await?;
            let result = agent.execute(&sub_task, &self.project_path).await?;
            all_results.push(result);
        }

        Ok(all_results)
    }
}
