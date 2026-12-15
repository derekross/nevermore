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
    // 6: tag rows carry their event's kind and time, so "events tagging X"
    // (notifications, replies, reactions, hashtags) is answered from one
    // index without reading (and decrypting) every event of a kind.
    "ALTER TABLE tags ADD COLUMN kind INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE tags ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0;
     UPDATE tags SET kind = e.kind, created_at = e.created_at FROM events e WHERE e.id = tags.event_id;
     DROP INDEX tags_lookup;
     CREATE INDEX tags_find ON tags (name, value, created_at DESC, kind, event_id);",
    // 7: newest first, with kind and author in the index: a column of many
    // authors (Following) walks back from now and stops once the page is
    // full, instead of gathering everything they ever wrote and sorting.
    "DROP INDEX events_created;
     CREATE INDEX events_time ON events (created_at DESC, kind, pubkey);",
    // 8: reactions and reposts as small rows (the note they're on, who,
    // which emoji), so counting them never parses the events. The target is
    // the last `e` tag, as NIP-25 says. Rows go when their event does.
    "CREATE TABLE engagement (
         event_id  BLOB PRIMARY KEY,
         target    BLOB NOT NULL,
         kind      INTEGER NOT NULL,
         author    BLOB NOT NULL,
         face      TEXT NOT NULL DEFAULT '',
         created_at INTEGER NOT NULL
     ) WITHOUT ROWID;
     CREATE INDEX engagement_target ON engagement (target, created_at, kind, author, face);
     CREATE TRIGGER engagement_delete AFTER DELETE ON events BEGIN
         DELETE FROM engagement WHERE event_id = old.id;
     END;
     INSERT OR IGNORE INTO engagement (event_id, target, kind, author, face, created_at)
         SELECT id, target, kind, pubkey, face, created_at FROM (
             SELECT e.id, e.kind, e.pubkey, e.created_at,
                    CASE WHEN e.kind = 7 THEN substr(trim(json_extract(e.json, '$.content')), 1, 64) ELSE '' END AS face,
                    unhex((SELECT json_extract(j.value, '$[1]') FROM json_each(e.json, '$.tags') j
                           WHERE json_extract(j.value, '$[0]') = 'e' ORDER BY j.key DESC LIMIT 1)) AS target
             FROM events e WHERE e.kind IN (6, 7, 16)
         ) WHERE target IS NOT NULL AND length(target) = 32;",
    // A deletion record per (event, deleter): anyone can name an event we
    // haven't seen, and only its author's deletion counts once it arrives.
    // `verified`: the event was here and its author deleted it.
    "CREATE TABLE deleted_ids_new (
         id        BLOB NOT NULL,
         pubkey    BLOB NOT NULL,
         verified  INTEGER NOT NULL DEFAULT 0,
         PRIMARY KEY (id, pubkey)
     ) WITHOUT ROWID;
     INSERT OR IGNORE INTO deleted_ids_new (id, pubkey) SELECT id, pubkey FROM deleted_ids;
     DROP TABLE deleted_ids;
     ALTER TABLE deleted_ids_new RENAME TO deleted_ids;",
    // 10: each event remembers its search row. The search table can only
    // find a row quickly by its own number (its `id` column has no index),
    // so removing by id read the whole table for every event that went:
    // each replaced profile, contact list or stream update.
    "ALTER TABLE events ADD COLUMN fts INTEGER;
     CREATE TABLE fts_map (id BLOB PRIMARY KEY, r INTEGER NOT NULL) WITHOUT ROWID;
     INSERT OR IGNORE INTO fts_map (id, r) SELECT id, rowid FROM events_fts;
     UPDATE events SET fts = (SELECT r FROM fts_map WHERE fts_map.id = events.id)
         WHERE id IN (SELECT id FROM fts_map);
     DROP TABLE fts_map;
     DROP TRIGGER events_fts_delete;
     CREATE TRIGGER events_fts_delete AFTER DELETE ON events WHEN old.fts IS NOT NULL BEGIN
         DELETE FROM events_fts WHERE rowid = old.fts;
     END;",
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A store from before migration 10: its events learn their search
    /// rows, and removing an event removes its search row (by number, not
    /// by reading the whole search table).
    #[test]
    fn events_remember_their_search_rows() {
        let conn = Connection::open_in_memory().unwrap();
        for (i, sql) in MIGRATIONS.iter().take(9).enumerate() {
            conn.execute_batch(sql).unwrap();
            conn.execute_batch(&format!("PRAGMA user_version = {}", i + 1)).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO events (id, pubkey, kind, created_at, json) VALUES (x'01', x'aa', 1, 10, '{}');
             INSERT INTO events (id, pubkey, kind, created_at, json) VALUES (x'02', x'aa', 7, 11, '{}');
             INSERT INTO events (id, pubkey, kind, created_at, json) VALUES (x'03', x'aa', 1, 12, '{}');
             INSERT INTO events_fts (id, text) VALUES (x'01', 'ravens at midnight');
             INSERT INTO events_fts (id, text) VALUES (x'03', 'a quiet morning');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let fts = |id: u8| -> Option<i64> {
            conn.query_row("SELECT fts FROM events WHERE id = ?1", [vec![id]], |r| r.get(0)).unwrap()
        };
        assert!(fts(1).is_some() && fts(3).is_some());
        assert_eq!(fts(2), None, "a reaction has no search row");
        let found = |word: &str| -> Vec<Vec<u8>> {
            let mut q = conn.prepare("SELECT id FROM events_fts WHERE events_fts MATCH ?1").unwrap();
            q.query_map([word], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
        };
        assert_eq!(found("ravens"), vec![vec![1u8]]);
        conn.execute("DELETE FROM events WHERE id = x'01'", []).unwrap();
        assert!(found("ravens").is_empty(), "its search row went with it");
        assert_eq!(found("morning"), vec![vec![3u8]], "and only its own");
        // The removal is by row number: no scan of the search table.
        let plan: Vec<String> = conn
            .prepare("EXPLAIN QUERY PLAN DELETE FROM events_fts WHERE rowid = 5")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(3))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        // "INDEX 0:=" is the search table's lookup by row number; a bare
        // "INDEX 0:" would be reading all of it.
        assert!(plan.iter().any(|p| p.contains("0:=")), "{plan:?}");
    }

    /// A store from before migration 6: its tag rows get their event's
    /// kind and time, and tag lookups use the new index.
    #[test]
    fn tags_gain_kind_and_time() {
        let conn = Connection::open_in_memory().unwrap();
        for (i, sql) in MIGRATIONS.iter().take(5).enumerate() {
            conn.execute_batch(sql).unwrap();
            conn.execute_batch(&format!("PRAGMA user_version = {}", i + 1)).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO events (id, pubkey, kind, created_at, json) VALUES (x'01', x'02', 7, 1234, '{}');
             INSERT INTO tags (event_id, name, value) VALUES (x'01', 'e', 'abc');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let (kind, at): (i64, i64) = conn
            .query_row("SELECT kind, created_at FROM tags WHERE value = 'abc'", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((kind, at), (7, 1234));
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v as usize, MIGRATIONS.len());
    }
}
