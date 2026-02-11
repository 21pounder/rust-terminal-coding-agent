//! SharedContext for cross-agent state sharing

use crate::agents::types::{SharedContextEntry, SubagentType};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};

/// Notification when the shared context changes
#[derive(Debug, Clone)]
pub struct ContextChange {
    pub key: String,
    pub agent: SubagentType,
    pub version: u64,
}

/// Thread-safe shared context store for cross-agent state
pub struct SharedContext {
    store: Arc<RwLock<HashMap<String, SharedContextEntry>>>,
    version: AtomicU64,
    change_tx: broadcast::Sender<ContextChange>,
}

impl SharedContext {
    pub fn new() -> Self {
        let (change_tx, _) = broadcast::channel(64);
        Self {
            store: Arc::new(RwLock::new(HashMap::new())),
            version: AtomicU64::new(0),
            change_tx,
        }
    }

    /// Set a value in the shared context
    pub async fn set(&self, key: String, value: serde_json::Value, set_by: SubagentType) {
        let ver = self.version.fetch_add(1, Ordering::SeqCst) + 1;
        let entry = SharedContextEntry {
            key: key.clone(),
            value,
            set_by,
            timestamp: chrono::Utc::now(),
            version: ver,
        };
        self.store.write().await.insert(key.clone(), entry);
        let _ = self.change_tx.send(ContextChange {
            key,
            agent: set_by,
            version: ver,
        });
    }

    /// Get a value from the shared context
    pub async fn get(&self, key: &str) -> Option<serde_json::Value> {
        self.store.read().await.get(key).map(|e| e.value.clone())
    }

    /// Get the full entry for a key
    pub async fn get_entry(&self, key: &str) -> Option<SharedContextEntry> {
        self.store.read().await.get(key).cloned()
    }

    /// Check if a key exists
    pub async fn has(&self, key: &str) -> bool {
        self.store.read().await.contains_key(key)
    }

    /// Delete a key
    pub async fn delete(&self, key: &str) -> bool {
        self.store.write().await.remove(key).is_some()
    }

    /// Get all keys
    pub async fn keys(&self) -> Vec<String> {
        self.store.read().await.keys().cloned().collect()
    }

    /// Get a snapshot of all entries
    pub async fn get_snapshot(&self) -> HashMap<String, SharedContextEntry> {
        self.store.read().await.clone()
    }

    /// Subscribe to context changes
    pub fn subscribe(&self) -> broadcast::Receiver<ContextChange> {
        self.change_tx.subscribe()
    }

    /// Get all entries set by a specific agent
    pub async fn get_by_agent(&self, agent: SubagentType) -> Vec<SharedContextEntry> {
        self.store
            .read()
            .await
            .values()
            .filter(|e| e.set_by == agent)
            .cloned()
            .collect()
    }

    /// Batch update multiple keys
    pub async fn batch_update(
        &self,
        updates: Vec<(String, serde_json::Value)>,
        set_by: SubagentType,
    ) {
        let mut store = self.store.write().await;
        for (key, value) in updates {
            let ver = self.version.fetch_add(1, Ordering::SeqCst) + 1;
            let entry = SharedContextEntry {
                key: key.clone(),
                value,
                set_by,
                timestamp: chrono::Utc::now(),
                version: ver,
            };
            store.insert(key.clone(), entry);
            let _ = self.change_tx.send(ContextChange {
                key,
                agent: set_by,
                version: ver,
            });
        }
    }

    /// Get the number of entries
    pub async fn size(&self) -> usize {
        self.store.read().await.len()
    }

    /// Clear all entries
    pub async fn clear(&self) {
        self.store.write().await.clear();
    }
}

impl Default for SharedContext {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_set_and_get() {
        let ctx = SharedContext::new();
        ctx.set(
            "file_list".to_string(),
            serde_json::json!(["main.rs", "lib.rs"]),
            SubagentType::Reader,
        )
        .await;

        let val = ctx.get("file_list").await.unwrap();
        assert_eq!(val, serde_json::json!(["main.rs", "lib.rs"]));
    }

    #[tokio::test]
    async fn test_has_and_delete() {
        let ctx = SharedContext::new();
        ctx.set("k".to_string(), serde_json::json!(1), SubagentType::Coder)
            .await;
        assert!(ctx.has("k").await);
        assert!(ctx.delete("k").await);
        assert!(!ctx.has("k").await);
    }

    #[tokio::test]
    async fn test_get_by_agent() {
        let ctx = SharedContext::new();
        ctx.set("a".to_string(), serde_json::json!(1), SubagentType::Reader)
            .await;
        ctx.set("b".to_string(), serde_json::json!(2), SubagentType::Coder)
            .await;
        ctx.set("c".to_string(), serde_json::json!(3), SubagentType::Reader)
            .await;

        let reader_entries = ctx.get_by_agent(SubagentType::Reader).await;
        assert_eq!(reader_entries.len(), 2);
    }

    #[tokio::test]
    async fn test_batch_update() {
        let ctx = SharedContext::new();
        ctx.batch_update(
            vec![
                ("x".to_string(), serde_json::json!("a")),
                ("y".to_string(), serde_json::json!("b")),
            ],
            SubagentType::Reviewer,
        )
        .await;
        assert_eq!(ctx.size().await, 2);
    }

    #[tokio::test]
    async fn test_version_increments() {
        let ctx = SharedContext::new();
        ctx.set("k".to_string(), serde_json::json!(1), SubagentType::Coder)
            .await;
        let e1 = ctx.get_entry("k").await.unwrap();
        ctx.set("k".to_string(), serde_json::json!(2), SubagentType::Coder)
            .await;
        let e2 = ctx.get_entry("k").await.unwrap();
        assert!(e2.version > e1.version);
    }
}
