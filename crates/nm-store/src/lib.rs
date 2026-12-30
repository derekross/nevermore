//! Nevermore's local event store.
//!
//! One SQLCipher database file, encrypted with a 32-byte key that the caller
//! loads from the OS keyring. It implements rust-nostr's [`NostrDatabase`]
//! so the relay pool reads and writes the same store the UI queries.
//!
//! Semantics follow rust-nostr's reference backend (`nostr-memory`):
//! - replaceable (10000–19999, 0, 3) and addressable (30000–39999) events keep
//!   only the newest version (ties: lowest id wins, per NIP-01);
//! - NIP-09 deletions apply only to the deleting author's own events, and a
//!   deleted id or address is never stored again;
//! - expired events (NIP-40) and ephemeral events are not stored.

mod query;
mod schema;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use nostr::prelude::Coordinate;
use nostr::prelude::{Event, EventId, Filter, Kind, Timestamp};
use nostr_database::error::Error as DatabaseError;
use nostr_database::{DatabaseEventStatus, Features, NostrDatabase, RejectedReason, SaveEventStatus};
use std::future::Future;
use std::pin::Pin;

type BoxedFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
use rusqlite::{Connection, OptionalExtension, params};

pub use nostr_database;

/// Errors opening the store.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("the database key is wrong, or the file is not a Nevermore database")]
    WrongKeyOrCorrupt,
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// How many read connections a file-backed store keeps.
const READERS: usize = 4;
/// Most events saved in one transaction.
const BATCH: usize = 500;

type SaveReply = tokio::sync::oneshot::Sender<Result<SaveEventStatus, DatabaseError>>;

/// The encrypted event store. Cheap to clone.
///
/// One connection writes; a few others only read, so feeds, counts and
/// profiles never wait behind relays saving events (WAL lets readers see
/// every committed write). Events from relays are queued to a writer thread
/// that saves whatever has piled up in one transaction.
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
    readers: Arc<Vec<Mutex<Connection>>>,
    next_reader: Arc<AtomicUsize>,
    saves: mpsc::Sender<(Event, SaveReply)>,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Store")
    }
}

impl Store {
    /// Open (or create) the database at `path`, encrypted with `key`.
    pub fn open(path: &Path, key: &[u8; 32]) -> Result<Self, OpenError> {
        let conn = Connection::open(path)?;
        let mut store = Self::init(conn, key)?;
        let mut readers = Vec::with_capacity(READERS);
        for _ in 0..READERS {
            let c = Connection::open_with_flags(
                path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            unlock(&c, key)?;
            c.execute_batch("PRAGMA query_only = ON; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -24000;")?;
            readers.push(Mutex::new(c));
        }
        store.readers = Arc::new(readers);
        Ok(store)
    }

    /// An encrypted in-memory store, for tests.
    pub fn open_in_memory(key: &[u8; 32]) -> Result<Self, OpenError> {
        Self::init(Connection::open_in_memory()?, key)
    }

    fn init(conn: Connection, key: &[u8; 32]) -> Result<Self, OpenError> {
        unlock(&conn, key)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -64000;",
        )?;
        schema::migrate(&conn)?;
        let conn = Arc::new(Mutex::new(conn));
        let (saves, queue) = mpsc::channel::<(Event, SaveReply)>();
        let writer = conn.clone();
        std::thread::Builder::new()
            .name("nm-store-writer".into())
            .spawn(move || write_batches(&writer, &queue))
            .map_err(|_| OpenError::WrongKeyOrCorrupt)?;
        Ok(Self { conn, readers: Arc::new(Vec::new()), next_reader: Arc::new(AtomicUsize::new(0)), saves })
    }

    /// Run a read on a reader connection (the writer's, for in-memory stores).
    async fn reading<T, F>(&self, f: F) -> Result<T, DatabaseError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T, DatabaseError> + Send + 'static,
    {
        if self.readers.is_empty() {
            return self.blocking(move |c| f(c)).await;
        }
        let (readers, next) = (self.readers.clone(), self.next_reader.clone());
        tokio::task::spawn_blocking(move || {
            // An idle reader if there is one, else wait for the next in turn.
            let n = readers.len();
            let start = next.fetch_add(1, Ordering::Relaxed);
            for i in 0..n {
                if let Ok(guard) = readers[(start + i) % n].try_lock() {
                    return f(&guard);
                }
            }
            let guard = readers[start % n].lock().map_err(|_| DatabaseError::storage("store lock poisoned"))?;
            f(&guard)
        })
        .await
        .map_err(DatabaseError::storage)?
    }

    async fn blocking<T, F>(&self, f: F) -> Result<T, DatabaseError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, DatabaseError> + Send + 'static,
    {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = conn.lock().map_err(|_| DatabaseError::storage("store lock poisoned"))?;
            f(&mut guard)
        })
        .await
        .map_err(DatabaseError::storage)?
    }
}

/// One entry in the signature audit log.
/// A decrypted private message, as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct DmRow {
    pub wrap_id: [u8; 32],
    pub account: [u8; 32],
    /// Who's in it (sorted hex keys, yours left out; yours alone for notes to self).
    pub conversation: String,
    pub rumor_id: [u8; 32],
    pub sender: [u8; 32],
    pub kind: u16,
    pub created_at: u64,
    /// The rumor (unsigned event) as JSON.
    pub json: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DmConversation {
    pub conversation: String,
    pub last_json: String,
    pub last_at: u64,
    pub count: u32,
    /// How many of its messages you sent.
    pub sent_by_me: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditEntry {
    pub at: u64,
    pub account: [u8; 32],
    pub kind: u16,
    pub event_id: Option<[u8; 32]>,
    /// "signed", "declined", "failed", "cancelled".
    pub outcome: String,
    pub summary: String,
}

impl Store {
    /// Record a signature request and how it ended.
    pub async fn record_signature(&self, entry: AuditEntry) -> Result<(), DatabaseError> {
        self.blocking(move |c| {
            c.execute(
                "INSERT INTO audit_log (at, account, kind, event_id, outcome, summary) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    entry.at as i64,
                    entry.account.to_vec(),
                    entry.kind as i64,
                    entry.event_id.map(|i| i.to_vec()),
                    entry.outcome,
                    entry.summary
                ],
            )
            .map(|_| ())
            .map_err(storage)
        })
        .await
    }

    /// A private value (e.g. an account's decks), if set.
    pub async fn get_value(&self, scope: &str, key: &str) -> Result<Option<String>, DatabaseError> {
        let (scope, key) = (scope.to_string(), key.to_string());
        self.reading(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row("SELECT value FROM kv WHERE scope = ?1 AND key = ?2", params![scope, key], |r| r.get(0))
                .optional()
                .map_err(storage)
        })
        .await
    }

    /// Who published a deletion (NIP-09) naming this event, and whether it
    /// was verified: the event was here and that was its author. An
    /// unverified one is only a claim (anyone can name any id); it counts if
    /// the deleter turns out to be the event's author.
    pub async fn deleters(&self, id: &EventId) -> Result<Vec<(nostr::prelude::PublicKey, bool)>, DatabaseError> {
        let id = id.as_bytes().to_vec();
        let rows: Vec<(Vec<u8>, bool)> = self
            .reading(move |c| {
                let mut st = c.prepare("SELECT pubkey, verified FROM deleted_ids WHERE id = ?1").map_err(storage)?;
                st.query_map([&id], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)? != 0)))
                    .map_err(storage)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(storage)
            })
            .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(b, v)| nostr::prelude::PublicKey::from_slice(&b).ok().map(|pk| (pk, v)))
            .collect())
    }

    /// The verified deleter of this event (its author), if it was deleted
    /// while it was here.
    pub async fn verified_deleter(&self, id: &EventId) -> Option<nostr::prelude::PublicKey> {
        self.deleters(id).await.ok()?.into_iter().find(|(_, v)| *v).map(|(pk, _)| pk)
    }

    /// Which of these events their own authors deleted while they were
    /// here (one lookup for the lot).
    pub async fn verified_deleted(&self, ids: &[EventId]) -> std::collections::HashSet<EventId> {
        let ids: Vec<Vec<u8>> = ids.iter().map(|id| id.as_bytes().to_vec()).collect();
        let found: Vec<Vec<u8>> = self
            .reading(move |c| {
                let mut out = Vec::new();
                for chunk in ids.chunks(500) {
                    let marks = vec!["?"; chunk.len()].join(",");
                    let mut st = c
                        .prepare(&format!("SELECT DISTINCT id FROM deleted_ids WHERE verified = 1 AND id IN ({marks})"))
                        .map_err(storage)?;
                    let rows = st
                        .query_map(rusqlite::params_from_iter(chunk.iter()), |r| r.get::<_, Vec<u8>>(0))
                        .map_err(storage)?;
                    for r in rows {
                        out.push(r.map_err(storage)?);
                    }
                }
                Ok(out)
            })
            .await
            .unwrap_or_default();
        found.into_iter().filter_map(|b| EventId::from_slice(&b).ok()).collect()
    }

    /// Save a private value.
    pub async fn set_value(&self, scope: &str, key: &str, value: &str) -> Result<(), DatabaseError> {
        let (scope, key, value) = (scope.to_string(), key.to_string(), value.to_string());
        self.blocking(move |c| {
            c.execute(
                "INSERT INTO kv (scope, key, value) VALUES (?1, ?2, ?3)
                 ON CONFLICT (scope, key) DO UPDATE SET value = excluded.value",
                params![scope, key, value],
            )
            .map(|_| ())
            .map_err(storage)
        })
        .await
    }

    /// One private value.
    pub async fn value(&self, scope: &str, key: &str) -> Result<Option<String>, DatabaseError> {
        let (scope, key) = (scope.to_string(), key.to_string());
        self.reading(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row("SELECT value FROM kv WHERE scope = ?1 AND key = ?2", params![scope, key], |r| r.get(0))
                .optional()
                .map_err(storage)
        })
        .await
    }

    /// Every value in a scope, as (key, value), by key.
    pub async fn values(&self, scope: &str) -> Result<Vec<(String, String)>, DatabaseError> {
        let scope = scope.to_string();
        self.reading(move |c| {
            let mut st = c.prepare("SELECT key, value FROM kv WHERE scope = ?1 ORDER BY key").map_err(storage)?;
            let rows = st.query_map(params![scope], |r| Ok((r.get(0)?, r.get(1)?))).map_err(storage)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(storage)
        })
        .await
    }

    /// Forget a value.
    pub async fn delete_value(&self, scope: &str, key: &str) -> Result<(), DatabaseError> {
        let (scope, key) = (scope.to_string(), key.to_string());
        self.blocking(move |c| {
            c.execute("DELETE FROM kv WHERE scope = ?1 AND key = ?2", params![scope, key]).map(|_| ()).map_err(storage)
        })
        .await
    }

    /// Keep a decrypted private message. Returns false if it was already
    /// there (the same message can arrive in more than one wrap).
    pub async fn put_dm(&self, dm: DmRow) -> Result<bool, DatabaseError> {
        self.blocking(move |c| {
            c.execute(
                "INSERT OR IGNORE INTO dm_messages
                     (wrap_id, account, conversation, rumor_id, sender, kind, created_at, json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    dm.wrap_id.to_vec(),
                    dm.account.to_vec(),
                    dm.conversation,
                    dm.rumor_id.to_vec(),
                    dm.sender.to_vec(),
                    dm.kind as i64,
                    dm.created_at as i64,
                    dm.json
                ],
            )
            .map(|n| n > 0)
            .map_err(storage)
        })
        .await
    }

    /// Remember a wrap that couldn't be opened (not for us, broken, declined).
    pub async fn mark_dm_unreadable(
        &self,
        wrap_id: [u8; 32],
        account: [u8; 32],
        reason: &str,
    ) -> Result<(), DatabaseError> {
        let reason = reason.to_string();
        self.blocking(move |c| {
            c.execute(
                "INSERT OR IGNORE INTO dm_unreadable (wrap_id, account, reason) VALUES (?1, ?2, ?3)",
                params![wrap_id.to_vec(), account.to_vec(), reason],
            )
            .map(|_| ())
            .map_err(storage)
        })
        .await
    }

    /// Of these wraps, the ones not opened (or given up on) yet.
    /// How many of these wraps became messages for this account.
    pub async fn dm_opened_ok(&self, wrap_ids: Vec<[u8; 32]>, account: [u8; 32]) -> Result<usize, DatabaseError> {
        self.blocking(move |c| {
            let mut q =
                c.prepare_cached("SELECT 1 FROM dm_messages WHERE wrap_id = ?1 AND account = ?2").map_err(storage)?;
            let mut n = 0;
            for id in wrap_ids {
                if q.exists(params![id.to_vec(), account.to_vec()]).map_err(storage)? {
                    n += 1;
                }
            }
            Ok(n)
        })
        .await
    }

    pub async fn dm_unopened(&self, wrap_ids: Vec<[u8; 32]>) -> Result<Vec<[u8; 32]>, DatabaseError> {
        self.blocking(move |c| {
            let mut seen = c
                .prepare_cached(
                    "SELECT 1 FROM dm_messages WHERE wrap_id = ?1 UNION ALL SELECT 1 FROM dm_unreadable WHERE wrap_id = ?1",
                )
                .map_err(storage)?;
            let mut out = Vec::new();
            for id in wrap_ids {
                if !seen.exists(params![id.to_vec()]).map_err(storage)? {
                    out.push(id);
                }
            }
            Ok(out)
        })
        .await
    }

    /// An account's conversations, most recent first: (conversation, newest
    /// message json, its time, message count).
    pub async fn dm_conversations(&self, account: [u8; 32]) -> Result<Vec<DmConversation>, DatabaseError> {
        self.reading(move |c| {
            let mut q = c
                .prepare_cached(
                    "SELECT m.conversation, m.json, m.created_at, n.count, n.mine
                     FROM (SELECT conversation, max(created_at) AS at, count(*) AS count,
                                  sum(sender = ?1) AS mine
                           FROM dm_messages WHERE account = ?1 GROUP BY conversation) n
                     JOIN dm_messages m ON m.account = ?1 AND m.conversation = n.conversation AND m.created_at = n.at
                     GROUP BY m.conversation
                     ORDER BY n.at DESC",
                )
                .map_err(storage)?;
            let rows = q
                .query_map(params![account.to_vec()], |r| {
                    Ok(DmConversation {
                        conversation: r.get(0)?,
                        last_json: r.get(1)?,
                        last_at: r.get::<_, i64>(2)? as u64,
                        count: r.get::<_, i64>(3)? as u32,
                        sent_by_me: r.get::<_, i64>(4)? as u32,
                    })
                })
                .map_err(storage)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(storage)
        })
        .await
    }

    /// Messages in one conversation, oldest first (the newest `limit`).
    pub async fn dm_messages(
        &self,
        account: [u8; 32],
        conversation: &str,
        limit: usize,
    ) -> Result<Vec<String>, DatabaseError> {
        let conversation = conversation.to_string();
        self.reading(move |c| {
            let mut q = c
                .prepare_cached(
                    "SELECT json FROM dm_messages WHERE account = ?1 AND conversation = ?2
                     ORDER BY created_at DESC LIMIT ?3",
                )
                .map_err(storage)?;
            let mut rows: Vec<String> = q
                .query_map(params![account.to_vec(), conversation, limit as i64], |r| r.get(0))
                .map_err(storage)?
                .collect::<Result<_, _>>()
                .map_err(storage)?;
            rows.reverse();
            Ok(rows)
        })
        .await
    }

    /// Newest audit entries first.
    pub async fn audit_log(&self, limit: usize) -> Result<Vec<AuditEntry>, DatabaseError> {
        self.reading(move |c| {
            let mut stmt = c
                .prepare("SELECT at, account, kind, event_id, outcome, summary FROM audit_log ORDER BY at DESC, rowid DESC LIMIT ?1")
                .map_err(storage)?;
            let rows = stmt
                .query_map([limit as i64], |r| {
                    let account: Vec<u8> = r.get(1)?;
                    let id: Option<Vec<u8>> = r.get(3)?;
                    Ok(AuditEntry {
                        at: r.get::<_, i64>(0)? as u64,
                        account: account.try_into().unwrap_or([0; 32]),
                        kind: r.get::<_, i64>(2)? as u16,
                        event_id: id.and_then(|v| v.try_into().ok()),
                        outcome: r.get(4)?,
                        summary: r.get(5)?,
                    })
                })
                .map_err(storage)?;
            rows.collect::<Result<_, _>>().map_err(storage)
        })
        .await
    }
}

fn storage(e: rusqlite::Error) -> DatabaseError {
    DatabaseError::storage(e)
}

/// NIP-01: a stored version wins if it's newer, or equally new with a lower id.
fn stored_wins(stored_created: Timestamp, stored_id: &EventId, incoming: &Event) -> bool {
    match stored_created.cmp(&incoming.created_at) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Equal => stored_id < &incoming.id,
        std::cmp::Ordering::Less => false,
    }
}

/// Save one event as a savepoint of `outer`: a rejected or failed event
/// leaves the rest of the batch alone.
fn save_in(outer: &mut rusqlite::Transaction<'_>, event: &Event) -> Result<SaveEventStatus, DatabaseError> {
    use RejectedReason::*;
    let reject = |r| Ok(SaveEventStatus::Rejected(r));

    if event.kind.is_ephemeral() {
        return reject(Ephemeral);
    }
    if event.is_expired_at(Timestamp::now()) {
        return reject(Expired);
    }

    let tx = outer.savepoint().map_err(storage)?;
    let id = event.id.as_bytes().to_vec();
    let author = event.pubkey.to_bytes().to_vec();
    let kind = event.kind.as_u16() as i64;
    let created = event.created_at.as_secs() as i64;

    let exists: bool =
        tx.query_row("SELECT 1 FROM events WHERE id = ?1", [&id], |_| Ok(())).optional().map_err(storage)?.is_some();
    if exists {
        return reject(Duplicate);
    }
    // Only a deletion by the event's own author counts: anyone can publish a
    // deletion naming an id we haven't seen yet, and that mustn't block the
    // real author's event when it arrives.
    let deleted: bool = tx
        .query_row("SELECT 1 FROM deleted_ids WHERE id = ?1 AND pubkey = ?2", params![&id, &author], |_| Ok(()))
        .optional()
        .map_err(storage)?
        .is_some();
    if deleted {
        return reject(Deleted);
    }

    // Replaceable and addressable: keep only the newest version.
    let d_tag: Option<String> = if event.kind.is_addressable() {
        match event.tags.identifier() {
            Some(d) => Some(d.to_string()),
            None => return reject(Other),
        }
    } else {
        None
    };
    if event.kind.is_replaceable() || event.kind.is_addressable() {
        let d = d_tag.clone().unwrap_or_default();
        let deleted_at: Option<i64> = tx
            .query_row(
                "SELECT deleted_at FROM deleted_coords WHERE kind = ?1 AND pubkey = ?2 AND d_tag = ?3",
                params![kind, author, d],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if deleted_at.is_some_and(|t| created <= t) {
            return reject(Deleted);
        }
        let current: Option<(Vec<u8>, i64)> = tx
            .query_row(
                "SELECT id, created_at FROM events WHERE kind = ?1 AND pubkey = ?2 AND IFNULL(d_tag, '') = ?3",
                params![kind, author, d],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((old_id, old_created)) = current {
            let old_event_id = EventId::from_slice(&old_id).map_err(DatabaseError::storage)?;
            if stored_wins(Timestamp::from_secs(old_created as u64), &old_event_id, event) {
                return reject(Replaced);
            }
            tx.execute("DELETE FROM events WHERE id = ?1", [&old_id]).map_err(storage)?;
        }
    }

    // NIP-09: an author may only delete their own events.
    if event.kind == Kind::EventDeletion {
        for target in event.tags.event_ids() {
            let t = target.as_bytes().to_vec();
            let found: Option<(Vec<u8>, i64)> = tx
                .query_row("SELECT pubkey, created_at FROM events WHERE id = ?1", [&t], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .map_err(storage)?;
            match found {
                Some((pk, _)) if pk != author => return reject(InvalidDelete),
                Some((_, ts)) if ts > created => {} // newer than the deletion: keep
                Some(_) => {
                    tx.execute("DELETE FROM events WHERE id = ?1", [&t]).map_err(storage)?;
                    tx.execute(
                        "INSERT INTO deleted_ids (id, pubkey, verified) VALUES (?1, ?2, 1)
                         ON CONFLICT (id, pubkey) DO UPDATE SET verified = 1",
                        params![t, author],
                    )
                    .map_err(storage)?;
                }
                // Not seen yet: remember it, so it can't be stored later.
                None => {
                    tx.execute("INSERT OR IGNORE INTO deleted_ids (id, pubkey) VALUES (?1, ?2)", params![t, author])
                        .map_err(storage)?;
                }
            }
        }
        for coord in event.tags.coordinates() {
            let coord: &Coordinate = &coord;
            if coord.public_key != event.pubkey {
                return reject(InvalidDelete);
            }
            let ck = coord.kind.as_u16() as i64;
            let cpk = coord.public_key.to_bytes().to_vec();
            tx.execute(
                "INSERT INTO deleted_coords (kind, pubkey, d_tag, deleted_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (kind, pubkey, d_tag) DO UPDATE SET deleted_at = max(deleted_at, excluded.deleted_at)",
                params![ck, cpk, coord.identifier, created],
            )
            .map_err(storage)?;
            // Which events that removes is recorded by id too (verified:
            // they were here, and this is their author), so a column showing
            // one can tell it was deleted.
            tx.execute(
                "INSERT INTO deleted_ids (id, pubkey, verified)
                 SELECT id, pubkey, 1 FROM events
                 WHERE kind = ?1 AND pubkey = ?2 AND IFNULL(d_tag, '') = ?3 AND created_at <= ?4
                 ON CONFLICT (id, pubkey) DO UPDATE SET verified = 1",
                params![ck, cpk, coord.identifier, created],
            )
            .map_err(storage)?;
            tx.execute(
                "DELETE FROM events WHERE kind = ?1 AND pubkey = ?2 AND IFNULL(d_tag, '') = ?3 AND created_at <= ?4",
                params![ck, cpk, coord.identifier, created],
            )
            .map_err(storage)?;
        }
    }

    let expires: Option<i64> = event
        .tags
        .iter()
        .find(|t| t.kind() == "expiration")
        .and_then(|t| t.content())
        .and_then(|v| v.parse::<i64>().ok());

    // The search row first: the event keeps its number, which is the only
    // quick way to find that row again when the event goes.
    let fts: Option<i64> = match search_text(event) {
        Some(text) => {
            tx.prepare_cached("INSERT INTO events_fts (id, text) VALUES (?1, ?2)")
                .and_then(|mut s| s.execute(params![id, text]))
                .map_err(storage)?;
            Some(tx.last_insert_rowid())
        }
        None => None,
    };
    tx.prepare_cached(
        "INSERT INTO events (id, pubkey, kind, created_at, d_tag, expires_at, json, fts)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .and_then(|mut s| s.execute(params![id, author, kind, created, d_tag, expires, event.as_json(), fts]))
    .map_err(storage)?;
    if let Some((target, face)) = engagement_target(event) {
        tx.execute(
            "INSERT OR IGNORE INTO engagement (event_id, target, kind, author, face, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, target.to_vec(), kind, author, face, created],
        )
        .map_err(storage)?;
    }
    {
        let mut stmt = tx
            .prepare_cached("INSERT INTO tags (event_id, name, value, kind, created_at) VALUES (?1, ?2, ?3, ?4, ?5)")
            .map_err(storage)?;
        for tag in event.tags.iter() {
            if let (Some(letter), Some(value)) = (tag.single_letter_tag(), tag.content()) {
                stmt.execute(params![id, letter.to_string(), value, kind, created]).map_err(storage)?;
            }
        }
    }
    tx.commit().map_err(storage)?;
    Ok(SaveEventStatus::Success)
}

/// Kinds whose text goes into the search index.
const SEARCHABLE: &[u16] = &[1, 1111, 30023, 20, 21, 22, 34235, 34236, 30402, 9802, 1068, 30311, 31922, 31923];

/// The text to index for an event (titles and summaries included), if any.
fn search_text(event: &Event) -> Option<String> {
    let k = event.kind.as_u16();
    if k == 0 {
        let v: serde_json::Value = serde_json::from_str(&event.content).ok()?;
        let parts: Vec<&str> =
            ["display_name", "name", "nip05", "about"].iter().filter_map(|f| v.get(*f)?.as_str()).collect();
        return Some(parts.join(" "));
    }
    if !SEARCHABLE.contains(&k) {
        return None;
    }
    let mut text = String::new();
    for tag in event.tags.iter() {
        if matches!(tag.kind(), "title" | "summary" | "subject" | "alt" | "t")
            && let Some(v) = tag.content()
        {
            text.push_str(v);
            text.push(' ');
        }
    }
    text.push_str(&event.content);
    Some(text)
}

/// Make a user's query safe for FTS5: each word quoted, matched as a prefix.
pub fn fts_query(input: &str) -> Option<String> {
    let words: Vec<String> = input
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .take(12)
        .map(|w| format!("\"{}\"*", w.replace('"', "")))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// For reactions and reposts: the note they're on (the last `e` tag) and,
/// for reactions, the emoji as written (trimmed, at most 64 characters).
fn engagement_target(event: &Event) -> Option<([u8; 32], String)> {
    if !matches!(event.kind.as_u16(), 6 | 7 | 16) {
        return None;
    }
    let hex = event
        .tags
        .iter()
        .rev()
        .find(|t| t.as_slice().first().map(String::as_str) == Some("e"))
        .and_then(|t| t.as_slice().get(1))?;
    let target = EventId::from_hex(hex).ok()?;
    let face =
        if event.kind == Kind::Reaction { event.content.trim().chars().take(64).collect() } else { String::new() };
    Some((target.to_bytes(), face))
}

/// Reactions and reposts on one note, from the engagement table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reactions {
    /// People who reacted (each once; dislikes, "-", aren't counted).
    pub reactions: u32,
    /// (emoji as written, how many people), most first.
    pub faces: Vec<(String, u32)>,
    /// People who reposted.
    pub reposts: u32,
    /// Your own reaction: (emoji, its event id).
    pub mine: Option<(String, [u8; 32])>,
    pub reposted: bool,
}

impl Store {
    /// Who has an event of this kind with this single-letter tag (e.g. whose
    /// contact list names someone), without reading the events themselves.
    pub async fn tagged_by(
        &self,
        name: &str,
        value: &str,
        kind: Kind,
    ) -> Result<Vec<nostr::prelude::PublicKey>, DatabaseError> {
        let (name, value, kind) = (name.to_string(), value.to_string(), kind.as_u16());
        let rows: Vec<Vec<u8>> = self
            .reading(move |c| {
                let mut st = c
                    .prepare(
                        "SELECT DISTINCT e.pubkey FROM tags t JOIN events e ON e.id = t.event_id
                         WHERE t.name = ?1 AND t.value = ?2 AND t.kind = ?3",
                    )
                    .map_err(storage)?;
                st.query_map(rusqlite::params![name, value, kind], |r| r.get(0))
                    .map_err(storage)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(storage)
            })
            .await?;
        Ok(rows.iter().filter_map(|b| nostr::prelude::PublicKey::from_slice(b).ok()).collect())
    }

    /// Reaction and repost counts for `targets`, leaving out `excluded`
    /// authors (muted, spammy; never `me`). `me` gets their own reaction.
    pub async fn reactions(
        &self,
        targets: Vec<[u8; 32]>,
        me: Option<[u8; 32]>,
        excluded: std::collections::HashSet<[u8; 32]>,
    ) -> Result<std::collections::HashMap<[u8; 32], Reactions>, DatabaseError> {
        use rusqlite::types::Value;
        use std::collections::{HashMap, HashSet};
        if targets.is_empty() {
            return Ok(HashMap::new());
        }
        self.reading(move |c| {
            let marks = vec!["?"; targets.len()].join(",");
            let blobs = || targets.iter().map(|t| Value::Blob(t.to_vec())).collect::<Vec<_>>();
            let sql = format!(
                "SELECT target, kind, author, face, event_id FROM engagement
                 WHERE target IN ({marks}) ORDER BY created_at ASC"
            );
            let mut st = c.prepare(&sql).map_err(storage)?;
            let rows = st
                .query_map(rusqlite::params_from_iter(blobs()), |r| {
                    Ok((
                        r.get::<_, Vec<u8>>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, Vec<u8>>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Vec<u8>>(4)?,
                    ))
                })
                .map_err(storage)?;
            let mut out: HashMap<[u8; 32], Reactions> = HashMap::new();
            let mut seen: HashSet<([u8; 32], [u8; 32], bool)> = HashSet::new();
            let mut faces: HashMap<[u8; 32], HashMap<String, u32>> = HashMap::new();
            for row in rows {
                let (target, kind, author, face, id) = row.map_err(storage)?;
                let (Ok(target), Ok(author), Ok(id)) =
                    (<[u8; 32]>::try_from(target), <[u8; 32]>::try_from(author), <[u8; 32]>::try_from(id))
                else {
                    continue;
                };
                let mine = Some(author) == me;
                if !mine && excluded.contains(&author) {
                    continue;
                }
                let n = out.entry(target).or_default();
                if kind == 7 {
                    if face == "-" {
                        continue;
                    }
                    // Oldest first, so your newest reaction is the one kept.
                    if mine {
                        n.mine = Some((face.clone(), id));
                    }
                    if !seen.insert((target, author, true)) {
                        continue;
                    }
                    n.reactions += 1;
                    *faces.entry(target).or_default().entry(face).or_default() += 1;
                } else if seen.insert((target, author, false)) {
                    n.reposts += 1;
                    n.reposted |= mine;
                }
            }
            for (target, f) in faces {
                let mut list: Vec<(String, u32)> = f.into_iter().collect();
                list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                if let Some(n) = out.get_mut(&target) {
                    n.faces = list;
                }
            }
            Ok(out)
        })
        .await
    }
}

/// Unlock a connection with the raw 256-bit key (SQLCipher skips its
/// passphrase KDF for x'..' keys) and check it's the right one.
fn unlock(conn: &Connection, key: &[u8; 32]) -> Result<(), OpenError> {
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    conn.execute_batch(&format!("PRAGMA key = \"x'{hex}'\";"))?;
    // The first real read fails if the key is wrong.
    if conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)).is_err() {
        return Err(OpenError::WrongKeyOrCorrupt);
    }
    Ok(())
}

/// The writer thread: wait for an event, take whatever else is already
/// queued (no waiting, so a lone event isn't delayed), save them in one
/// transaction, answer each. Ends when every `Store` is gone.
fn write_batches(conn: &Mutex<Connection>, queue: &mpsc::Receiver<(Event, SaveReply)>) {
    while let Ok(first) = queue.recv() {
        let mut batch = vec![first];
        while batch.len() < BATCH {
            match queue.try_recv() {
                Ok(next) => batch.push(next),
                Err(_) => break,
            }
        }
        let Ok(mut guard) = conn.lock() else { return };
        let results: Vec<Result<SaveEventStatus, DatabaseError>> = match guard.transaction() {
            Ok(mut tx) => {
                let r: Vec<_> = batch.iter().map(|(e, _)| save_in(&mut tx, e)).collect();
                match tx.commit() {
                    Ok(()) => r,
                    Err(e) => {
                        let msg = e.to_string();
                        batch.iter().map(|_| Err(DatabaseError::storage(msg.clone()))).collect()
                    }
                }
            }
            Err(e) => {
                let msg = e.to_string();
                batch.iter().map(|_| Err(DatabaseError::storage(msg.clone()))).collect()
            }
        };
        drop(guard);
        for ((_, reply), result) in batch.into_iter().zip(results) {
            let _ = reply.send(result);
        }
    }
}

fn decode(json: String) -> Result<Event, DatabaseError> {
    Event::from_json(json).map_err(DatabaseError::storage)
}

impl NostrDatabase for Store {
    fn backend(&self) -> &'static str {
        "nevermore-sqlcipher"
    }

    fn features(&self) -> Features {
        Features { persistent: true, event_expiration: true, full_text_search: true, request_to_vanish: false }
    }

    fn save_event<'a>(&'a self, event: &'a Event) -> BoxedFuture<'a, Result<SaveEventStatus, DatabaseError>> {
        let event = event.clone();
        Box::pin(async move {
            let (tx, rx) = tokio::sync::oneshot::channel();
            self.saves.send((event, tx)).map_err(|_| DatabaseError::storage("the store's writer stopped"))?;
            rx.await.map_err(|_| DatabaseError::storage("the store's writer stopped"))?
        })
    }

    fn check_id<'a>(&'a self, event_id: &'a EventId) -> BoxedFuture<'a, Result<DatabaseEventStatus, DatabaseError>> {
        let id = event_id.as_bytes().to_vec();
        Box::pin(async move {
            self.reading(move |c| {
                let saved =
                    c.query_row("SELECT 1 FROM events WHERE id = ?1", [&id], |_| Ok(())).optional().map_err(storage)?;
                if saved.is_some() {
                    return Ok(DatabaseEventStatus::Saved);
                }
                // A recorded deletion isn't reported here: without the event
                // we can't tell whether its author made it (anyone can
                // publish a deletion naming any id). Saving checks that, and
                // refuses events their own author deleted.
                Ok(DatabaseEventStatus::NotExistent)
            })
            .await
        })
    }

    fn event_by_id<'a>(&'a self, event_id: &'a EventId) -> BoxedFuture<'a, Result<Option<Event>, DatabaseError>> {
        let id = event_id.as_bytes().to_vec();
        Box::pin(async move {
            self.reading(move |c| {
                let json: Option<String> = c
                    .query_row("SELECT json FROM events WHERE id = ?1", [&id], |r| r.get(0))
                    .optional()
                    .map_err(storage)?;
                json.map(decode).transpose()
            })
            .await
        })
    }

    fn count(&self, filter: Filter) -> BoxedFuture<'_, Result<usize, DatabaseError>> {
        Box::pin(async move { Ok(self.query(filter).await?.len()) })
    }

    fn query(&self, filter: Filter) -> BoxedFuture<'_, Result<BTreeSet<Event>, DatabaseError>> {
        Box::pin(async move {
            let found: Vec<Event> = self.reading(move |c| query::run(c, &filter)).await?;
            Ok(found.into_iter().collect())
        })
    }

    fn delete(&self, filter: Filter) -> BoxedFuture<'_, Result<(), DatabaseError>> {
        Box::pin(async move {
            self.blocking(move |c| {
                let ids = query::matching_ids(c, &filter)?;
                let tx = c.transaction().map_err(storage)?;
                for id in ids {
                    tx.execute("DELETE FROM events WHERE id = ?1", [&id]).map_err(storage)?;
                }
                tx.commit().map_err(storage)
            })
            .await
        })
    }

    fn wipe(&self) -> BoxedFuture<'_, Result<(), DatabaseError>> {
        Box::pin(async move {
            self.blocking(|c| {
                c.execute_batch("DELETE FROM events; DELETE FROM deleted_ids; DELETE FROM deleted_coords;")
                    .map_err(storage)
            })
            .await
        })
    }
}

#[cfg(test)]
mod tests;
