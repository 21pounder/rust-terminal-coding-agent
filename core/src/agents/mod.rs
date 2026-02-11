//! Multi-agent system - specialized agents with independent contexts

pub mod base;
pub mod coder;
pub mod coordinator;
pub mod reader;
pub mod registry;
pub mod reviewer;
pub mod router;
pub mod types;

pub use base::{BaseMultiAgent, MultiAgent};
pub use coder::CoderAgent;
pub use coordinator::CoordinatorAgent;
pub use reader::ReaderAgent;
pub use registry::AgentRegistry;
pub use reviewer::ReviewerAgent;
pub use router::Router;
pub use types::{
    AgentMessage, AgentResult, AgentTask, DispatchCommand, ExecutionMode, MessageSender,
    MessageTarget, MessageType, MultiAgentConfig, SharedContextEntry, SubagentType, TaskStatus,
    TokenUsageSummary,
};
