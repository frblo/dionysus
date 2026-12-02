use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::{collections::HashMap, sync::Arc};

use chrono::Duration;
use tokio::sync::broadcast;
use tokio::sync::{RwLock, mpsc, watch};
use tracing::Instrument;
use uuid::Uuid;
use yrs::sync::Awareness;
use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, ReadTxn, Subscription, Text, Transact, WriteTxn};
use yrs_axum::{AwarenessRef, broadcast::BroadcastGroup};

use crate::rooms::error::Error;
use crate::rooms::routes::RoomDelta;
use crate::rooms::storage::{self, LoadUpdatesOptions, LogSeq, RoomInfo, Storage};

/// Name of the Yjs text root used by the editor.
const DOC_TEXT_NAME: &str = "codemirror";

pub struct LiveRoom {
    pub bcast: Arc<BroadcastGroup>,
    pub awareness: AwarenessRef,
    _sub: Subscription,
    conn_count: AtomicUsize,
    enqueued: Arc<AtomicU64>,
    persisted: watch::Receiver<u64>,
}

impl LiveRoom {
    fn inc(&self) {
        self.conn_count.fetch_add(1, Ordering::Relaxed);
    }

    fn dec(&self) -> usize {
        self.conn_count.fetch_sub(1, Ordering::Relaxed) - 1
    }

    /// Waits until the persist task has caught up processing everything
    /// enqueued as of this call.
    async fn wait_for_drain(&self) {
        let target = self.enqueued.load(Ordering::Relaxed);
        let mut persisted = self.persisted.clone();
        while *persisted.borrow() < target {
            if persisted.changed().await.is_err() {
                // Persist task ended, which means there is nothing more
                // to wait for.
                break;
            }
        }
    }
}

#[derive(Clone)]
pub struct RoomManager {
    storage: Arc<dyn Storage>,
    live: Arc<RwLock<HashMap<Uuid, Arc<LiveRoom>>>>,
    bcast_capacity: usize,
    snapshot_every_n_updates: u64,
    pub gallery_tx: broadcast::Sender<RoomDelta>,
}

impl RoomManager {
    pub fn new(
        storage: Arc<dyn Storage>,
        bcast_capacity: usize,
        snapshot_every_n_updates: u64,
    ) -> Self {
        let (tx, _) = broadcast::channel::<RoomDelta>(32);
        Self {
            storage,
            live: Arc::new(RwLock::new(HashMap::new())),
            bcast_capacity,
            snapshot_every_n_updates,
            gallery_tx: tx,
        }
    }

    /// Aquire the [`LiveRoom`] for the `room_id` or attempt to cretate it
    /// if it doesn't already exist.
    #[tracing::instrument(skip_all, fields(room_id = %room_id))]
    pub async fn connect(&self, room_id: Uuid) -> Result<Arc<LiveRoom>, Error> {
        // Check if it exists live
        let r = if let Some(r) = self.get_live(room_id).await {
            r
        } else {
            // Attempt to create group
            self.create_room_live(room_id).await?
        };

        r.inc();
        Ok(r)
    }

    /// Release one connection. If it's the last we evict the room from memory
    #[tracing::instrument(skip_all, fields(room_id = %room_id))]
    pub async fn disconnect(&self, room_id: Uuid) {
        let Some(room) = self.live.read().await.get(&room_id).cloned() else {
            return;
        };

        if room.dec() == 0 {
            room.wait_for_drain().await;

            let mut guard = self.live.write().await;

            // Re-check so no one else has changed it (e.g. a reconnect
            // during the drain wait above, or another eviction).
            if let Some(current) = guard.get(&room_id)
                && Arc::ptr_eq(current, &room)
                && current.conn_count.load(Ordering::Relaxed) == 0
            {
                tracing::info!("evicting room from memory (no active connections)");
                guard.remove(&room_id);
            }
        }
    }

    /// Create a new room in the storage so a [`LiveRoom`] can be created later.
    pub async fn create_room(&self, room_name: &str) -> Result<RoomInfo, Error> {
        Ok(self
            .storage
            .create_room(
                room_name,
                storage::CreateRoomOptions {
                    ..Default::default()
                },
            )
            .await?)
    }

    pub async fn delete_room(&self, room_id: Uuid) -> Result<(), Error> {
        self.storage.delete_room(room_id).await?;
        Ok(())
    }

    pub async fn rename_room(&self, room_id: Uuid, new_name: &str) -> Result<RoomInfo, Error> {
        self.storage.rename_room(room_id, new_name).await
    }

    /// Lists all rooms with metadata.
    pub async fn list_rooms(&self) -> Result<Vec<storage::RoomInfo>, Error> {
        self.storage.list_rooms().await
    }

    /// Gets room info
    pub async fn room_info(&self, room_id: Uuid) -> Result<Option<storage::RoomInfo>, Error> {
        self.wait_for_persisted_updates(room_id).await;
        self.storage.get_room_info(room_id).await
    }

    /// Gets room updates
    pub async fn list_updates(
        &self,
        room_id: Uuid,
        interval: Duration,
    ) -> Result<Vec<storage::UpdateInfo>, Error> {
        self.wait_for_persisted_updates(room_id).await;
        self.storage.list_grouped_updates(room_id, interval).await
    }

    /// Gets the [`LiveRoom`] for the room if it exists in memory
    async fn get_live(&self, room_id: Uuid) -> Option<Arc<LiveRoom>> {
        self.live.read().await.get(&room_id).cloned()
    }

    /// Waits until every update applied to the live document has also been
    /// written to storage.
    ///
    /// Reads that are served from storage must wait first, otherwise they can
    /// miss edits that are still sitting in the asynchronous persistence
    /// queue. When the room is not live its queue was already drained before
    /// eviction, so there is nothing to wait for.
    async fn wait_for_persisted_updates(&self, room_id: Uuid) {
        if let Some(room) = self.get_live(room_id).await {
            room.wait_for_drain().await;
        }
    }

    /// Creates a [`LiveRoom`] for the room, if it already exists return the existing
    /// [`LiveRoom`]
    #[tracing::instrument(skip_all, fields(room_id = %room_id))]
    async fn create_room_live(&self, room_id: Uuid) -> Result<Arc<LiveRoom>, Error> {
        let mut guard = self.live.write().await;
        if let Some(r) = guard.get(&room_id).cloned() {
            return Ok(r);
        }

        let (awareness, sub, enqueued, persisted) =
            self.make_awareness_and_persitence(room_id).await?;
        let bcast = Arc::new(BroadcastGroup::new(awareness.clone(), self.bcast_capacity).await);

        let room = Arc::new(LiveRoom {
            bcast,
            awareness,
            // Needs to be stored. Unsubsribes when dropped.
            _sub: sub,
            conn_count: AtomicUsize::new(0),
            enqueued,
            persisted,
        });

        guard.insert(room_id, room.clone());
        Ok(room)
    }

    async fn make_awareness_and_persitence(
        &self,
        room_id: Uuid,
    ) -> Result<
        (
            AwarenessRef,
            Subscription,
            Arc<AtomicU64>,
            watch::Receiver<u64>,
        ),
        Error,
    > {
        let doc = self.load_doc(room_id).await?;

        let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let storage = self.storage.clone();

        // A separate document that only observes updates once they have been
        // appended to the log. The live document may already contain later
        // updates that are still queued, so it must not be used for snapshots.
        let doc_for_snapshots = fork_doc(&doc)?;
        let snapshot_every = self.snapshot_every_n_updates;

        let (persisted_tx, persisted_rx) = watch::channel(0u64);

        // The persistence task outlives the `create_room_live` span that spawns
        // it, so give it its own root span rather than letting it inherit.
        let persist_span = tracing::info_span!("room_persistence_task", room_id = %room_id);

        tokio::spawn(
            async move {
                let mut since_snapshot = 0;
                let mut last_seq;
                let mut processed: u64 = 0;

                while let Some(update_bytes) = rx.recv().await {
                    match storage.append_update(room_id, &update_bytes).await {
                        Ok(seq) => {
                            last_seq = seq;
                            since_snapshot += 1;

                            // Bring the snapshot document up to this seq. Only
                            // do this after the update was persisted, so the
                            // snapshot always matches the log exactly.
                            let snapshot_doc_updated = match yrs::Update::decode_v1(&update_bytes)
                            {
                                Ok(update) => {
                                    doc_for_snapshots.transact_mut().apply_update(update);
                                    true
                                }
                                Err(e) => {
                                    tracing::error!(
                                        error = %e,
                                        "failed to decode persisted update for snapshot document"
                                    );
                                    false
                                }
                            };

                            if snapshot_doc_updated && since_snapshot >= snapshot_every {
                                // Encode full doc state as an update (v1) and store snapshot.
                                let bytes = doc_for_snapshots
                                    .transact()
                                    .encode_state_as_update_v1(&yrs::StateVector::default());

                                let snap = storage::Snapshot {
                                    covered_through: last_seq,
                                    bytes,
                                };

                                // Attempt to store snapshot. On error just log and continue.
                                match storage.store_snapshot(room_id, snap).await {
                                    Ok(()) => {
                                        since_snapshot = 0;
                                        tracing::debug!(
                                            covered_through = last_seq,
                                            "snapshot stored"
                                        );
                                    }
                                    Err(e) => {
                                        tracing::warn!(
                                            error = %e,
                                            "failed to store snapshot, will retry on next threshold"
                                        );
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            // Attempt to store change. On error just log and continue in-memory doc.
                            tracing::error!(
                                error = %e,
                                "failed to persist update to storage; in-memory doc continues but change may be lost on restart"
                            );
                        }
                    }

                    // Mark as processed even on error: the error is already logged above and
                    // there's no retry, so this is what "drained" means for a room eviction wait.
                    processed += 1;
                    let _ = persisted_tx.send(processed);
                }
            }
            .instrument(persist_span),
        );

        let enqueued = Arc::new(AtomicU64::new(0));
        let enqueued_for_sub = enqueued.clone();
        let room_id_for_sub = room_id.to_string();
        let sub = doc
            .observe_update_v1(move |_txn, e| match tx.send(e.update.clone()) {
                Ok(()) => {
                    enqueued_for_sub.fetch_add(1, Ordering::Relaxed);
                }
                Err(e) => {
                    tracing::error!(
                        room_id = %room_id_for_sub,
                        error = %e,
                        "persist task is gone, update dropped"
                    );
                }
            })
            .expect("Subscription function should work.");

        Ok((
            Arc::new(RwLock::new(Awareness::new(doc))),
            sub,
            enqueued,
            persisted_rx,
        ))
    }

    async fn load_doc(&self, room_id: Uuid) -> Result<Doc, Error> {
        let doc = Doc::new();
        let snap = self.storage.load_snapshot_best(room_id, None).await?;

        let start_from = if let Some(s) = snap {
            // Apply snapshot
            let mut txn = doc.transact_mut();
            let update = yrs::Update::decode_v1(&s.bytes)?;
            txn.apply_update(update);

            s.covered_through + 1
        } else {
            1
        };

        let updates = self
            .storage
            .load_updates(
                room_id,
                LoadUpdatesOptions {
                    from: Some(start_from),
                    ..Default::default()
                },
            )
            .await?;

        {
            let mut txn = doc.transact_mut();
            for u in updates {
                let update = yrs::Update::decode_v1(&u.bytes)?;
                txn.apply_update(update);
            }
        }

        Ok(doc)
    }

    pub async fn load_doc_at(&self, room_id: Uuid, covered_through: LogSeq) -> Result<Doc, Error> {
        self.wait_for_persisted_updates(room_id).await;

        let Some(info) = self.storage.get_room_info(room_id).await? else {
            return Err(Error::NotFound);
        };
        if covered_through > info.last_seq {
            return Err(Error::InvalidArgument(format!(
                "covered_through {covered_through} is beyond latest update {}",
                info.last_seq
            )));
        }

        let doc = Doc::new();
        let snap = self
            .storage
            .load_snapshot_best(room_id, Some(covered_through))
            .await?;

        let start_from = if let Some(s) = snap {
            // Apply snapshot
            let mut txn = doc.transact_mut();
            let update = yrs::Update::decode_v1(&s.bytes)?;
            txn.apply_update(update);

            s.covered_through + 1
        } else {
            1
        };

        let updates = self
            .storage
            .load_updates(
                room_id,
                LoadUpdatesOptions {
                    from: Some(start_from),
                    to: Some(covered_through),
                },
            )
            .await?;

        {
            let mut txn = doc.transact_mut();
            for u in updates {
                let update = yrs::Update::decode_v1(&u.bytes)?;
                txn.apply_update(update);
            }
        }

        Ok(doc)
    }

    pub async fn load_doc_text_at(
        &self,
        room_id: Uuid,
        covered_through: LogSeq,
    ) -> Result<String, Error> {
        let doc = self.load_doc_at(room_id, covered_through).await?;
        Ok(doc_text(&doc))
    }

    /// Replaces the live document content with the text of the version at
    /// `covered_through`, without restoring the update log.
    #[tracing::instrument(skip_all, fields(room_id = %room_id, covered_through))]
    pub async fn restore_version(
        &self,
        room_id: Uuid,
        covered_through: LogSeq,
    ) -> Result<(), Error> {
        let content = self.load_doc_text_at(room_id, covered_through).await?;
        let room = self.connect(room_id).await?;

        let result = async {
            {
                let awareness = room.awareness.write().await;
                let mut txn = awareness.doc().transact_mut();
                let text = txn.get_or_insert_text(DOC_TEXT_NAME);
                let len = text.len(&txn);
                if len > 0 {
                    text.remove_range(&mut txn, 0, len);
                }
                text.insert(&mut txn, 0, &content);
            }

            // Make sure the restore update has been appended before reporting success.
            room.wait_for_drain().await;
            Ok(())
        }
        .await;

        self.disconnect(room_id).await;
        result
    }
}

/// Creates an independent copy of `doc`'s current state.
fn fork_doc(doc: &Doc) -> Result<Doc, Error> {
    let fork = Doc::new();
    let state = doc
        .transact()
        .encode_state_as_update_v1(&yrs::StateVector::default());
    let update = yrs::Update::decode_v1(&state)?;
    fork.transact_mut().apply_update(update);
    Ok(fork)
}

fn doc_text(doc: &Doc) -> String {
    let txn = doc.transact();
    txn.get_text(DOC_TEXT_NAME)
        .map(|text| text.get_string(&txn))
        .unwrap_or_default()
}
