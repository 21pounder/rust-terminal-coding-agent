//! Minimal configuration module for tca-core
//!
//! Only exports pure data types. All loading logic is in CLI layer.

pub mod agents;
pub mod types;

pub use types::{DifyConfig, ModelParams, Protocol, ResolvedLlmConfig};
