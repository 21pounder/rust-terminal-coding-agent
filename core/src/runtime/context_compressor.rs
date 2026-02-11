//! ContextCompressor - Token budget management and multi-strategy compression

use serde::{Deserialize, Serialize};

/// Token budget allocation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBudget {
    pub total: u32,
    pub system: u32,
    pub history: u32,
    pub current: u32,
    pub reserved: u32,
}

impl Default for TokenBudget {
    fn default() -> Self {
        Self {
            total: 200_000,
            system: 10_000,
            history: 150_000,
            current: 30_000,
            reserved: 10_000,
        }
    }
}

/// Compression strategy
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompressionStrategy {
    /// Keep last N messages plus important ones
    SlidingWindow,
    /// Compress old messages into a summary
    Summarize,
    /// Truncate tool output, then sliding window, then summarize
    Hybrid,
}

impl Default for CompressionStrategy {
    fn default() -> Self {
        Self::Hybrid
    }
}

/// Configuration for compression behavior
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionConfig {
    pub strategy: CompressionStrategy,
    pub max_messages: usize,
    pub max_tool_output_length: usize,
    pub summary_threshold: f32,
}

impl Default for CompressionConfig {
    fn default() -> Self {
        Self {
            strategy: CompressionStrategy::Hybrid,
            max_messages: 50,
            max_tool_output_length: 2000,
            summary_threshold: 0.7,
        }
    }
}

/// Lightweight message entry for compression operations
#[derive(Debug, Clone)]
pub struct MessageEntry {
    pub role: String,
    pub content: String,
    pub is_tool_output: bool,
    pub is_important: bool,
}

/// Budget usage report
#[derive(Debug, Clone)]
pub struct BudgetUsage {
    pub total_tokens: u32,
    pub budget_total: u32,
    pub usage_ratio: f32,
    pub needs_compression: bool,
}

/// Context compressor with multi-strategy compression and token budget management.
/// Standalone from the existing ConversationManager (which lives inside each AgentCore).
pub struct ContextCompressor {
    budget: TokenBudget,
    config: CompressionConfig,
}

impl ContextCompressor {
    pub fn new() -> Self {
        Self {
            budget: TokenBudget::default(),
            config: CompressionConfig::default(),
        }
    }

    pub fn with_budget(mut self, budget: TokenBudget) -> Self {
        self.budget = budget;
        self
    }

    pub fn with_config(mut self, config: CompressionConfig) -> Self {
        self.config = config;
        self
    }

    /// Estimate token count for a string (CJK-aware: CJK chars count as ~2 tokens)
    pub fn estimate_tokens(text: &str) -> u32 {
        let mut count: u32 = 0;
        for ch in text.chars() {
            if is_cjk(ch) {
                count += 2;
            } else if ch.is_whitespace() {
                count += 0; // whitespace is typically part of adjacent tokens
            } else {
                count += 1;
            }
        }
        // Rough approximation: ~4 chars per token for non-CJK
        (count as f32 / 3.5).ceil() as u32
    }

    /// Check if compression is needed based on current token usage
    pub fn needs_compression(&self, messages: &[MessageEntry]) -> bool {
        let total: u32 = messages.iter().map(|m| Self::estimate_tokens(&m.content)).sum();
        let ratio = total as f32 / self.budget.history as f32;
        ratio >= self.config.summary_threshold
    }

    /// Compress messages using the configured strategy
    pub fn compress(&self, messages: Vec<MessageEntry>) -> Vec<MessageEntry> {
        match self.config.strategy {
            CompressionStrategy::SlidingWindow => self.sliding_window(messages),
            CompressionStrategy::Summarize => self.summarize(messages),
            CompressionStrategy::Hybrid => self.hybrid(messages),
        }
    }

    /// Truncate tool output content to max length
    pub fn truncate_tool_output(&self, messages: Vec<MessageEntry>) -> Vec<MessageEntry> {
        messages
            .into_iter()
            .map(|mut m| {
                if m.is_tool_output && m.content.len() > self.config.max_tool_output_length {
                    let truncated = &m.content[..self.config.max_tool_output_length];
                    m.content = format!(
                        "{}... [truncated, {} chars total]",
                        truncated,
                        m.content.len()
                    );
                }
                m
            })
            .collect()
    }

    /// Get current budget usage
    pub fn get_budget_usage(&self, messages: &[MessageEntry]) -> BudgetUsage {
        let total_tokens: u32 = messages.iter().map(|m| Self::estimate_tokens(&m.content)).sum();
        let ratio = total_tokens as f32 / self.budget.history as f32;
        BudgetUsage {
            total_tokens,
            budget_total: self.budget.total,
            usage_ratio: ratio,
            needs_compression: ratio >= self.config.summary_threshold,
        }
    }

    /// Sliding window: keep last N messages plus important ones
    fn sliding_window(&self, messages: Vec<MessageEntry>) -> Vec<MessageEntry> {
        if messages.len() <= self.config.max_messages {
            return messages;
        }

        let split = messages.len() - self.config.max_messages;
        let mut result: Vec<MessageEntry> = messages[..split]
            .iter()
            .filter(|m| m.is_important)
            .cloned()
            .collect();
        result.extend(messages[split..].iter().cloned());
        result
    }

    /// Summarize: compress old messages into a summary entry
    fn summarize(&self, messages: Vec<MessageEntry>) -> Vec<MessageEntry> {
        if messages.len() <= self.config.max_messages {
            return messages;
        }

        let keep_recent = self.config.max_messages / 2;
        let split = messages.len() - keep_recent;

        // Build summary of old messages
        let old_content: Vec<String> = messages[..split]
            .iter()
            .filter(|m| !m.is_tool_output)
            .map(|m| format!("[{}] {}", m.role, truncate_str(&m.content, 100)))
            .collect();

        let summary = MessageEntry {
            role: "system".to_string(),
            content: format!(
                "[Compressed context - {} messages summarized]\n{}",
                split,
                old_content.join("\n")
            ),
            is_tool_output: false,
            is_important: true,
        };

        let mut result = vec![summary];
        result.extend(messages[split..].iter().cloned());
        result
    }

    /// Hybrid: truncate tool output -> sliding window -> summarize if still over budget
    fn hybrid(&self, messages: Vec<MessageEntry>) -> Vec<MessageEntry> {
        let messages = self.truncate_tool_output(messages);

        if !self.needs_compression(&messages) {
            return messages;
        }

        let messages = self.sliding_window(messages);

        if !self.needs_compression(&messages) {
            return messages;
        }

        self.summarize(messages)
    }
}

impl Default for ContextCompressor {
    fn default() -> Self {
        Self::new()
    }
}

fn is_cjk(ch: char) -> bool {
    matches!(ch,
        '\u{4E00}'..='\u{9FFF}' |
        '\u{3400}'..='\u{4DBF}' |
        '\u{F900}'..='\u{FAFF}' |
        '\u{2E80}'..='\u{2EFF}' |
        '\u{3000}'..='\u{303F}' |
        '\u{3040}'..='\u{309F}' |
        '\u{30A0}'..='\u{30FF}' |
        '\u{AC00}'..='\u{D7AF}'
    )
}

fn truncate_str(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}...", &s[..max_len])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(role: &str, content: &str, tool: bool, important: bool) -> MessageEntry {
        MessageEntry {
            role: role.to_string(),
            content: content.to_string(),
            is_tool_output: tool,
            is_important: important,
        }
    }

    #[test]
    fn test_estimate_tokens() {
        let tokens = ContextCompressor::estimate_tokens("Hello world");
        assert!(tokens > 0);
    }

    #[test]
    fn test_estimate_tokens_cjk() {
        let ascii = ContextCompressor::estimate_tokens("hello");
        let cjk = ContextCompressor::estimate_tokens("你好世界");
        // CJK should estimate higher per-character
        assert!(cjk > ascii);
    }

    #[test]
    fn test_truncate_tool_output() {
        let compressor = ContextCompressor::new().with_config(CompressionConfig {
            max_tool_output_length: 10,
            ..Default::default()
        });
        let msgs = vec![make_entry("tool", "a]".repeat(20).as_str(), true, false)];
        let result = compressor.truncate_tool_output(msgs);
        assert!(result[0].content.contains("truncated"));
    }

    #[test]
    fn test_sliding_window() {
        let compressor = ContextCompressor::new().with_config(CompressionConfig {
            max_messages: 3,
            ..Default::default()
        });
        let msgs: Vec<MessageEntry> = (0..10)
            .map(|i| make_entry("user", &format!("msg-{}", i), false, false))
            .collect();
        let result = compressor.sliding_window(msgs);
        assert_eq!(result.len(), 3);
    }

    #[test]
    fn test_sliding_window_preserves_important() {
        let compressor = ContextCompressor::new().with_config(CompressionConfig {
            max_messages: 3,
            ..Default::default()
        });
        let mut msgs: Vec<MessageEntry> = (0..10)
            .map(|i| make_entry("user", &format!("msg-{}", i), false, false))
            .collect();
        msgs[0].is_important = true;
        let result = compressor.sliding_window(msgs);
        assert_eq!(result.len(), 4); // 1 important + 3 recent
    }

    #[test]
    fn test_budget_usage() {
        let compressor = ContextCompressor::new();
        let msgs = vec![make_entry("user", "hello world", false, false)];
        let usage = compressor.get_budget_usage(&msgs);
        assert!(usage.total_tokens > 0);
        assert!(!usage.needs_compression);
    }
}
