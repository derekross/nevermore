//! Schema migrations, applied in order and tracked with `PRAGMA user_version`.

use rusqlite::Connection;

const MIGRATIONS: &[&str] = &[
    // 1: events, single-letter tag index, deletion records.
    "CREATE TABLE events (
         id          BLOB PRIMARY KEY,
         pubkey      BLOB NOT NULL,
         kind        INTEGER NOT NULL,
         created_at  INTEGER NOT NULL,
         d_tag       TEXT,
         expires_at  INTEGER,
         json        TEXT NOT NULL
     ) WITHOUT ROWID;
     CREATE INDEX events_created ON events (created_at DESC);
     CREATE INDEX events_kind_created ON events (kind, created_at DESC);
     CREATE INDEX events_author_kind ON events (pubkey, kind, created_at DESC);
     CREATE INDEX events_address ON events (kind, pubkey, d_tag);
     CREATE INDEX events_expires ON events (expires_at) WHERE expires_at IS NOT NULL;

     CREATE TABLE tags (
         event_id  BLOB NOT NULL REFERENCES events (id) ON DELETE CASCADE,
         name      TEXT NOT NULL,
         value     TEXT NOT NULL
     );
     CREATE INDEX tags_lookup ON tags (name, value);
     CREATE INDEX tags_event ON tags (event_id);

     CREATE TABLE deleted_ids (
         id      BLOB PRIMARY KEY,
         pubkey  BLOB NOT NULL
     ) WITHOUT ROWID;

     CREATE TABLE deleted_coords (
         kind        INTEGER NOT NULL,
         pubkey      BLOB NOT NULL,
         d_tag       TEXT NOT NULL,
         deleted_at  INTEGER NOT NULL,
         PRIMARY KEY (kind, pubkey, d_tag)
     ) WITHOUT ROWID;",
    // 2: a record of every signature Nevermore asked for.
    "CREATE TABLE audit_log (
         at        INTEGER NOT NULL,
         account   BLOB NOT NULL,
         kind      INTEGER NOT NULL,
         event_id  BLOB,
         outcome   TEXT NOT NULL,
         summary   TEXT NOT NULL
     );
     CREATE INDEX audit_log_at ON audit_log (at DESC);",
    // 3: full-text search over content kinds and profiles. Rows follow the
    // events table (a trigger removes them when an event goes).
    "CREATE VIRTUAL TABLE events_fts USING fts5(
         id UNINDEXED,
         text,
         tokenize = 'unicode61 remove_diacritics 2'
     );
     CREATE TRIGGER events_fts_delete AFTER DELETE ON events BEGIN
         DELETE FROM events_fts WHERE id = old.id;
     END;
     INSERT INTO events_fts (id, text)
         SELECT id, json_extract(json, '$.content') FROM events
         WHERE kind IN (1, 1111, 30023, 20, 21, 22, 34235, 34236, 30402, 9802, 1068, 30311, 31922, 31923)
         UNION ALL
         SELECT id, coalesce(json_extract(json_extract(json, '$.content'), '$.display_name'), '') || ' ' ||
                    coalesce(json_extract(json_extract(json, '$.content'), '$.name'), '') || ' ' ||
                    coalesce(json_extract(json_extract(json, '$.content'), '$.nip05'), '') || ' ' ||
                    coalesce(json_extract(json_extract(json, '$.content'), '$.about'), '')
         FROM events WHERE kind = 0 AND json_valid(json_extract(json, '$.content'));",
    // 4: small private values (decks, per account), kept inside the
    // encrypted database rather than in plain files.
    "CREATE TABLE kv (
         scope  TEXT NOT NULL,
         key    TEXT NOT NULL,
         value  TEXT NOT NULL,
         PRIMARY KEY (scope, key)
     ) WITHOUT ROWID;",
    // 5: private messages (NIP-17), decrypted once and kept here, inside the
    // encrypted database. Wraps that couldn't be opened are remembered so
    // they're never asked about again.
    "CREATE TABLE dm_messages (
         wrap_id       BLOB PRIMARY KEY,
         account       BLOB NOT NULL,
         conversation  TEXT NOT NULL,
         rumor_id      BLOB NOT NULL,
         sender        BLOB NOT NULL,
         kind          INTEGER NOT NULL,
         created_at    INTEGER NOT NULL,
         json          TEXT NOT NULL,
         UNIQUE (account, rumor_id)
     ) WITHOUT ROWID;
     CREATE INDEX dm_conversation ON dm_messages (account, conversation, created_at DESC);
     CREATE INDEX dm_account ON dm_messages (account, created_at DESC);
     CREATE TABLE dm_unreadable (
         wrap_id  BLOB PRIMARY KEY,
         account  BLOB NOT NULL,
         reason   TEXT NOT NULL
     ) WITHOUT ROWID;",
];

pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let current: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
        tx.commit()?;
    }
    Ok(())
}
