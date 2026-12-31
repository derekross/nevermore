//! The web-of-trust picture as JSON, the same for every app: who is drawn
//! and where ([`nm_core::constellation`]), with names and pictures.

use std::sync::Arc;

use nm_core::Core;
use nm_core::constellation::Ring;
use nm_core::nostr_sdk::prelude::*;
use serde_json::{Value, json};

use crate::widgets::{people, person};

/// Names listed for one person ("followed by …"); the count is of everyone.
const NAMED: usize = 5;

fn number(ring: Ring) -> u8 {
    match ring {
        Ring::Follow => 1,
        Ring::FollowOfFollow => 2,
        Ring::Further => 3,
    }
}

/// {ready, me, rings: [n, n, n], flagged, rankedAt, stars: [{pubkey, name,
/// picture, shape, trusted, ring, score (-1: none), followedBy, flagged, x, y,
/// z, glow}]}. `include`: someone to draw whatever else is drawn.
pub async fn sky(core: &Arc<Core>, include: Option<PublicKey>) -> Value {
    let (Some(me), Some(sky)) = (core.account().await, core.constellation(include).await) else {
        return json!({ "ready": false, "stars": [] });
    };
    let mut who: Vec<PublicKey> = sky.stars.iter().map(|s| s.pubkey).collect();
    who.push(me);
    let who = people(core, &who).await;
    let trusted = core.media_trusted().await;
    let stars: Vec<Value> = sky
        .stars
        .iter()
        .map(|s| {
            let mut v = person(&who, &s.pubkey);
            v["trusted"] = json!(trusted.contains(&s.pubkey));
            v["ring"] = json!(number(s.ring));
            v["score"] = json!(s.score.map_or(-1, i32::from));
            v["followedBy"] = json!(s.followed_by);
            v["flagged"] = json!(s.flagged);
            v["x"] = json!(s.at[0]);
            v["y"] = json!(s.at[1]);
            v["z"] = json!(s.at[2]);
            v["glow"] = json!(s.glow);
            v
        })
        .collect();
    json!({
        "ready": true,
        "me": person(&who, &me),
        "rings": [sky.follows, sky.follows_of_follows, sky.further],
        "flagged": sky.flagged,
        "rankedAt": sky.ranked_at,
        "stars": stars,
    })
}

/// One person: {pubkey, ring (0: not in your web), score, muted, flaggedBy,
/// followers: [every pubkey you follow who follows them], names: [a few of
/// those]}.
pub async fn standing(core: &Arc<Core>, pk: &PublicKey) -> Result<Value, String> {
    let s = core.standing(pk).await.map_err(|e| e.to_string())?;
    let first = &s.followed_by[..s.followed_by.len().min(NAMED)];
    let who = people(core, first).await;
    let names: Vec<Value> = first.iter().map(|p| person(&who, p)["name"].clone()).collect();
    Ok(json!({
        "pubkey": pk.to_hex(),
        "ring": s.ring.map_or(0, number),
        "score": s.score.map_or(-1, i32::from),
        "muted": s.muted,
        "flaggedBy": s.flagged_by,
        "followers": s.followed_by.iter().map(PublicKey::to_hex).collect::<Vec<_>>(),
        "names": names,
    }))
}

/// What the last refresh changed, or null: {before, now (unix seconds),
/// joined, left, moved (how many), lists: [[person], [person], [person]] in
/// that order}. A person is {pubkey, name, picture, shape, trusted, score,
/// was} (-1: not ranked).
pub async fn changes(core: &Arc<Core>) -> Value {
    let Some(c) = core.web_changes().await else { return Value::Null };
    let joined = c.newcomers.iter().map(|(p, r)| (*p, -1, i32::from(*r)));
    let left = c.gone.iter().map(|(p, r)| (*p, i32::from(*r), -1));
    let moved = c.movers.iter().map(|(p, old, new)| (*p, i32::from(*old), i32::from(*new)));
    let lists: [Vec<_>; 3] = [joined.collect(), left.collect(), moved.collect()];
    let who: Vec<PublicKey> = lists.iter().flatten().map(|(p, ..)| *p).collect();
    let who = people(core, &who).await;
    let trusted = core.media_trusted().await;
    let lists = lists.map(|l| {
        l.into_iter()
            .map(|(p, was, score)| {
                let mut v = person(&who, &p);
                v["trusted"] = json!(trusted.contains(&p));
                v["score"] = json!(score);
                v["was"] = json!(was);
                v
            })
            .collect::<Vec<_>>()
    });
    json!({ "before": c.before, "now": c.now, "joined": c.joined, "left": c.left, "moved": c.moved, "lists": lists })
}

/// People in your web with a name like this: [{pubkey, name}].
pub async fn find(core: &Arc<Core>, name: &str) -> Value {
    let found = core.find_in_web(name, 6).await;
    found.iter().map(|c| json!({ "pubkey": c.pubkey.to_hex(), "name": c.name, "nip05": c.nip05 })).collect()
}
