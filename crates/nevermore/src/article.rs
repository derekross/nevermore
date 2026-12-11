//! `Article`: one long-form article (NIP-23) for the reader.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// "<event id>" or "<kind>:<pubkey>:<d>".
        #[qproperty(QString, spec, READ, NOTIFY = changed)]
        /// "", "loading", "ready", "missing".
        #[qproperty(QString, state, READ, NOTIFY = changed)]
        #[qproperty(QString, title, READ, NOTIFY = changed)]
        #[qproperty(QString, summary, READ, NOTIFY = changed)]
        /// Header image (https/http only), or "".
        #[qproperty(QString, image, READ, NOTIFY = changed)]
        #[qproperty(QString, author, READ, NOTIFY = changed)]
        #[qproperty(QString, pubkey, READ, NOTIFY = changed)]
        #[qproperty(QString, picture, READ, NOTIFY = changed)]
        #[qproperty(QString, shape, READ, NOTIFY = changed)]
        /// The article's event id (actions apply to it).
        #[qproperty(QString, event_id, cxx_name = "eventId", READ, NOTIFY = changed)]
        /// Publication time, unix seconds.
        #[qproperty(i64, published, READ, NOTIFY = changed)]
        #[qproperty(i32, minutes, READ, NOTIFY = changed)]
        /// [{type: "html", html} | {type: "image", url, alt}]
        #[qproperty(QString, blocks_json, cxx_name = "blocksJson", READ, NOTIFY = changed)]
        #[qproperty(QString, hashtags_json, cxx_name = "hashtagsJson", READ, NOTIFY = changed)]
        /// Media may load: it's you or someone you follow.
        #[qproperty(bool, trusted, READ, NOTIFY = changed)]
        /// nostr:naddr link for sharing.
        #[qproperty(QString, link, READ, NOTIFY = changed)]
        /// Highlights from you and your network:
        /// [{id, pubkey, name, text, comment, mine, inline}]
        #[qproperty(QString, highlights_json, cxx_name = "highlightsJson", READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        type Article = super::ArticleRust;

        #[qsignal]
        fn changed(self: Pin<&mut Article>);
        #[qinvokable]
        fn load(self: Pin<&mut Article>, spec: &QString);
        /// Highlight a passage (with an optional comment).
        #[qinvokable]
        fn highlight(self: Pin<&mut Article>, text: &QString, comment: &QString);
        #[qsignal]
        fn highlighted(self: Pin<&mut Article>);
    }

    impl cxx_qt::Threading for Article {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::articles::ArticleRef;
use nm_core::nostr_sdk::prelude::*;

use crate::app;

#[derive(Default)]
pub struct ArticleRust {
    spec: QString,
    state: QString,
    title: QString,
    summary: QString,
    image: QString,
    author: QString,
    pubkey: QString,
    picture: QString,
    shape: QString,
    event_id: QString,
    published: i64,
    minutes: i32,
    blocks_json: QString,
    hashtags_json: QString,
    trusted: bool,
    link: QString,
    highlights_json: QString,
    error: QString,
    event: Option<Event>,
}

fn tag(e: &Event, name: &str) -> Option<String> {
    e.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content()).map(str::to_string)
}

fn web(u: Option<String>) -> String {
    u.filter(|u| u.starts_with("https://") || u.starts_with("http://")).unwrap_or_default()
}

impl qobject::Article {
    pub fn load(mut self: Pin<&mut Self>, spec: &QString) {
        let spec = spec.to_string();
        let Some(at) = ArticleRef::parse(&spec) else {
            self.as_mut().rust_mut().state = QString::from("missing");
            self.changed();
            return;
        };
        let Some(core) = app::core() else { return };
        {
            // Loading the same article again (after highlighting) keeps it
            // on screen and where you were.
            let same = self.spec.to_string() == spec && self.state.to_string() == "ready";
            let mut r = self.as_mut().rust_mut();
            r.spec = QString::from(spec.as_str());
            if !same {
                r.state = QString::from("loading");
            }
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let Some(e) = core.article(&at).await else {
                let _ = qt.queue(move |mut this| {
                    this.as_mut().rust_mut().state = QString::from("missing");
                    this.changed();
                });
                return;
            };
            // Names for the author and everyone mentioned. Profiles still
            // on their way: show what we have, then render again as they land.
            let mut people: Vec<PublicKey> = vec![e.pubkey];
            people.extend(e.tags.public_keys().take(100));
            people.extend(
                crate::content::parse_with_emoji(&e.content, &Default::default()).mentions.iter().copied().take(100),
            );
            people.sort();
            people.dedup();
            core.fetch_missing_profiles(people.clone());
            let me = core.account().await;
            let trusted = match me {
                Some(m) if m == e.pubkey => true,
                Some(m) => core.follows(&m).await.contains(&e.pubkey),
                None => false,
            };
            {
                let e = e.clone();
                let _ = qt.queue(move |mut this| this.as_mut().rust_mut().event = Some(e));
            }
            let mut highlights: Option<Vec<nm_core::highlights::Highlight>> = None;
            for attempt in 0..5 {
                let profiles = core.profiles(&people).await;
                let complete = profiles.len() >= people.len();
                let view = build(&e, &profiles, trusted, highlights.as_deref());
                let at = at.clone();
                let _ = qt.queue(move |mut this| {
                    if this.spec.to_string() != at.spec() {
                        return;
                    }
                    apply(this.as_mut(), view);
                    this.changed();
                });
                if highlights.is_none() {
                    // Then the highlights (relays can take a moment), and
                    // the names of who made them.
                    let h = core.highlights(&e).await;
                    let mut who: Vec<PublicKey> =
                        h.iter().filter_map(|h| PublicKey::from_hex(&h.pubkey).ok()).collect();
                    who.sort();
                    who.dedup();
                    core.fetch_missing_profiles(who.clone());
                    people.extend(who);
                    people.sort();
                    people.dedup();
                    highlights = Some(h);
                    continue;
                }
                if complete || attempt == 4 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            }
        });
    }
}

/// Everything the reader shows, computed off the GUI thread.
struct View {
    title: String,
    summary: String,
    image: String,
    author: String,
    pubkey: String,
    picture: String,
    shape: String,
    event_id: String,
    published: i64,
    minutes: i32,
    blocks: String,
    hashtags: String,
    trusted: bool,
    link: String,
    highlights: Option<String>,
}

/// Placeholder colour for highlighted passages (the view swaps in the skin's).
const MARK: &str = "#0b0c0d";

fn build(e: &Event, profiles: &[Event], trusted: bool, highlights: Option<&[nm_core::highlights::Highlight]>) -> View {
    let names: std::collections::HashMap<PublicKey, String> =
        profiles.iter().filter_map(|p| nm_core::display_name(p).map(|n| (p.pubkey, n))).collect();
    let author_profile = profiles.iter().find(|p| p.pubkey == e.pubkey);
    let picture = web(author_profile.and_then(|p| Metadata::from_json(&p.content).ok()).and_then(|m| m.picture));
    let shape = author_profile.and_then(nm_core::avatar_shape).unwrap_or_default();
    let mut blocks = crate::markdown::render(&e.content, |pk| names.get(pk).cloned());
    // Mark highlighted passages where they appear word for word.
    let passages: Vec<String> = highlights.unwrap_or_default().iter().map(|h| h.text.clone()).collect();
    let mut inline = vec![false; passages.len()];
    for b in blocks.iter_mut() {
        if let crate::markdown::Block::Html { html } = b {
            for i in nm_core::highlights::mark_passages(html, &passages, MARK) {
                inline[i] = true;
            }
        }
    }
    let highlights = highlights.map(|hs| {
        let list: Vec<serde_json::Value> = hs
            .iter()
            .zip(&inline)
            .map(|(h, shown)| {
                let name = PublicKey::from_hex(&h.pubkey)
                    .ok()
                    .map(|pk| names.get(&pk).cloned().unwrap_or_else(|| crate::rows::short_npub(&pk)))
                    .unwrap_or_default();
                serde_json::json!({
                    "id": h.id, "pubkey": h.pubkey, "name": name, "text": h.text,
                    "comment": h.comment, "mine": h.mine, "inline": shown,
                })
            })
            .collect();
        serde_json::to_string(&list).unwrap_or_default()
    });
    let hashtags: Vec<String> = e.tags.hashtags().take(12).map(str::to_string).collect();
    let link = Coordinate::new(e.kind, e.pubkey)
        .identifier(tag(e, "d").unwrap_or_default())
        .to_bech32()
        .map(|n| format!("nostr:{n}"))
        .unwrap_or_default();
    View {
        title: tag(e, "title").unwrap_or_else(|| "Untitled article".into()),
        summary: tag(e, "summary").unwrap_or_default(),
        image: web(tag(e, "image")),
        author: names.get(&e.pubkey).cloned().unwrap_or_else(|| crate::rows::short_npub(&e.pubkey)),
        pubkey: e.pubkey.to_hex(),
        picture,
        shape,
        event_id: e.id.to_hex(),
        published: tag(e, "published_at").and_then(|s| s.parse::<i64>().ok()).unwrap_or(e.created_at.as_secs() as i64),
        minutes: crate::markdown::reading_minutes(&e.content) as i32,
        blocks: serde_json::to_string(&blocks).unwrap_or_default(),
        hashtags: serde_json::to_string(&hashtags).unwrap_or_default(),
        trusted,
        link,
        highlights,
    }
}

fn apply(mut this: Pin<&mut qobject::Article>, v: View) {
    let mut r = this.as_mut().rust_mut();
    r.title = QString::from(v.title.as_str());
    r.summary = QString::from(v.summary.as_str());
    r.image = QString::from(v.image.as_str());
    r.author = QString::from(v.author.as_str());
    r.pubkey = QString::from(v.pubkey.as_str());
    r.picture = QString::from(v.picture.as_str());
    r.shape = QString::from(v.shape.as_str());
    r.event_id = QString::from(v.event_id.as_str());
    r.published = v.published;
    r.minutes = v.minutes;
    r.blocks_json = QString::from(v.blocks.as_str());
    r.hashtags_json = QString::from(v.hashtags.as_str());
    r.trusted = v.trusted;
    r.link = QString::from(v.link.as_str());
    if let Some(h) = v.highlights {
        r.highlights_json = QString::from(h.as_str());
    }
    r.state = QString::from("ready");
}

impl qobject::Article {
    pub fn highlight(mut self: Pin<&mut Self>, text: &QString, comment: &QString) {
        let (Some(core), Some(e)) = (app::core(), self.event.clone()) else { return };
        let (text, comment) = (text.to_string(), comment.to_string());
        self.as_mut().rust_mut().error = QString::default();
        let spec = self.spec.clone();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.highlight(&e, &text, &comment).await;
            let _ = qt.queue(move |mut this| match result {
                Ok(_) => {
                    this.as_mut().highlighted();
                    // Show it: load again (the store has it now).
                    this.load(&spec);
                }
                Err(err) => {
                    this.as_mut().rust_mut().error = QString::from(err.to_string().as_str());
                    this.changed();
                }
            });
        });
    }
}
