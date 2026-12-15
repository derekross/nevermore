//! `Widget`: one widget column's data (people to follow, live now, your
//! week, trending, read later, summary).

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, kind, READ, NOTIFY = changed)]
        /// The widget's data, shaped by kind.
        #[qproperty(QString, data_json, cxx_name = "dataJson", READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        type Widget = super::WidgetRust;

        #[qsignal]
        fn changed(self: Pin<&mut Widget>);
        #[qinvokable]
        fn load(self: Pin<&mut Widget>, kind: &QString);
        /// Fetch again; for the summary, ask the assistant for a new one.
        #[qinvokable]
        fn refresh(self: Pin<&mut Widget>);
        /// People to follow: close someone; they're never suggested again.
        #[qinvokable]
        fn dismiss(self: Pin<&mut Widget>, pubkey_hex: &QString);
    }

    impl cxx_qt::Threading for Widget {}
    impl cxx_qt::Initialize for Widget {}
}

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::Core;
use nm_core::nostr_sdk::prelude::*;
use serde_json::{Value, json};

use crate::app;

#[derive(Default)]
pub struct WidgetRust {
    kind: QString,
    data_json: QString,
    busy: bool,
    error: QString,
}

const SUMMARY_QUESTION: &str = "Summarize what happened among the people I follow in the last 12 hours, for a \
quick morning read: the main topics and conversations, anything notable or surprising, and the two or three \
notes most worth reading. Use recent_from_follows. Link to a note by writing its `link` field exactly as given \
(nostr:nevent1…), never a hex id. Keep it under 200 words, as a few short paragraphs or bullets. Don't \
propose any actions.";

/// Who people are: name, picture, shape.
pub(crate) async fn people(core: &Arc<Core>, pks: &[PublicKey]) -> HashMap<PublicKey, (String, String, String)> {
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

fn person(who: &HashMap<PublicKey, (String, String, String)>, pk: &PublicKey) -> Value {
    let w = who.get(pk).cloned().unwrap_or_default();
    let name = if w.0.is_empty() { crate::rows::short_npub(pk) } else { w.0 };
    json!({ "pubkey": pk.to_hex(), "name": name, "picture": w.1, "shape": w.2 })
}

fn snippet(e: &Event) -> String {
    let t: String = e.content.split_whitespace().collect::<Vec<_>>().join(" ");
    nm_core::decks::clip(&t, 160)
}

/// You and the people you follow: their media and link previews load by
/// themselves, as in the columns.
pub(crate) async fn trusted_set(core: &Arc<Core>) -> std::collections::HashSet<PublicKey> {
    let mut trusted = std::collections::HashSet::new();
    if let Some(me) = core.account().await {
        trusted.extend(core.follows(&me).await);
        trusted.insert(me);
    }
    trusted
}

/// A note as the widgets draw it: author, plain text, first link, media.
pub(crate) fn note_card(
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
        "link": crate::content::links(&c).into_iter().next().unwrap_or_default(),
        "trusted": trusted.contains(&e.pubkey),
    })
}

/// The summary's `nostr:` note references: each becomes a link named for its
/// author ("Mara's note"), and the notes come back to show as cards.
async fn summary_notes(core: &Arc<Core>, answer: &str) -> (String, Vec<Value>) {
    let answer = &hex_to_references(core, answer).await;
    let refs = crate::content::parse_with_emoji(answer, &Default::default()).quotes;
    if refs.is_empty() {
        return (answer.to_string(), Vec::new());
    }
    let ids: Vec<EventId> = refs.iter().map(|(id, _)| *id).take(6).collect();
    let hints: Vec<RelayUrl> = refs.iter().flat_map(|(_, h)| h.iter().cloned()).collect();
    let mut events = core.fetch_by_ids(&ids, &hints).await;
    // In the order the summary mentions them.
    events.sort_by_key(|e| ids.iter().position(|id| *id == e.id));
    let authors: Vec<PublicKey> = events.iter().map(|e| e.pubkey).collect();
    let who = people(core, &authors).await;
    let trusted = trusted_set(core).await;
    let text = link_references(answer, |id| {
        events
            .iter()
            .find(|e| e.id == *id)
            .map(|e| format!("{}'s note", person(&who, &e.pubkey)["name"].as_str().unwrap_or("A")))
    });
    (text, events.iter().map(|e| note_card(e, &who, &trusted)).collect())
}

/// 64-character hex ids in the summary (an assistant that didn't link
/// properly) that are notes we can find become `nostr:nevent1…`; a stray
/// pubkey or anything unknown stays as written.
pub(crate) async fn hex_to_references(core: &Arc<Core>, md: &str) -> String {
    let tokens = hex_tokens(md);
    if tokens.is_empty() {
        return md.to_string();
    }
    let ids: Vec<EventId> = tokens.iter().filter_map(|t| EventId::from_hex(t).ok()).take(8).collect();
    let found = core.fetch_by_ids(&ids, &[]).await;
    let mut out = md.to_string();
    for e in &found {
        let hex = e.id.to_hex();
        let nevent = Nip19Event::new(e.id).author(e.pubkey).kind(e.kind).to_bech32().unwrap_or_default();
        if nevent.is_empty() {
            continue;
        }
        let link = format!("nostr:{nevent}");
        out = out.replace(&format!("`{hex}`"), &link).replace(&hex, &link);
    }
    out
}

/// Runs of exactly 64 hex digits, standing alone.
fn hex_tokens(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = md.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_hexdigit() && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
            let start = i;
            while i < b.len() && b[i].is_ascii_hexdigit() {
                i += 1;
            }
            if i - start == 64 && (i == b.len() || !b[i].is_ascii_alphanumeric()) {
                out.push(md[start..i].to_lowercase());
            }
        } else {
            i += 1;
        }
    }
    out.dedup();
    out
}

/// Bare `nostr:note1…`/`nostr:nevent1…` in markdown become `[label](nostr:…)`
/// links (ones already inside a link are left alone).
fn link_references(md: &str, label: impl Fn(&EventId) -> Option<String>) -> String {
    let mut out = String::with_capacity(md.len());
    let mut rest = md;
    while let Some(i) = rest.find("nostr:") {
        let (before, from) = rest.split_at(i);
        out.push_str(before);
        let end = from.find(|c: char| !c.is_ascii_alphanumeric() && c != ':').unwrap_or(from.len());
        let token = &from[..end];
        let in_link = out.ends_with("](") || out.ends_with('<');
        let id = Nip21::parse(token).ok().and_then(|n| match n {
            Nip21::EventId(id) => Some(id),
            Nip21::Event(ev) => Some(ev.event_id),
            _ => None,
        });
        match (in_link, id.and_then(|id| label(&id))) {
            (false, Some(l)) => out.push_str(&format!("[{}]({token})", l.replace(['[', ']'], ""))),
            _ => out.push_str(token),
        }
        rest = &from[end..];
    }
    out.push_str(rest);
    out
}

async fn compute(core: &Arc<Core>, kind: &str, fresh: bool) -> Result<Value, String> {
    match kind {
        "people" => {
            let s = core.suggest_people(12).await;
            let pks: Vec<PublicKey> = s.iter().filter_map(|x| PublicKey::from_hex(&x.pubkey).ok()).collect();
            let who = people(core, &pks).await;
            Ok(json!(
                s.iter()
                    .zip(&pks)
                    .map(|(x, pk)| {
                        let mut p = person(&who, pk);
                        p["followed_by"] = json!(x.followed_by);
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
            let w = core.my_week(cxx_qt_lib::QDateTime::current_date_time().offset_from_utc() as i64).await;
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
                        "minutes": crate::markdown::reading_minutes(&e.content),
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
        "summary" => {
            // Kept until you ask for a new one (asking uses your assistant).
            let me = core.account().await.map(|m| m.to_hex()).unwrap_or_default();
            let scope = format!("widgets:{me}");
            if !fresh
                && let Ok(Some(cached)) = core.store().get_value(&scope, "summary").await
                && let Ok(v) = serde_json::from_str::<Value>(&cached)
            {
                return Ok(v);
            }
            if !fresh {
                return Ok(json!({ "html": "", "at": 0 }));
            }
            let answer = crate::assistant::ask(core, SUMMARY_QUESTION).await.map_err(|e| e.to_string())?;
            let (answer, notes) = summary_notes(core, &answer).await;
            let html: String = crate::markdown::render(&answer, |_| None)
                .into_iter()
                .map(|b| match b {
                    crate::markdown::Block::Html { html } => html,
                    crate::markdown::Block::Image { url, .. } => crate::content::escape(&url),
                })
                .collect();
            let v = json!({ "html": html, "notes": notes, "at": Timestamp::now().as_secs() });
            let _ = core.store().set_value(&scope, "summary", &v.to_string()).await;
            Ok(v)
        }
        other => Err(format!("unknown widget: {other}")),
    }
}

impl cxx_qt::Initialize for qobject::Widget {
    /// People to follow come from the web of trust, which fills in after
    /// start: show them again when it does.
    fn initialize(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut events = core.subscribe();
            loop {
                // Falling behind (a burst of events) skips some; it must not end
                // the listening for good.
                let ev = match events.recv().await {
                    Ok(ev) => ev,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                };
                if matches!(ev, nm_core::CoreEvent::TrustUpdated) {
                    let ok = qt.queue(|this| {
                        if this.kind.to_string() == "people" && !this.busy {
                            this.run(false);
                        }
                    });
                    if ok.is_err() {
                        break;
                    }
                }
            }
        });
    }
}

impl qobject::Widget {
    fn run(mut self: Pin<&mut Self>, fresh: bool) {
        let Some(core) = app::core() else { return };
        let kind = self.kind.to_string();
        {
            let mut r = self.as_mut().rust_mut();
            r.busy = true;
            r.error = QString::default();
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            // Names may still be arriving: render again a few times while
            // anyone is shown by key.
            let waits: &[u64] = if kind == "summary" { &[0] } else { &[0, 3, 8, 15] };
            for (round, wait) in waits.iter().enumerate() {
                tokio::time::sleep(std::time::Duration::from_secs(*wait)).await;
                let result = compute(&core, &kind, fresh && round == 0).await;
                let unnamed = result.as_ref().is_ok_and(|v| v.to_string().contains("\"name\":\"npub1"));
                let k = kind.clone();
                let _ = qt.queue(move |mut this| {
                    if this.kind.to_string() != k {
                        return;
                    }
                    let mut r = this.as_mut().rust_mut();
                    r.busy = false;
                    match result {
                        Ok(v) => r.data_json = QString::from(v.to_string().as_str()),
                        Err(e) => r.error = QString::from(e.as_str()),
                    }
                    this.changed();
                });
                if !unnamed {
                    break;
                }
            }
        });
    }

    pub fn load(mut self: Pin<&mut Self>, kind: &QString) {
        self.as_mut().rust_mut().kind = kind.clone();
        self.run(false);
    }

    pub fn refresh(self: Pin<&mut Self>) {
        self.run(true);
    }

    pub fn dismiss(mut self: Pin<&mut Self>, pubkey_hex: &QString) {
        let hex = pubkey_hex.to_string();
        let Ok(pk) = PublicKey::from_hex(&hex) else { return };
        // Gone from the list at once; the saved list keeps it gone.
        if let Ok(Value::Array(mut rows)) = serde_json::from_str::<Value>(&self.data_json.to_string()) {
            rows.retain(|r| r["pubkey"].as_str() != Some(hex.as_str()));
            self.as_mut().rust_mut().data_json = QString::from(&Value::Array(rows).to_string());
            self.as_mut().changed();
        }
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            if let Err(e) = core.hide_suggestion(pk).await {
                let msg = QString::from(&format!("Couldn't save that: {e}"));
                let _ = qt.queue(move |mut this| {
                    this.as_mut().rust_mut().error = msg;
                    this.as_mut().changed();
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_note_references_become_named_links() {
        let id = EventId::from_byte_array([7; 32]);
        let nevent = Nip19Event::new(id).to_bech32().unwrap();
        let md = format!("- worth it: nostr:{nevent}.\n- linked: [this](nostr:{nevent})\n- unknown: nostr:note1zzz");
        let out = link_references(&md, |i| (*i == id).then(|| "Mara's note".to_string()));
        assert!(out.contains(&format!("worth it: [Mara's note](nostr:{nevent}).")), "{out}");
        assert!(out.contains(&format!("[this](nostr:{nevent})")), "a link stays as it was: {out}");
        assert!(out.contains("unknown: nostr:note1zzz"), "{out}");
    }

    #[test]
    fn finds_standalone_hex_ids() {
        let id = "dd65987e2cacb55dba41d69edc7ab3f37455a6ed32bd158b693171b34ffa4db7";
        let md = format!("1. Rusty: `{id}`\n2. longer: {id}ab\n3. in a word x{id}");
        assert_eq!(hex_tokens(&md), vec![id.to_string()]);
    }
}
