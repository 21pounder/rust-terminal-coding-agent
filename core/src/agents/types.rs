//! Foundation types for the multi-agent system

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// Types of specialized sub-agents
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubagentType {
    Coordinator,
    Reader,
    Coder,
    Reviewer,
}

impl fmt::Display for SubagentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Coordinator => write!(f, "coordinator"),
            Self::Reader => write!(f, "reader"),
            Self::Coder => write!(f, "coder"),
            Self::Reviewer => write!(f, "reviewer"),
        }
    }
}

impl FromStr for SubagentType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "coordinator" => Ok(Self::Coordinator),
            "reader" => Ok(Self::Reader),
            "coder" => Ok(Self::Coder),
            "reviewer" => Ok(Self::Reviewer),
            _ => Err(format!("Unknown agent type: {}", s)),
        }
    }
}

/// Execution mode for multi-agent tasks
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionMode {
    /// Single agent handles the entire task
    Single,
    /// Multiple agents run in parallel
    Parallel,
    /// Coordinator dispatches to sub-agents
    Coordinator,
}

impl Default for ExecutionMode {
    fn default() -> Self {
        Self::Single
    }
}

/// Configuration for a multi-agent instance
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiAgentConfig {
    pub name: String,
    pub agent_type: SubagentType,
    pub description: String,
    pub system_prompt: String,
    pub can_dispatch: bool,
    pub allowed_tools: Vec<String>,
    pub max_steps: usize,
}

/// Result from a multi-agent execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentResult {
    pub agent: SubagentType,
    pub task: String,
    pub output: String,
    pub success: bool,
    pub duration_ms: u64,
    pub token_usage: TokenUsageSummary,
}

/// Lightweight token usage for multi-agent results
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TokenUsageSummary {
    pub input_tokens: u32,
    pub output_tokens: u32,
}

/// Who sent a message
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageSender {
    Agent(SubagentType),
    Orchestrator,
    User,
}

/// Who a message targets
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageTarget {
    Agent(SubagentType),
    Broadcast,
    Orchestrator,
}

/// Type of inter-agent message
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageType {
    TaskAssignment,
    TaskResult,
    Query,
    Response,
    StatusUpdate,
    Error,
}

/// A message passed between agents
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMessage {
    pub id: String,
    pub from: MessageSender,
    pub to: MessageTarget,
    pub msg_type: MessageType,
    pub content: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub metadata: HashMap<String, serde_json::Value>,
}

impl AgentMessage {
    pub fn new(
        from: MessageSender,
        to: MessageTarget,
        msg_type: MessageType,
        content: String,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            from,
            to,
            msg_type,
            content,
            timestamp: chrono::Utc::now(),
            metadata: HashMap::new(),
        }
    }
}

/// Status of a task in the pool
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStatus {
    Pending,
    Running,
    Completed,
    Failed,
}

/// A task to be executed by an agent
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentTask {
    pub id: String,
    pub agent: SubagentType,
    pub task: String,
    pub context: HashMap<String, String>,
    pub priority: u32,
    pub dependencies: Vec<String>,
    pub status: TaskStatus,
    pub result: Option<AgentResult>,
}

impl AgentTask {
    pub fn new(agent: SubagentType, task: String) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            agent,
            task,
            context: HashMap::new(),
            priority: 0,
            dependencies: Vec::new(),
            status: TaskStatus::Pending,
            result: None,
        }
    }

    pub fn with_priority(mut self, priority: u32) -> Self {
        self.priority = priority;
        self
    }

    pub fn with_dependencies(mut self, deps: Vec<String>) -> Self {
        self.dependencies = deps;
        self
    }

    pub fn with_context(mut self, key: String, value: String) -> Self {
        self.context.insert(key, value);
        self
    }
}

/// An entry in the shared context store
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedContextEntry {
    pub key: String,
    pub value: serde_json::Value,
    pub set_by: SubagentType,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub version: u64,
}

/// A parsed dispatch command from the Coordinator
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DispatchCommand {
    pub agent: SubagentType,
    pub task: String,
}
