//! Runtime infrastructure for multi-agent coordination

pub mod bus;
pub mod context_compressor;
pub mod orchestrator;
pub mod pool;
pub mod shared;

pub use bus::{MessageBus, MessageFilter};
pub use context_compressor::{
    BudgetUsage, CompressionConfig, CompressionStrategy, ContextCompressor, MessageEntry,
    TokenBudget,
};
pub use orchestrator::{Orchestrator, OrchestratorResult};
pub use pool::{AgentPool, PoolStatus, TaskExecutor};
pub use shared::{ContextChange, SharedContext};
