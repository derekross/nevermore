//! Turns a NIP-01 `Filter` into SQL against the events and tags tables.

use nostr::prelude::{Event, Filter, Timestamp};
use nostr_database::error::{Error as DatabaseError, ErrorKind};
use rusqlite::Connection;
use rusqlite::types::Value;

fn storage(e: rusqlite::Error) -> DatabaseError {
    DatabaseError::storage(e)
}

fn marks(n: usize) -> String {
    vec!["?"; n].join(",")
}

/// The FTS match string for a NIP-50 search, or an error if nothing's left.
fn search_query(search: &str) -> Result<String, DatabaseError> {
    // NIP-50 extensions (include:spam, domain:…) are for relays; ignore them.
    let words: String = search.split_whitespace().filter(|w| !w.contains(':')).collect::<Vec<_>>().join(" ");
    crate::fts_query(&words).ok_or_else(|| DatabaseError::new(ErrorKind::Unsupported, "empty search"))
}

/// A query for the (id, created_at) of matching events, newest first and
/// limited, that reads only indexes: never an event's row, so nothing is
/// decrypted or parsed until the final page is known.
///
/// - Tag filters with nothing more selective (no ids, no authors) are
///   answered from the tag index, which carries each event's kind and time.
/// - Everything else uses the events indexes; other tag filters become
///   `id IN (tag lookup)`.
///
/// Expiry is checked afterwards, on the page itself.
fn candidates(filter: &Filter) -> Result<(String, Vec<Value>), DatabaseError> {
    let mut params: Vec<Value> = Vec::new();
    let mut tags: Vec<(String, Vec<String>)> =
        filter.generic_tags.iter().map(|(l, v)| (l.to_string(), v.iter().cloned().collect())).collect();
    tags.sort_by_key(|(_, v)| v.len()); // the most selective first
    let kinds: Option<Vec<Value>> =
        filter.kinds.as_ref().map(|k| k.iter().map(|k| Value::Integer(k.as_u16() as i64)).collect());

    let by_tag = filter.ids.is_none() && filter.authors.is_none() && !tags.is_empty();
    let (sql, rest) = if by_tag {
        let (name, values) = tags.remove(0);
        let mut c = vec![format!("t.name = ? AND t.value IN ({})", marks(values.len()))];
        params.push(Value::Text(name));
        params.extend(values.into_iter().map(Value::Text));
        if let Some(k) = &kinds {
            c.push(format!("t.kind IN ({})", marks(k.len())));
            params.extend(k.iter().cloned());
        }
        if let Some(since) = filter.since {
            c.push("t.created_at >= ?".into());
            params.push(Value::Integer(since.as_secs() as i64));
        }
        if let Some(until) = filter.until {
            c.push("t.created_at <= ?".into());
            params.push(Value::Integer(until.as_secs() as i64));
        }
        (
            "SELECT DISTINCT t.event_id AS id, t.created_at AS created_at FROM tags t WHERE ".to_string(),
            (c, "t.event_id"),
        )
    } else {
        let mut c: Vec<String> = Vec::new();
        if let Some(ids) = &filter.ids {
            c.push(format!("e.id IN ({})", marks(ids.len())));
            params.extend(ids.iter().map(|i| Value::Blob(i.as_bytes().to_vec())));
        }
        if let Some(authors) = &filter.authors {
            c.push(format!("e.pubkey IN ({})", marks(authors.len())));
            params.extend(authors.iter().map(|p| Value::Blob(p.to_bytes().to_vec())));
        }
        if let Some(k) = &kinds {
            c.push(format!("e.kind IN ({})", marks(k.len())));
            params.extend(k.iter().cloned());
        }
        if let Some(since) = filter.since {
            c.push("e.created_at >= ?".into());
            params.push(Value::Integer(since.as_secs() as i64));
        }
        if let Some(until) = filter.until {
            c.push("e.created_at <= ?".into());
            params.push(Value::Integer(until.as_secs() as i64));
        }
        // Many authors: walk the time index (see migration 7). A few: their
        // own index is quicker.
        // (Not for one-per-person kinds like profiles: each author's newest
        // is right at the front of their own index.)
        let per_person =
            filter.kinds.as_ref().is_none_or(|k| k.iter().any(|k| k.is_replaceable() || k.is_addressable()));
        let many = filter.ids.is_none()
            && filter.limit.is_some()
            && !per_person
            && filter.authors.as_ref().is_some_and(|a| a.len() > 8);
        let from = if many { "events e INDEXED BY events_time" } else { "events e" };
        (format!("SELECT e.id AS id, e.created_at AS created_at FROM {from} WHERE "), (c, "e.id"))
    };
    let (mut clauses, id_col) = rest;
    for (name, values) in tags {
        clauses.push(format!(
            "{id_col} IN (SELECT event_id FROM tags WHERE name = ? AND value IN ({}))",
            marks(values.len())
        ));
        params.push(Value::Text(name));
        params.extend(values.into_iter().map(Value::Text));
    }
    if let Some(search) = &filter.search {
        clauses.push(format!("{id_col} IN (SELECT id FROM events_fts WHERE events_fts MATCH ?)"));
        params.push(Value::Text(search_query(search)?));
    }
    if clauses.is_empty() {
        clauses.push("1".into());
    }
    let mut sql = format!("{sql}{} ORDER BY created_at DESC, id ASC", clauses.join(" AND "));
    if let Some(limit) = filter.limit {
        // A little extra, in case some of the page turns out to be expired.
        sql.push_str(" LIMIT ?");
        params.push(Value::Integer(limit as i64 + 16));
    }
    Ok((sql, params))
}

/// Events matching `filter`, newest first, honouring `limit`.
pub fn run(conn: &Connection, filter: &Filter) -> Result<Vec<Event>, DatabaseError> {
    if filter.limit == Some(0) {
        return Ok(Vec::new());
    }
    let (inner, mut params) = candidates(filter)?;
    let mut sql = format!(
        "SELECT e.json FROM ({inner}) c JOIN events e ON e.id = c.id
         WHERE (e.expires_at IS NULL OR e.expires_at > ?)
         ORDER BY c.created_at DESC, c.id ASC"
    );
    params.push(Value::Integer(Timestamp::now().as_secs() as i64));
    if let Some(limit) = filter.limit {
        sql.push_str(" LIMIT ?");
        params.push(Value::Integer(limit as i64));
    }
    let mut stmt = conn.prepare_cached(&sql).map_err(storage)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), |r| r.get::<_, String>(0)).map_err(storage)?;
    let mut out = Vec::new();
    for json in rows {
        out.push(Event::from_json(json.map_err(storage)?).map_err(DatabaseError::storage)?);
    }
    Ok(out)
}

/// Raw ids of events matching `filter` (used by `delete`).
pub fn matching_ids(conn: &Connection, filter: &Filter) -> Result<Vec<Vec<u8>>, DatabaseError> {
    let (inner, params) = candidates(filter)?;
    let sql = format!("SELECT id FROM ({inner})");
    let mut stmt = conn.prepare(&sql).map_err(storage)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), |r| r.get::<_, Vec<u8>>(0)).map_err(storage)?;
    rows.collect::<Result<_, _>>().map_err(storage)
}

#[cfg(test)]
mod plans {
    use super::*;
    use nostr::prelude::*;

    /// The queries columns make are answered from indexes alone (no event
    /// rows read until the final page): see docs/PERFORMANCE.md.
    #[test]
    fn column_queries_use_covering_indexes() {
        let store = crate::Store::open_in_memory(&[7u8; 32]).unwrap();
        let conn = store.conn.lock().unwrap();
        let k = Keys::generate();
        let id = EventId::from_byte_array([1u8; 32]);
        let many = || (0..20).map(|_| Keys::generate().public_key());
        let cases = [
            (
                "following",
                Filter::new().authors(many()).kinds([Kind::TextNote, Kind::Repost]).limit(1200),
                "COVERING INDEX events_time",
            ),
            (
                "profile",
                Filter::new().author(k.public_key()).kinds([Kind::TextNote]).limit(100),
                "COVERING INDEX events_author_kind",
            ),
            ("profiles", Filter::new().authors(many()).kind(Kind::Metadata), "pubkey=?)"),
            (
                "notifications",
                Filter::new().pubkey(k.public_key()).kinds([Kind::TextNote, Kind::Reaction]).limit(300),
                "COVERING INDEX tags_find",
            ),
            ("replies", Filter::new().events([id]).kinds([Kind::TextNote, Kind::Comment]), "COVERING INDEX tags_find"),
            ("hashtag", Filter::new().hashtag("nostr").kinds([Kind::TextNote]).limit(300), "COVERING INDEX tags_find"),
        ];
        for (name, f, want) in cases {
            let (inner, params) = candidates(&f).unwrap();
            let mut st = conn.prepare(&format!("EXPLAIN QUERY PLAN {inner}")).unwrap();
            let plan: Vec<String> = st
                .query_map(rusqlite::params_from_iter(params), |r| r.get::<_, String>(3))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            let plan = plan.join(" | ");
            assert!(plan.contains(want), "{name}: {plan}");
        }
    }
}
