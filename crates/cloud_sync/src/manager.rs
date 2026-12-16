use crate::crdt::{CrdtItem, CrdtResolver, VectorClock};
use crate::crypto_wal::EncryptedWalStore;
use crate::entities::SyncEntity;
use crate::offline_queue::{OfflineSyncQueue, SyncOperation};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedSyncState {
    local_vector_clock: VectorClock,
    local_items: HashMap<String, CrdtItem<SyncEntity>>,
    offline_queue: OfflineSyncQueue,
}

fn current_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Cloud Sync Manager coordinating AES-256-GCM encryption, CRDT conflict resolution, and Offline Mode.
pub struct CloudSyncManager {
    device_id: String,
    local_vector_clock: VectorClock,
    local_items: HashMap<String, CrdtItem<SyncEntity>>,
    offline_queue: OfflineSyncQueue,
    wal_store: Option<EncryptedWalStore>,
}

impl CloudSyncManager {
    pub fn new(device_id: impl Into<String>) -> Self {
        Self {
            device_id: device_id.into(),
            local_vector_clock: VectorClock::new(),
            local_items: HashMap::new(),
            offline_queue: OfflineSyncQueue::new(),
            wal_store: None,
        }
    }

    /// Creates a WAL-backed `CloudSyncManager`, loading any previously persisted encrypted state from `wal_path`.
    pub fn with_encrypted_wal(
        device_id: impl Into<String>,
        wal_path: PathBuf,
        key: [u8; 32],
    ) -> anyhow::Result<Self> {
        let store = EncryptedWalStore::new(wal_path, key);
        let persisted: Option<PersistedSyncState> = store.load_snapshot()?;
        let (local_vector_clock, local_items, offline_queue) = match persisted {
            Some(state) => (
                state.local_vector_clock,
                state.local_items,
                state.offline_queue,
            ),
            None => (VectorClock::new(), HashMap::new(), OfflineSyncQueue::new()),
        };

        Ok(Self {
            device_id: device_id.into(),
            local_vector_clock,
            local_items,
            offline_queue,
            wal_store: Some(store),
        })
    }

    fn persist_wal_if_configured(&self) {
        if let Some(store) = &self.wal_store {
            let state = PersistedSyncState {
                local_vector_clock: self.local_vector_clock.clone(),
                local_items: self.local_items.clone(),
                offline_queue: self.offline_queue.clone(),
            };
            if let Err(err) = store.save_snapshot(&state) {
                warn!("Failed to persist encrypted cloud sync WAL: {:?}", err);
            }
        }
    }

    /// Upserts a local entity, handling offline queuing or CRDT resolution.
    pub fn sync_entity(&mut self, entity_id: impl Into<String>, entity: SyncEntity) {
        let id = entity_id.into();
        self.local_vector_clock.increment(&self.device_id);

        let item = CrdtItem {
            item_id: id.clone(),
            payload: entity.clone(),
            vector_clock: self.local_vector_clock.clone(),
            timestamp_ms: current_unix_ms(),
        };

        if !self.offline_queue.is_online() {
            info!("Offline Mode active. Queuing sync operation for entity '{}'", id);
            self.offline_queue.enqueue(SyncOperation::Upsert {
                entity_id: id.clone(),
                entity,
            });
        } else {
            // Apply CRDT conflict resolution
            if let Some(existing) = self.local_items.get(&id) {
                let resolved = CrdtResolver::resolve(existing.clone(), item);
                self.local_items.insert(id, resolved);
            } else {
                self.local_items.insert(id, item);
            }
        }

        self.persist_wal_if_configured();
    }

    pub fn sync_widget_position(&mut self, widget_id: &str, x: i32, y: i32) {
        let layout = SyncEntity::Layout(crate::entities::LayoutEntity {
            layout_id: widget_id.to_string(),
            display_id: "PRIMARY".into(),
            bounds_x: x as f32,
            bounds_y: y as f32,
            width: 340.0,
            height: 250.0,
        });
        self.sync_entity(widget_id, layout);
    }

    pub fn set_online_status(&mut self, online: bool) {
        self.offline_queue.set_online_status(online);
        if online && self.offline_queue.pending_count() > 0 {
            let pending_ops = self.offline_queue.flush();
            for op in pending_ops {
                if let SyncOperation::Upsert { entity_id, entity } = op {
                    self.local_vector_clock.increment(&self.device_id);
                    let item = CrdtItem {
                        item_id: entity_id.clone(),
                        payload: entity,
                        vector_clock: self.local_vector_clock.clone(),
                        timestamp_ms: current_unix_ms(),
                    };
                    self.local_items.insert(entity_id, item);
                }
            }
            info!("Flushed pending offline operations and synced with cloud.");
        }
        self.persist_wal_if_configured();
    }

    pub fn get_entity(&self, entity_id: &str) -> Option<&SyncEntity> {
        self.local_items.get(entity_id).map(|item| &item.payload)
    }

    pub fn is_online(&self) -> bool {
        self.offline_queue.is_online()
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::LayoutEntity;

    #[test]
    fn test_cloud_sync_manager_workflow() {
        let mut manager = CloudSyncManager::new("workstation_main");

        let layout = SyncEntity::Layout(LayoutEntity {
            layout_id: "layout_4k_desktop".into(),
            display_id: "DISPLAY_1".into(),
            bounds_x: 0.0,
            bounds_y: 0.0,
            width: 3840.0,
            height: 2160.0,
        });

        manager.sync_entity("layout_4k_desktop", layout.clone());
        assert_eq!(manager.get_entity("layout_4k_desktop"), Some(&layout));

        // Test Offline transition
        manager.set_online_status(false);
        assert!(!manager.is_online());

        let layout_off = SyncEntity::Layout(LayoutEntity {
            layout_id: "layout_offline".into(),
            display_id: "DISPLAY_2".into(),
            bounds_x: 100.0,
            bounds_y: 100.0,
            width: 1920.0,
            height: 1080.0,
        });
        manager.sync_entity("layout_offline", layout_off);

        manager.set_online_status(true);
        assert!(manager.is_online());
    }

    #[test]
    fn test_aes256_gcm_roundtrip_and_tamper_rejection() {
        use crate::crypto_wal::Aes256GcmCipher;

        let key = [0x42u8; 32];
        let plaintext = b"Aether desktop confidential sync payload v1";
        let encrypted = Aes256GcmCipher::encrypt(&key, plaintext)
            .expect("CNG AES-256-GCM encryption must succeed on Windows");

        assert!(encrypted.len() > plaintext.len() + 28 - 1);
        let decrypted = Aes256GcmCipher::decrypt(&key, &encrypted)
            .expect("CNG AES-256-GCM decryption must succeed");
        assert_eq!(decrypted, plaintext);

        // Tamper with ciphertext byte -> GMAC auth tag verification must fail
        let mut tampered = encrypted.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        assert!(
            Aes256GcmCipher::decrypt(&key, &tampered).is_err(),
            "Tampered AES-GCM ciphertext must fail authentication"
        );
    }

    #[test]
    fn test_cloud_sync_encrypted_wal_persists_across_restarts() {
        let wal_path = std::env::temp_dir().join("aether_cloud_sync_wal_test.bin");
        let _ = std::fs::remove_file(&wal_path);
        let key = [0x7Au8; 32];

        {
            let mut mgr =
                CloudSyncManager::with_encrypted_wal("device_1", wal_path.clone(), key).unwrap();
            mgr.sync_entity(
                "layout_primary",
                SyncEntity::Layout(LayoutEntity {
                    layout_id: "layout_primary".into(),
                    display_id: "DISPLAY_1".into(),
                    bounds_x: 150.0,
                    bounds_y: 250.0,
                    width: 400.0,
                    height: 300.0,
                }),
            );
            assert!(wal_path.exists());
        }

        // Reopen from encrypted WAL on disk
        let mgr2 = CloudSyncManager::with_encrypted_wal("device_1", wal_path.clone(), key).unwrap();
        let loaded = mgr2
            .get_entity("layout_primary")
            .expect("Persisted layout entity must reload from encrypted WAL");
        match loaded {
            SyncEntity::Layout(l) => {
                assert_eq!(l.bounds_x, 150.0);
                assert_eq!(l.bounds_y, 250.0);
            }
            _ => panic!("Expected Layout entity"),
        }

        let _ = std::fs::remove_file(&wal_path);
    }
}
