//! Published rankings to pick from, for both apps' column builders.

use std::sync::Arc;

use nm_core::Core;
use serde_json::{Value, json};

/// {error, rankings: [{id, title, notes, size, at, mine, by: {pubkey, name,
/// picture, shape}}]}, from you and people you trust first.
pub async fn list(core: &Arc<Core>) -> Value {
    listed(core, "").await
}

/// Read one that was picked, so its column opens at once. The list again: a
/// ranking that turns out to be incomplete is no longer in it.
pub async fn pick(core: &Arc<Core>, id: &str) -> Value {
    let Ok(id) = nm_core::nostr_sdk::prelude::EventId::from_hex(id) else { return list(core).await };
    match core.published_ranking(&id).await {
        Ok(_) => list(core).await,
        Err(_) => listed(core, "That ranking is incomplete. Pick another.").await,
    }
}

async fn listed(core: &Arc<Core>, error: &str) -> Value {
    let found = match core.published_rankings().await {
        Ok(f) => f,
        Err(_) => return json!({ "error": "Couldn't reach TrustR's relays.", "rankings": [] }),
    };
    let me = core.account().await;
    let mut authors: Vec<_> = found.iter().map(|l| l.author).collect();
    authors.sort();
    authors.dedup();
    let mut who = crate::widgets::people(core, &authors).await;
    // Mostly strangers: give their names a moment.
    for _ in 0..8 {
        if who.len() == authors.len() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        who = crate::widgets::people(core, &authors).await;
    }
    let rankings: Vec<Value> = found
        .iter()
        .map(|l| {
            json!({
                "id": l.request.to_hex(),
                "title": l.title,
                "notes": l.notes,
                "size": l.size,
                "at": l.at,
                "mine": Some(l.author) == me,
                "by": crate::widgets::person(&who, &l.author),
            })
        })
        .collect();
    json!({ "error": error, "rankings": rankings })
}
