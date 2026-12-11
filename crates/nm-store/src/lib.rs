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
use std::sync::{Arc, Mutex};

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

/// The encrypted event store. Cheap to clone.
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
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
        Self::init(conn, key)
    }

    /// An encrypted in-memory store, for tests.
    pub fn open_in_memory(key: &[u8; 32]) -> Result<Self, OpenError> {
        Self::init(Connection::open_in_memory()?, key)
    }

    fn init(conn: Connection, key: &[u8; 32]) -> Result<Self, OpenError> {
        // Raw 256-bit key: SQLCipher skips its passphrase KDF for x'..' keys.
        let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
        conn.execute_batch(&format!("PRAGMA key = \"x'{hex}'\";"))?;
        // The first real read fails if the key is wrong.
        if conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)).is_err() {
            return Err(OpenError::WrongKeyOrCorrupt);
        }
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA temp_store = MEMORY;",
        )?;
        schema::migrate(&conn)?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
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
        self.blocking(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row("SELECT value FROM kv WHERE scope = ?1 AND key = ?2", params![scope, key], |r| r.get(0))
                .optional()
                .map_err(storage)
        })
        .await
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

    /// Every value in a scope, as (key, value), by key.
    pub async fn values(&self, scope: &str) -> Result<Vec<(String, String)>, DatabaseError> {
        let scope = scope.to_string();
        self.blocking(move |c| {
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
        self.blocking(move |c| {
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
        self.blocking(move |c| {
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
        self.blocking(move |c| {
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

fn save(conn: &mut Connection, event: &Event) -> Result<SaveEventStatus, DatabaseError> {
    use RejectedReason::*;
    let reject = |r| Ok(SaveEventStatus::Rejected(r));

    if event.kind.is_ephemeral() {
        return reject(Ephemeral);
    }
    if event.is_expired_at(Timestamp::now()) {
        return reject(Expired);
    }

    let tx = conn.transaction().map_err(storage)?;
    let id = event.id.as_bytes().to_vec();
    let author = event.pubkey.to_bytes().to_vec();
    let kind = event.kind.as_u16() as i64;
    let created = event.created_at.as_secs() as i64;

    let exists: bool =
        tx.query_row("SELECT 1 FROM events WHERE id = ?1", [&id], |_| Ok(())).optional().map_err(storage)?.is_some();
    if exists {
        return reject(Duplicate);
    }
    let deleted: bool = tx
        .query_row("SELECT 1 FROM deleted_ids WHERE id = ?1", [&id], |_| Ok(()))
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
                    tx.execute("INSERT OR IGNORE INTO deleted_ids (id, pubkey) VALUES (?1, ?2)", params![t, author])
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

    tx.execute(
        "INSERT INTO events (id, pubkey, kind, created_at, d_tag, expires_at, json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, author, kind, created, d_tag, expires, event.as_json()],
    )
    .map_err(storage)?;
    if let Some(text) = search_text(event) {
        tx.execute("INSERT INTO events_fts (id, text) VALUES (?1, ?2)", params![id, text]).map_err(storage)?;
    }
    {
        let mut stmt =
            tx.prepare_cached("INSERT INTO tags (event_id, name, value) VALUES (?1, ?2, ?3)").map_err(storage)?;
        for tag in event.tags.iter() {
            if let (Some(letter), Some(value)) = (tag.single_letter_tag(), tag.content()) {
                stmt.execute(params![id, letter.to_string(), value]).map_err(storage)?;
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
        Box::pin(async move { self.blocking(move |c| save(c, &event)).await })
    }

    fn check_id<'a>(&'a self, event_id: &'a EventId) -> BoxedFuture<'a, Result<DatabaseEventStatus, DatabaseError>> {
        let id = event_id.as_bytes().to_vec();
        Box::pin(async move {
            self.blocking(move |c| {
                let saved =
                    c.query_row("SELECT 1 FROM events WHERE id = ?1", [&id], |_| Ok(())).optional().map_err(storage)?;
                if saved.is_some() {
                    return Ok(DatabaseEventStatus::Saved);
                }
                let deleted = c
                    .query_row("SELECT 1 FROM deleted_ids WHERE id = ?1", [&id], |_| Ok(()))
                    .optional()
                    .map_err(storage)?;
                Ok(if deleted.is_some() { DatabaseEventStatus::Deleted } else { DatabaseEventStatus::NotExistent })
            })
            .await
        })
    }

    fn event_by_id<'a>(&'a self, event_id: &'a EventId) -> BoxedFuture<'a, Result<Option<Event>, DatabaseError>> {
        let id = event_id.as_bytes().to_vec();
        Box::pin(async move {
            self.blocking(move |c| {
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
            let found: Vec<Event> = self.blocking(move |c| query::run(c, &filter)).await?;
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
