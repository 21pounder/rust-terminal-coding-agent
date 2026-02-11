//! AgentPool - Task scheduler with priority, dependency resolution, and concurrency limits

use crate::agents::types::{AgentResult, AgentTask, TaskStatus, TokenUsageSummary};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Default task timeout in seconds
const DEFAULT_TIMEOUT_SECS: u64 = 300;

/// Default max concurrent tasks
const DEFAULT_MAX_CONCURRENT: usize = 4;

/// Type alias for task executor function
pub type TaskExecutor = Arc<
    dyn Fn(AgentTask) -> Pin<Box<dyn Future<Output = AgentResult> + Send>> + Send + Sync,
>;

/// Status summary of the pool
#[derive(Debug, Clone)]
pub struct PoolStatus {
    pub pending: usize,
    pub running: usize,
    pub completed: usize,
    pub failed: usize,
}

/// Task scheduler with priority queue, dependency resolution, and concurrency limits
pub struct AgentPool {
    pending: Arc<Mutex<Vec<AgentTask>>>,
    running: Arc<Mutex<HashMap<String, AgentTask>>>,
    completed: Arc<Mutex<HashMap<String, AgentTask>>>,
    max_concurrent: usize,
    timeout_secs: u64,
}

impl AgentPool {
    pub fn new() -> Self {
        Self {
            pending: Arc::new(Mutex::new(Vec::new())),
            running: Arc::new(Mutex::new(HashMap::new())),
            completed: Arc::new(Mutex::new(HashMap::new())),
            max_concurrent: DEFAULT_MAX_CONCURRENT,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        }
    }

    pub fn with_max_concurrent(mut self, max: usize) -> Self {
        self.max_concurrent = max;
        self
    }

    pub fn with_timeout(mut self, secs: u64) -> Self {
        self.timeout_secs = secs;
        self
    }

    /// Submit a task to the pool
    pub async fn submit(&self, task: AgentTask) {
        let mut pending = self.pending.lock().await;
        pending.push(task);
        // Sort by priority descending (higher priority first)
        pending.sort_by(|a, b| b.priority.cmp(&a.priority));
    }

    /// Submit multiple tasks
    pub async fn submit_all(&self, tasks: Vec<AgentTask>) {
        let mut pending = self.pending.lock().await;
        pending.extend(tasks);
        pending.sort_by(|a, b| b.priority.cmp(&a.priority));
    }

    /// Get the next task whose dependencies are all completed
    async fn get_next_ready_task(&self) -> Option<AgentTask> {
        let completed = self.completed.lock().await;
        let completed_ids: Vec<String> = completed.keys().cloned().collect();
        drop(completed);

        let mut pending = self.pending.lock().await;
        let pos = pending.iter().position(|task| {
            task.dependencies
                .iter()
                .all(|dep| completed_ids.contains(dep))
        });

        pos.map(|i| {
            let mut task = pending.remove(i);
            task.status = TaskStatus::Running;
            task
        })
    }

    /// Run tasks in parallel up to max_concurrent limit
    pub async fn run_parallel(&self, executor: TaskExecutor) -> Vec<AgentResult> {
        let mut results = Vec::new();
        let timeout_duration = std::time::Duration::from_secs(self.timeout_secs);

        loop {
            let running_count = self.running.lock().await.len();
            if running_count >= self.max_concurrent {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                continue;
            }

            let task = self.get_next_ready_task().await;
            match task {
                Some(task) => {
                    let task_id = task.id.clone();
                    self.running
                        .lock()
                        .await
                        .insert(task_id.clone(), task.clone());

                    let executor = executor.clone();
                    let running = self.running.clone();
                    let completed = self.completed.clone();

                    let handle = tokio::spawn(async move {
                        let result =
                            tokio::time::timeout(timeout_duration, (executor)(task.clone())).await;

                        let agent_result = match result {
                            Ok(r) => r,
                            Err(_) => AgentResult {
                                agent: task.agent,
                                task: task.task.clone(),
                                output: "Task timed out".to_string(),
                                success: false,
                                duration_ms: timeout_duration.as_millis() as u64,
                                token_usage: TokenUsageSummary::default(),
                            },
                        };

                        running.lock().await.remove(&task_id);
                        let mut completed_task = task;
                        completed_task.status = if agent_result.success {
                            TaskStatus::Completed
                        } else {
                            TaskStatus::Failed
                        };
                        completed_task.result = Some(agent_result.clone());
                        completed.lock().await.insert(task_id, completed_task);

                        agent_result
                    });

                    match handle.await {
                        Ok(result) => results.push(result),
                        Err(e) => {
                            tracing::error!("Task join error: {}", e);
                        }
                    }
                }
                None => {
                    // No ready tasks - check if we're done
                    let pending_empty = self.pending.lock().await.is_empty();
                    let running_empty = self.running.lock().await.is_empty();
                    if pending_empty && running_empty {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
        }

        results
    }

    /// Run tasks sequentially in priority order
    pub async fn run_sequential(&self, executor: TaskExecutor) -> Vec<AgentResult> {
        let mut results = Vec::new();
        let timeout_duration = std::time::Duration::from_secs(self.timeout_secs);

        loop {
            let task = self.get_next_ready_task().await;
            match task {
                Some(task) => {
                    let task_id = task.id.clone();
                    self.running
                        .lock()
                        .await
                        .insert(task_id.clone(), task.clone());

                    let result =
                        tokio::time::timeout(timeout_duration, (executor)(task.clone())).await;

                    let agent_result = match result {
                        Ok(r) => r,
                        Err(_) => AgentResult {
                            agent: task.agent,
                            task: task.task.clone(),
                            output: "Task timed out".to_string(),
                            success: false,
                            duration_ms: timeout_duration.as_millis() as u64,
                            token_usage: TokenUsageSummary::default(),
                        },
                    };

                    self.running.lock().await.remove(&task_id);
                    let mut completed_task = task;
                    completed_task.status = if agent_result.success {
                        TaskStatus::Completed
                    } else {
                        TaskStatus::Failed
                    };
                    completed_task.result = Some(agent_result.clone());
                    self.completed
                        .lock()
                        .await
                        .insert(task_id, completed_task);

                    results.push(agent_result);
                }
                None => {
                    let pending_empty = self.pending.lock().await.is_empty();
                    if pending_empty {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
        }

        results
    }

    /// Get current pool status
    pub async fn status(&self) -> PoolStatus {
        let pending = self.pending.lock().await.len();
        let running = self.running.lock().await.len();
        let completed_map = self.completed.lock().await;
        let completed = completed_map
            .values()
            .filter(|t| t.status == TaskStatus::Completed)
            .count();
        let failed = completed_map
            .values()
            .filter(|t| t.status == TaskStatus::Failed)
            .count();
        PoolStatus {
            pending,
            running,
            completed,
            failed,
        }
    }

    /// Get results for all completed tasks
    pub async fn get_results(&self) -> Vec<AgentResult> {
        self.completed
            .lock()
            .await
            .values()
            .filter_map(|t| t.result.clone())
            .collect()
    }

    /// Clear all tasks
    pub async fn clear(&self) {
        self.pending.lock().await.clear();
        self.running.lock().await.clear();
        self.completed.lock().await.clear();
    }
}

impl Default for AgentPool {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::types::SubagentType;

    fn make_task(id: &str, agent: SubagentType, priority: u32) -> AgentTask {
        let mut t = AgentTask::new(agent, format!("task-{}", id));
        t.id = id.to_string();
        t.priority = priority;
        t
    }

    fn mock_executor() -> TaskExecutor {
        Arc::new(|task: AgentTask| {
            Box::pin(async move {
                AgentResult {
                    agent: task.agent,
                    task: task.task.clone(),
                    output: format!("done: {}", task.task),
                    success: true,
                    duration_ms: 1,
                    token_usage: TokenUsageSummary::default(),
                }
            })
        })
    }

    #[tokio::test]
    async fn test_submit_and_priority() {
        let pool = AgentPool::new();
        pool.submit(make_task("a", SubagentType::Reader, 1)).await;
        pool.submit(make_task("b", SubagentType::Coder, 10)).await;

        let status = pool.status().await;
        assert_eq!(status.pending, 2);

        // Higher priority task should come first
        let next = pool.get_next_ready_task().await.unwrap();
        assert_eq!(next.id, "b");
    }

    #[tokio::test]
    async fn test_sequential_execution() {
        let pool = AgentPool::new();
        pool.submit(make_task("1", SubagentType::Reader, 0)).await;
        pool.submit(make_task("2", SubagentType::Coder, 0)).await;

        let results = pool.run_sequential(mock_executor()).await;
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.success));
    }

    #[tokio::test]
    async fn test_dependency_resolution() {
        let pool = AgentPool::new();
        pool.submit(make_task("1", SubagentType::Reader, 0)).await;

        let mut dep_task = make_task("2", SubagentType::Coder, 0);
        dep_task.dependencies = vec!["1".to_string()];
        pool.submit(dep_task).await;

        // Task 2 should not be ready yet
        let next = pool.get_next_ready_task().await.unwrap();
        assert_eq!(next.id, "1");
    }
}
