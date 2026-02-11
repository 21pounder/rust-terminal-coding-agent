//! Dynamic status line component
//!
//! This module provides the dynamic status line component that shows
//! agent execution status, progress, and token usage.

use crate::interactive::animation::{apply_easing, UiAnimationConfig};
use crate::interactive::message_handler::AppMessage;
use iocraft::prelude::*;
use tokio::sync::broadcast;

#[derive(Clone, Props)]
pub struct DynamicStatusLineProps {
    pub context: StatusLineContext,
}

impl Default for DynamicStatusLineProps {
    fn default() -> Self {
        Self {
            context: StatusLineContext {
                ui_sender: tokio::sync::broadcast::channel(1).0,
                ui_anim: UiAnimationConfig::default(),
            },
        }
    }
}

/// Context for the status line component
#[derive(Debug, Clone)]
pub struct StatusLineContext {
    pub ui_sender: broadcast::Sender<AppMessage>,
    pub ui_anim: UiAnimationConfig,
}

/// Dynamic Status Line Component (Isolated to prevent parent re-rendering)
#[component]
pub fn DynamicStatusLine(
    mut hooks: Hooks,
    props: &DynamicStatusLineProps,
) -> impl Into<AnyElement<'static>> {
    // Local state
    let is_processing = hooks.use_state(|| false);
    let operation = hooks.use_state(String::new);
    let start_time = hooks.use_state(std::time::Instant::now);
    let current_tokens = hooks.use_state(|| 0u32);
    let target_tokens = hooks.use_state(|| 0u32);
    let token_animation_start = hooks.use_state(std::time::Instant::now);
    let completed_at = hooks.use_state(|| None::<std::time::Instant>);

    // Get animation config from props
    let context = &props.context;
    let ui_duration_ms = context.ui_anim.duration_ms;
    let token_animation_duration =
        hooks.use_state(|| std::time::Duration::from_millis(ui_duration_ms));

    // Subscribe to UI events (clone only the sender to avoid non-Send context capture)
    let ui_sender = context.ui_sender.clone();
    let mut is_processing_clone = is_processing;
    let mut operation_clone = operation;
    let mut start_time_clone = start_time;
    let mut current_tokens_clone = current_tokens;
    let mut target_tokens_clone = target_tokens;
    let mut token_animation_start_clone = token_animation_start;
    let mut completed_at_clone = completed_at;
    hooks.use_future(async move {
        let mut rx = ui_sender.subscribe();
        loop {
            match rx.recv().await {
                Ok(event) => match event {
                    AppMessage::AgentTaskStarted { operation } => {
                        // Only reset timer and tokens when a new task actually starts.
                        // Subsequent status updates during the same task should not reset elapsed time or tokens.
                        let already_processing = *is_processing_clone.read();
                        is_processing_clone.set(true);
                        operation_clone.set(operation);
                        completed_at_clone.set(None);
                        if !already_processing {
                            start_time_clone.set(std::time::Instant::now());
                            current_tokens_clone.set(0);
                            target_tokens_clone.set(0);
                        }
                    }
                    AppMessage::AgentExecutionCompleted => {
                        is_processing_clone.set(false);
                        completed_at_clone.set(Some(std::time::Instant::now()));
                    }
                    AppMessage::AgentExecutionInterrupted { .. } => {
                        is_processing_clone.set(false);
                        completed_at_clone.set(Some(std::time::Instant::now()));
                    }
                    AppMessage::TokenUpdate { tokens } => {
                        let current = *current_tokens_clone.read();
                        if current == 0 && tokens > 0 {
                            current_tokens_clone.set(tokens);
                        }
                        target_tokens_clone.set(tokens);
                        token_animation_start_clone.set(std::time::Instant::now());
                    }
                    AppMessage::SystemMessage(_)
                    | AppMessage::UserMessage(_)
                    | AppMessage::InteractiveUpdate(_) => {
                        // Ignored for status line
                    }
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    continue;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    break;
                }
            }
        }
    });

    // Timer for elapsed and spinner
    let timer_tick = hooks.use_state(|| 0u64);
    let mut timer_tick_clone = timer_tick;
    hooks.use_future(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            timer_tick_clone.set(timer_tick_clone.get() + 1);
        }
    });

    // Token animation loop using configured frame interval and easing
    let mut current_tokens_anim = current_tokens;
    let token_animation_start_anim = token_animation_start;
    let token_animation_duration_anim = token_animation_duration;
    let target_tokens_anim = target_tokens;
    let anim_cfg = context.ui_anim.clone();
    hooks.use_future(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(anim_cfg.frame_interval_ms)).await;
            let current = *current_tokens_anim.read();
            let target = *target_tokens_anim.read();
            if current < target {
                let elapsed = token_animation_start_anim.read().elapsed();
                let duration = *token_animation_duration_anim.read();
                if elapsed < duration {
                    let progress = elapsed.as_secs_f64() / duration.as_secs_f64();
                    let eased_progress = apply_easing(anim_cfg.easing, progress);
                    let new_tokens = ((target as f64) * eased_progress) as u32;
                    let calculated = new_tokens.min(target);
                    if calculated != current && calculated > current {
                        current_tokens_anim.set(calculated);
                    }
                } else if current != target {
                    current_tokens_anim.set(target);
                }
            }
        }
    });

    let show_completion_grace = completed_at
        .read()
        .map(|t| t.elapsed() < std::time::Duration::from_secs(1))
        .unwrap_or(false);

    if (!*is_processing.read() && !show_completion_grace) || operation.read().is_empty() {
        return element! { View {} };
    }

    let elapsed = start_time.read().elapsed().as_secs();
    let spinner_chars = ["🌑", "🌒", "🌓", "🌔", "🌕", "🌖", "🌗", "🌘"];
    let spinner_index = (elapsed % 8) as usize;
    let spinner = if *is_processing.read() {
        spinner_chars[spinner_index]
    } else {
        "✓"
    };
    let shown_tokens = (*current_tokens.read()).max(*target_tokens.read());
    let status_text = format!(
        "{} {}… ({}s · ↑ {} tokens · esc to interrupt)",
        spinner,
        &*operation.read(),
        elapsed,
        shown_tokens,
    );

    element! {
        View(padding_left: 1, padding_right: 1, margin_bottom: 1) {
            Text(content: status_text, color: Color::Yellow, weight: Weight::Bold)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_status_line_props_default() {
        let props = DynamicStatusLineProps::default();
        // Just ensure it compiles and creates successfully
        let _ = props;
    }
}
