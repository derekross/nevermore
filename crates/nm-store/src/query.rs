//! Turns a NIP-01 `Filter` into SQL against the events and tags tables.

use nostr::prelude::{Event, Filter, Timestamp};
use nostr_database::error::{Error as DatabaseError, ErrorKind};
use rusqlite::Connection;
use rusqlite::types::Value;

fn storage(e: rusqlite::Error) -> DatabaseError {
    DatabaseError::storage(e)
}

/// SQL `WHERE` clause and its parameters for a filter.
fn where_clause(filter: &Filter) -> Result<(String, Vec<Value>), DatabaseError> {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(search) = &filter.search {
        // NIP-50 extensions (include:spam, domain:…) are for relays; ignore them.
        let words: String = search.split_whitespace().filter(|w| !w.contains(':')).collect::<Vec<_>>().join(" ");
        let Some(q) = crate::fts_query(&words) else {
            return Err(DatabaseError::new(ErrorKind::Unsupported, "empty search"));
        };
        clauses.push("e.id IN (SELECT id FROM events_fts WHERE events_fts MATCH ?)".into());
        params.push(Value::Text(q));
    }

    let list = |column: &str, values: Vec<Value>, clauses: &mut Vec<String>, params: &mut Vec<Value>| {
        let marks = vec!["?"; values.len()].join(",");
        clauses.push(format!("{column} IN ({marks})"));
        params.extend(values);
    };

    if let Some(ids) = &filter.ids {
        list("e.id", ids.iter().map(|i| Value::Blob(i.as_bytes().to_vec())).collect(), &mut clauses, &mut params);
    }
    if let Some(authors) = &filter.authors {
        list(
            "e.pubkey",
            authors.iter().map(|p| Value::Blob(p.to_bytes().to_vec())).collect(),
            &mut clauses,
            &mut params,
        );
    }
    if let Some(kinds) = &filter.kinds {
        list("e.kind", kinds.iter().map(|k| Value::Integer(k.as_u16() as i64)).collect(), &mut clauses, &mut params);
    }
    if let Some(since) = filter.since {
        clauses.push("e.created_at >= ?".into());
        params.push(Value::Integer(since.as_secs() as i64));
    }
    if let Some(until) = filter.until {
        clauses.push("e.created_at <= ?".into());
        params.push(Value::Integer(until.as_secs() as i64));
    }
    for (letter, values) in filter.generic_tags.iter() {
        let marks = vec!["?"; values.len()].join(",");
        clauses.push(format!(
            "EXISTS (SELECT 1 FROM tags t WHERE t.event_id = e.id AND t.name = ? AND t.value IN ({marks}))"
        ));
        params.push(Value::Text(letter.to_string()));
        params.extend(values.iter().map(|v| Value::Text(v.clone())));
    }
    // Never return expired events.
    clauses.push("(e.expires_at IS NULL OR e.expires_at > ?)".into());
    params.push(Value::Integer(Timestamp::now().as_secs() as i64));

    Ok((clauses.join(" AND "), params))
}

/// Events matching `filter`, newest first, honouring `limit`.
pub fn run(conn: &Connection, filter: &Filter) -> Result<Vec<Event>, DatabaseError> {
    if filter.limit == Some(0) {
        return Ok(Vec::new());
    }
    let (clause, mut params) = where_clause(filter)?;
    let mut sql = format!("SELECT e.json FROM events e WHERE {clause} ORDER BY e.created_at DESC, e.id ASC");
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
    let (clause, mut params) = where_clause(filter)?;
    let mut sql = format!("SELECT e.id FROM events e WHERE {clause} ORDER BY e.created_at DESC");
    if let Some(limit) = filter.limit {
        sql.push_str(" LIMIT ?");
        params.push(Value::Integer(limit as i64));
    }
    let mut stmt = conn.prepare(&sql).map_err(storage)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), |r| r.get::<_, Vec<u8>>(0)).map_err(storage)?;
    rows.collect::<Result<_, _>>().map_err(storage)
}
