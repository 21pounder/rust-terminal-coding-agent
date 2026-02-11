//! Skills system - loads and manages skill definitions from SKILL.md files

pub mod loader;
pub mod types;

pub use loader::SkillLoader;
pub use types::{Skill, SkillMetadata};
