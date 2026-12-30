//! The dashboard columns ("widgets"): people to follow, live now, your
//! week, trending, read later, saved searches. Their data as JSON, the
//! same for every app. (The summary widget asks the assistant, which only
//! the desktop has.)

use std::collections::HashMap;
use std::sync::Arc;

use nm_core::Core;
use nm_core::nostr_sdk::prelude::*;
use serde_json::{Value, json};

/// Who people are: name, picture, shape.
pub async fn people(core: &Arc<Core>, pks: &[PublicKey]) -> HashMap<PublicKey, (String, String, String)> {
    core.fetch_missing_profiles(pks.to_vec());
    core.profiles(pks)
        .await
        .iter()
        .map(|p| {
            let picture = Metadata::from_json(&p.content)
                .ok()
                .and_then(|m| m.picture)
                .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
                .unwrap_or_default();
            (
                p.pubkey,
                (nm_core::display_name(p).unwrap_or_default(), picture, nm_core::avatar_shape(p).unwrap_or_default()),
            )
        })
        .collect()
}

pub fn person(who: &HashMap<PublicKey, (String, String, String)>, pk: &PublicKey) -> Value {
    let w = who.get(pk).cloned().unwrap_or_default();
    let name = if w.0.is_empty() { crate::rows::short_npub(pk) } else { w.0 };
    json!({ "pubkey": pk.to_hex(), "name": name, "picture": w.1, "shape": w.2 })
}

pub fn snippet(e: &Event) -> String {
    let t: String = e.content.split_whitespace().collect::<Vec<_>>().join(" ");
    nm_core::decks::clip(&t, 160)
}

/// You and the people you follow (and your network, if you chose that):
/// their media and link previews load by themselves, as in the columns.
pub async fn trusted_set(core: &Arc<Core>) -> std::collections::HashSet<PublicKey> {
    core.media_trusted().await
}

/// A note as the widgets draw it: author, plain text, first link, media.
pub fn note_card(
    e: &Event,
    who: &HashMap<PublicKey, (String, String, String)>,
    trusted: &std::collections::HashSet<PublicKey>,
) -> Value {
    let c = crate::content::parse_with_emoji(&e.content, &Default::default());
    let name = |pk: &PublicKey| who.get(pk).map(|w| w.0.clone()).filter(|n| !n.is_empty());
    json!({
        "id": e.id.to_hex(),
        "text": crate::content::to_plain(&e.content, name, 280),
        "by": person(who, &e.pubkey),
        "images": c.images,
        "videos": c.videos,
        "link": crate::content::card_link(&c).unwrap_or_default(),
        "trusted": trusted.contains(&e.pubkey),
    })
}

/// "Followed by Mara, Silas and 12 others".
fn followed_by(names: &[&str], n: u32) -> String {
    let rest = n.saturating_sub(names.len() as u32);
    match (names, rest) {
        ([], 1) => "Followed by 1 person you follow".into(),
        ([], n) => format!("Followed by {n} people you follow"),
        ([one], 0) => format!("Followed by {one}"),
        ([first, .., last], 0) => format!("Followed by {first} and {last}"),
        (_, 1) => format!("Followed by {} and 1 other", names.join(", ")),
        (_, n) => format!("Followed by {} and {n} others", names.join(", ")),
    }
}

/// Minutes to read an article at an unhurried pace.
fn reading_minutes(md: &str) -> u32 {
    let words = md.split_whitespace().count() as u32;
    words.div_ceil(238).max(1)
}

/// A widget's data. `utc_offset`: the reader's clock, in seconds east of
/// UTC (your week is counted in your days).
pub async fn compute(core: &Arc<Core>, kind: &str, utc_offset: i64) -> Result<Value, String> {
    match kind {
        "people" => {
            let s = core.suggest_people(12).await;
            let pks: Vec<PublicKey> = s.iter().filter_map(|x| PublicKey::from_hex(&x.pubkey).ok()).collect();
            let known = s.iter().flat_map(|x| x.known.iter().copied());
            let who = people(core, &pks.iter().copied().chain(known).collect::<Vec<_>>()).await;
            // Suggestions are people you don't follow: their pictures load
            // only if your network's do (Settings › Media).
            let trusted = trusted_set(core).await;
            Ok(json!(
                s.iter()
                    .zip(&pks)
                    .map(|(x, pk)| {
                        let mut p = person(&who, pk);
                        p["followed_by"] = json!(x.followed_by);
                        // Only names that are here: a key says nothing.
                        let names: Vec<&str> = x
                            .known
                            .iter()
                            .filter_map(|k| who.get(k).map(|w| w.0.as_str()).filter(|n| !n.is_empty()))
                            .collect();
                        p["why"] = json!(followed_by(&names, x.followed_by));
                        p["media"] = json!(trusted.contains(pk));
                        p
                    })
                    .collect::<Vec<_>>()
            ))
        }
        "live" => {
            let l = core.live_now().await;
            let pks: Vec<PublicKey> = l.iter().filter_map(|x| PublicKey::from_hex(&x.host).ok()).collect();
            let who = people(core, &pks).await;
            // Hosts can be follows of follows: only your own follows'
            // pictures load by themselves.
            let near = trusted_set(core).await;
            Ok(json!(
                l.iter()
                    .zip(&pks)
                    .map(|(x, pk)| {
                        let mut host = person(&who, pk);
                        host["followed"] = json!(near.contains(pk));
                        json!({
                            "address": x.address, "title": x.title, "image": x.image, "viewers": x.viewers,
                            "room": x.room, "host": host, "planned": x.planned, "starts": x.starts,
                            "unconfirmed": x.unconfirmed,
                        })
                    })
                    .collect::<Vec<_>>()
            ))
        }
        "stats" => {
            let w = core.my_week(utc_offset).await;
            let best = match w.best.as_deref().and_then(|h| EventId::from_hex(h).ok()) {
                Some(id) => core.event(&id).await.map(|e| json!({ "id": e.id.to_hex(), "text": snippet(&e) })),
                None => None,
            };
            Ok(json!({
                "notes": w.notes, "replies": w.replies, "reactions": w.reactions, "reposts": w.reposts,
                "zaps": w.zaps, "sats": w.sats, "best": best, "days": w.days,
            }))
        }
        "trending" => {
            let t = core.trending(24).await;
            let mut notes = Vec::new();
            let mut authors = Vec::new();
            let mut events = Vec::new();
            for (id, n) in &t.notes {
                if let Ok(id) = EventId::from_hex(id)
                    && let Some(e) = core.event(&id).await
                {
                    authors.push(e.pubkey);
                    events.push((e, *n));
                }
            }
            let who = people(core, &authors).await;
            let trusted = trusted_set(core).await;
            for (e, n) in events {
                let mut card = note_card(&e, &who, &trusted);
                card["count"] = json!(n);
                notes.push(card);
            }
            Ok(json!({ "hashtags": t.hashtags, "notes": notes }))
        }
        "readlater" => {
            let list = core.read_later().await;
            let pks: Vec<PublicKey> = list.iter().map(|e| e.pubkey).collect();
            let who = people(core, &pks).await;
            Ok(json!(list
                .iter()
                .map(|e| {
                    let t = |n: &str| e.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap_or("").to_string();
                    json!({
                        "id": e.id.to_hex(), "title": if t("title").is_empty() { "Untitled article".into() } else { t("title") },
                        "summary": nm_core::decks::clip(&t("summary"), 200), "by": person(&who, &e.pubkey),
                        "minutes": reading_minutes(&e.content),
                    })
                })
                .collect::<Vec<_>>()))
        }
        "searches" => {
            let list = core.saved_searches().await;
            let pks: Vec<PublicKey> = list.iter().filter_map(|s| s.newest.as_ref().map(|e| e.pubkey)).collect();
            let who = people(core, &pks).await;
            Ok(json!(list
                .iter()
                .map(|s| json!({
                    "query": s.query, "column": s.column, "today": s.today,
                    "newest": s.newest.as_ref().map(|e| json!({ "id": e.id.to_hex(), "text": snippet(e), "by": person(&who, &e.pubkey) })),
                }))
                .collect::<Vec<_>>()))
        }
        other => Err(format!("unknown widget: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_follows_a_suggestion() {
        assert_eq!(followed_by(&["Mara", "Silas"], 14), "Followed by Mara, Silas and 12 others");
        assert_eq!(followed_by(&["Mara"], 2), "Followed by Mara and 1 other");
        assert_eq!(followed_by(&["Mara", "Silas"], 2), "Followed by Mara and Silas");
        assert_eq!(followed_by(&[], 3), "Followed by 3 people you follow");
    }
}
