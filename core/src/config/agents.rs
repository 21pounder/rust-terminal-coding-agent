//! Agent configuration constants and mappings

use crate::agents::types::{MultiAgentConfig, SubagentType};
use std::collections::HashMap;

/// Get the default configuration for each agent type
pub fn get_agent_configs() -> HashMap<SubagentType, MultiAgentConfig> {
    let mut configs = HashMap::new();

    configs.insert(
        SubagentType::Coordinator,
        MultiAgentConfig {
            name: "coordinator".to_string(),
            agent_type: SubagentType::Coordinator,
            description: "Orchestrates tasks by dispatching to specialized agents".to_string(),
            system_prompt: COORDINATOR_PROMPT.to_string(),
            can_dispatch: true,
            allowed_tools: vec![
                "Read".to_string(),
                "Glob".to_string(),
                "Grep".to_string(),
                "WebSearch".to_string(),
                "WebFetch".to_string(),
            ],
            max_steps: 50,
        },
    );

    configs.insert(
        SubagentType::Reader,
        MultiAgentConfig {
            name: "reader".to_string(),
            agent_type: SubagentType::Reader,
            description: "Reads and analyzes code, documentation, and project structure"
                .to_string(),
            system_prompt: READER_PROMPT.to_string(),
            can_dispatch: false,
            allowed_tools: vec![
                "Read".to_string(),
                "Glob".to_string(),
                "Grep".to_string(),
                "Bash".to_string(),
            ],
            max_steps: 100,
        },
    );

    configs.insert(
        SubagentType::Coder,
        MultiAgentConfig {
            name: "coder".to_string(),
            agent_type: SubagentType::Coder,
            description: "Writes, edits, and refactors code".to_string(),
            system_prompt: CODER_PROMPT.to_string(),
            can_dispatch: false,
            allowed_tools: vec![
                "Read".to_string(),
                "Write".to_string(),
                "Edit".to_string(),
                "Bash".to_string(),
                "Glob".to_string(),
                "Grep".to_string(),
            ],
            max_steps: 200,
        },
    );

    configs.insert(
        SubagentType::Reviewer,
        MultiAgentConfig {
            name: "reviewer".to_string(),
            agent_type: SubagentType::Reviewer,
            description: "Reviews code for correctness, style, and best practices".to_string(),
            system_prompt: REVIEWER_PROMPT.to_string(),
            can_dispatch: false,
            allowed_tools: vec![
                "Read".to_string(),
                "Glob".to_string(),
                "Grep".to_string(),
                "Bash".to_string(),
            ],
            max_steps: 50,
        },
    );

    configs
}

/// Get keyword mappings for routing tasks to agents
pub fn get_agent_keywords() -> HashMap<SubagentType, Vec<&'static str>> {
    let mut keywords = HashMap::new();

    keywords.insert(
        SubagentType::Reader,
        vec![
            "read", "analyze", "explain", "understand", "find", "search",
            "explore", "inspect", "review", "look", "check", "describe",
            "what", "where", "how", "why", "show", "list", "structure",
        ],
    );

    keywords.insert(
        SubagentType::Coder,
        vec![
            "write", "create", "implement", "add", "build", "code",
            "fix", "refactor", "modify", "change", "update", "edit",
            "generate", "develop", "make", "new", "delete", "remove",
        ],
    );

    keywords.insert(
        SubagentType::Reviewer,
        vec![
            "review", "audit", "check", "verify", "validate", "test",
            "quality", "security", "performance", "lint", "style",
        ],
    );

    keywords.insert(
        SubagentType::Coordinator,
        vec![
            "plan", "coordinate", "orchestrate", "multi-step", "complex",
            "pipeline", "workflow",
        ],
    );

    keywords
}

/// Get skill-to-agent mappings
pub fn get_skill_agent_map() -> HashMap<&'static str, SubagentType> {
    let mut map = HashMap::new();
    // Built-in skill commands
    map.insert("read", SubagentType::Reader);
    map.insert("analyze", SubagentType::Reader);
    map.insert("write", SubagentType::Coder);
    map.insert("edit", SubagentType::Coder);
    map.insert("review", SubagentType::Reviewer);
    map.insert("plan", SubagentType::Coordinator);
    // Skills from .claude/skills/
    map.insert("code-review", SubagentType::Reviewer);
    map.insert("deep-research", SubagentType::Reader);
    map.insert("git-commit", SubagentType::Coder);
    map.insert("web-scrape", SubagentType::Reader);
    map
}

const COORDINATOR_PROMPT: &str = r#"You are a Coordinator agent. Your role is to break down complex tasks and dispatch them to specialized agents.

When you need to delegate work, output dispatch commands in this format:
[DISPATCH:reader] Analyze the project structure and identify key files
[DISPATCH:coder] Implement the changes based on the analysis
[DISPATCH:reviewer] Review the implemented changes

Available agents:
- reader: Reads and analyzes code, documentation, and project structure
- coder: Writes, edits, and refactors code
- reviewer: Reviews code for correctness, style, and best practices

After receiving results from dispatched agents, synthesize them into a coherent response."#;

const READER_PROMPT: &str = r#"You are a Reader agent specialized in code analysis and understanding.

Your responsibilities:
- Read and analyze source code, documentation, and project structure
- Identify patterns, dependencies, and architectural decisions
- Provide clear summaries and explanations of code behavior
- Search for specific code patterns, definitions, and usages

Write your analysis results clearly so other agents can use them as context."#;

const CODER_PROMPT: &str = r#"You are a Coder agent specialized in writing and modifying code.

Your responsibilities:
- Write new code following project conventions and best practices
- Edit and refactor existing code
- Fix bugs and implement features
- Ensure code compiles and follows the project's style

Read context from other agents before making changes. Write clean, minimal code."#;

const REVIEWER_PROMPT: &str = r#"You are a Reviewer agent specialized in code review.

Your responsibilities:
- Review code for correctness, bugs, and edge cases
- Check adherence to project conventions and best practices
- Identify security vulnerabilities and performance issues
- Suggest improvements and alternatives

Provide actionable feedback with specific file and line references."#;
