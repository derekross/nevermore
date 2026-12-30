//! Decks and columns, per account, kept in the encrypted database; sharing
//! a column as a public kind 30777 event and importing one (or a plain
//! NIP-A7 spell) back.
//!
//! Shared column event (draft, companion to NIP-A7 "spells"):
//! ```text
//! kind 30777 (addressable)
//! content: JSON {"sources": [<source>, …], "filters": {…}, "sort": "recent",
//!   "similar_to": {…}, "rule": "…", "display": {"compact": bool}}
//!   a source is the tag list of a kind 777 spell (cmd, k, authors, tag,
//!   search, relays, since, limit, variable), so a spells client can run it
//!   unchanged, or {"dvm": <hex>, "kinds": […]} for a NIP-90 discovery
//!   service. Languages go out as ISO 639-1 (NIP-32).
//! tags: d, title, summary (description), alt, k (each kind, for discovery),
//!   t (topics), client
//! ```
//! Nothing private is shared: "people I follow" goes out as `$contacts`,
//! resolved by whoever uses the column (with its `variable` definition, so
//! clients of either spells proposal can run it). The format is the draft
//! NIP-A8 (~/Projects/nips, branch nip-a8-columns).

use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::feedspec::{AiFilter, FeedSpec, KIND_COLUMN, KIND_SPELL, PostFilters, Query, Replies, Sort, Variable};
use crate::{Core, CoreError, FeedKind};

/// Where an imported column came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    /// `30777:<pubkey>:<d>` for a shared column, or a spell's event id.
    pub address: String,
    pub author: String,
    /// The version (created_at) we copied.
    pub version: u64,
    /// Follow the author's later versions.
    pub keep_in_sync: bool,
    /// Relays a later version reads from that the copy you have doesn't:
    /// that version waits for your say-so (a relay you connect to sees
    /// your address and what you ask it for).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    /// A built-in feed ("notes", "notifications", …), when `spec` is empty.
    #[serde(default)]
    pub feed: String,
    #[serde(default)]
    pub spec: Option<FeedSpec>,
    /// `d` of our shared copy, once shared.
    #[serde(default)]
    pub shared: Option<String>,
    #[serde(default)]
    pub origin: Option<Origin>,
    /// Shown as another of your accounts (hex pubkey); None = the active one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl Column {
    pub fn builtin(feed: &str, title: &str, subtitle: &str) -> Self {
        Self {
            id: new_id(),
            title: title.into(),
            subtitle: subtitle.into(),
            feed: feed.into(),
            spec: None,
            shared: None,
            origin: None,
            account: None,
        }
    }

    pub fn custom(spec: FeedSpec) -> Self {
        Self {
            id: new_id(),
            title: spec.title.clone(),
            subtitle: spec.description.clone(),
            feed: String::new(),
            spec: Some(spec),
            shared: None,
            origin: None,
            account: None,
        }
    }

    /// What a timeline opens: a built-in name or `spec:<json>`.
    pub fn feed_key(&self) -> String {
        let base = match &self.spec {
            Some(spec) => format!("spec:{}", spec.to_json()),
            None => self.feed.clone(),
        };
        match &self.account {
            Some(pk) if crate::FeedKind::parse(&base).is_some_and(|k| k.pinnable()) => format!("as:{pk}|{base}"),
            _ => base,
        }
    }

    /// The column as a spec (built-ins have equivalents), for editing and
    /// sharing. `None` for columns that are about you only (bookmarks).
    pub fn as_spec(&self) -> Option<FeedSpec> {
        let mut spec = match &self.spec {
            Some(s) => s.clone(),
            None => builtin_spec(&self.feed)?,
        };
        // The column's own name and description are what you see; they win.
        if !self.title.trim().is_empty() {
            spec.title = self.title.clone();
        }
        if !self.subtitle.trim().is_empty() {
            spec.description = self.subtitle.clone();
        }
        Some(spec)
    }
}

/// Built-in columns as specs.
pub fn builtin_spec(feed: &str) -> Option<FeedSpec> {
    use crate::feedspec::presets;
    let q = |kinds: &[u16], authors: &[&str]| Query {
        kinds: kinds.to_vec(),
        authors: authors.iter().map(|a| a.to_string()).collect(),
        ..Default::default()
    };
    Some(match FeedKind::parse(feed)? {
        FeedKind::Following => presets::notes(),
        FeedKind::Conversations => FeedSpec {
            title: "Conversations".into(),
            description: "Replies from people you follow".into(),
            sources: vec![q(&[1, 1111], &["$contacts"])],
            filters: PostFilters { replies: Replies::Only, ..Default::default() },
            ..Default::default()
        },
        FeedKind::Articles => FeedSpec {
            title: "Articles".into(),
            description: "Long-form from people you follow".into(),
            sources: vec![q(&[30023], &["$contacts", "$me"])],
            ..Default::default()
        },
        FeedKind::Notifications => {
            let mut query = q(&[1, 1111, 6, 7, 9735], &[]);
            query.tags.insert("p".into(), vec!["$me".into()]);
            FeedSpec {
                title: "Notifications".into(),
                description: "Replies, reactions and zaps for you".into(),
                sources: vec![query],
                filters: PostFilters { min_rank: 5, ..Default::default() },
                ..Default::default()
            }
        }
        FeedKind::Hashtag(t) => presets::hashtag(&t),
        FeedKind::Search(s) => FeedSpec {
            title: format!("Search: {s}"),
            sources: vec![Query { kinds: vec![1, 30023], search: Some(s), ..Default::default() }],
            filters: PostFilters { min_rank: 5, ..Default::default() },
            ..Default::default()
        },
        FeedKind::Spec(s) => *s,
        FeedKind::Bookmarks | FeedKind::Profile(_) | FeedKind::Thread(_) => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    pub id: String,
    pub name: String,
    /// What stands for it (see [`crate::deck_icons`]); empty = automatic.
    /// Kept as it came, even if this version doesn't know the icon.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decks {
    pub active: usize,
    pub decks: Vec<Deck>,
}

impl Default for Decks {
    fn default() -> Self {
        Self {
            active: 0,
            decks: vec![Deck {
                id: new_id(),
                name: "Home".into(),
                icon: String::new(),
                columns: vec![
                    Column::builtin("notes", "Notes", "New posts from people you follow"),
                    Column::builtin("conversations", "Conversations", "Replies from people you follow"),
                    Column::builtin("notifications", "Notifications", "Replies, zaps and follows"),
                    Column::builtin("articles", "Articles", "Long-form from people you follow"),
                ],
            }],
        }
    }
}

impl Decks {
    pub fn column_mut(&mut self, id: &str) -> Option<&mut Column> {
        self.decks.iter_mut().flat_map(|d| d.columns.iter_mut()).find(|c| c.id == id)
    }
    pub fn column(&self, id: &str) -> Option<&Column> {
        self.decks.iter().flat_map(|d| d.columns.iter()).find(|c| c.id == id)
    }
    fn sanitize(mut self) -> Self {
        self.decks.retain(|d| !d.name.trim().is_empty());
        if self.decks.is_empty() {
            return Self::default();
        }
        self.active = self.active.min(self.decks.len() - 1);
        self
    }
}

pub fn new_id() -> String {
    let bytes: [u8; 8] = rand_bytes();
    hex::encode(bytes)
}

fn rand_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    // Keys::generate uses the OS RNG; take bytes from a fresh secret.
    let k = Keys::generate();
    out.copy_from_slice(&k.secret_key().as_secret_bytes()[..N]);
    out
}

// ---------------------------------------------------------------- spells

/// A query as NIP-A7 spell tags (with "Spells 2" `variable` tags).
pub fn spell_tags(q: &Query, vars: &[Variable]) -> Vec<Vec<String>> {
    let mut t: Vec<Vec<String>> = vec![vec!["cmd".into(), "REQ".into()]];
    for k in &q.kinds {
        t.push(vec!["k".into(), k.to_string()]);
    }
    if !q.authors.is_empty() {
        t.push(std::iter::once("authors".to_string()).chain(q.authors.iter().cloned()).collect());
    }
    for (letter, values) in &q.tags {
        t.push(["tag".to_string(), letter.clone()].into_iter().chain(values.iter().cloned()).collect());
    }
    if let Some(s) = &q.search {
        t.push(vec!["search".into(), s.clone()]);
    }
    if !q.relays.is_empty() {
        t.push(std::iter::once("relays".to_string()).chain(q.relays.iter().cloned()).collect());
    }
    if let Some(s) = &q.since {
        t.push(vec!["since".into(), s.clone()]);
    }
    if let Some(l) = q.limit {
        t.push(vec!["limit".into(), l.to_string()]);
    }
    let used = q.variables();
    // `$contacts` is built in for Spells 1 clients; Spells 2 clients need
    // its definition, which Spells 1 clients ignore.
    let mut all_used: Vec<String> = used.clone();
    for v in vars.iter().filter(|v| used.contains(&v.name)) {
        all_used.extend(v.filter.variables());
    }
    if all_used.iter().any(|v| v == "$contacts") && !vars.iter().any(|v| v.name == "$contacts") {
        t.push(["variable", "$contacts", "p", "kinds:3", "authors:$me"].map(String::from).to_vec());
    }
    for v in vars.iter().filter(|v| used.contains(&v.name)) {
        let mut tag = vec!["variable".to_string(), v.name.clone(), v.extract.clone()];
        tag.extend(v.filter.kinds.iter().map(|k| format!("kinds:{k}")));
        tag.extend(v.filter.authors.iter().map(|a| format!("authors:{a}")));
        for (letter, values) in &v.filter.tags {
            tag.extend(values.iter().map(|x| format!("#{letter}:{x}")));
        }
        if let Some(l) = v.filter.limit {
            tag.push(format!("limit:{l}"));
        }
        t.push(tag);
    }
    t
}

/// Variables Nevermore knows by itself, whatever a spell defines.
fn built_in(name: &str) -> bool {
    matches!(name, "$me" | "$contacts" | crate::beyond::VARIABLE) || crate::published::of_variable(name).is_some()
}

/// Limits on what an imported column may ask for.
const MAX_SOURCES: usize = 8;
const MAX_VALUES: usize = 5_000;

/// Read spell tags back (unknown tags ignored). Variables `$me`, `$contacts`
/// and `$trustr` are built in; others must be defined by `variable` tags.
pub fn parse_spell_tags(tags: &[Vec<String>]) -> Result<(Query, Vec<Variable>), String> {
    let mut q = Query::default();
    let mut vars = Vec::new();
    for t in tags {
        let Some(name) = t.first() else { continue };
        let rest: Vec<String> = t.iter().skip(1).take(MAX_VALUES).cloned().collect();
        match name.as_str() {
            "cmd" if rest.first().is_some_and(|c| c != "REQ") => return Err("only REQ spells can be columns".into()),
            "k" => q.kinds.extend(rest.first().and_then(|k| k.parse::<u16>().ok())),
            "authors" => q.authors.extend(rest),
            "tag" if rest.len() >= 2 && rest[0].chars().count() == 1 => {
                q.tags.entry(rest[0].clone()).or_default().extend(rest[1..].iter().cloned());
            }
            "search" => q.search = rest.first().cloned(),
            "relays" => q.relays.extend(rest),
            "since" => q.since = rest.first().cloned(),
            "limit" => q.limit = rest.first().and_then(|l| l.parse().ok()),
            "variable" if rest.len() >= 3 && built_in(&rest[0]) => {}
            "variable" if rest.len() >= 3 && rest[0].starts_with('$') => {
                let mut filter = Query::default();
                for field in &rest[2..] {
                    let Some((k, v)) = field.split_once(':') else { continue };
                    match k {
                        "kinds" => filter.kinds.extend(v.parse::<u16>().ok()),
                        "authors" => filter.authors.push(v.into()),
                        "limit" => filter.limit = v.parse().ok(),
                        _ if k.starts_with('#') && k.chars().count() == 2 => {
                            filter.tags.entry(k[1..].to_string()).or_default().push(v.into())
                        }
                        _ => {}
                    }
                }
                vars.push(Variable { name: rest[0].clone(), extract: rest[1].clone(), filter });
            }
            _ => {}
        }
    }
    // Relays a column asks you to connect to: secure websockets only.
    if let Some(bad) = q.relays.iter().find(|r| !r.starts_with("wss://") || RelayUrl::parse(r).is_err()) {
        return Err(format!("unsupported relay address {bad}"));
    }
    let defined: Vec<&str> = vars.iter().map(|v| v.name.as_str()).collect();
    for v in q.variables().iter().chain(vars.iter().flat_map(|v| v.filter.variables()).collect::<Vec<_>>().iter()) {
        if !built_in(v) && !defined.contains(&v.as_str()) {
            return Err(format!("uses {v}, which isn't defined"));
        }
    }
    if q.kinds.is_empty() && q.authors.is_empty() && q.tags.is_empty() && q.search.is_none() {
        return Err("this query has no filter".into());
    }
    Ok((q, vars))
}

/// A shared column's content (draft NIP-A8).
#[derive(Serialize, Deserialize)]
struct SharedBody {
    sources: Vec<serde_json::Value>,
    #[serde(default)]
    filters: WireFilters,
    #[serde(default)]
    sort: Sort,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    similar_to: Option<AiFilter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rule: Option<String>,
    #[serde(default)]
    display: Display,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Display {
    compact: bool,
}

/// Post-filters as a shared column writes them.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct WireFilters {
    replies: Replies,
    media_only: bool,
    include_words: Vec<String>,
    exclude_words: Vec<String>,
    /// ISO 639-1 (two letters), as in NIP-32.
    languages: Vec<String>,
    /// "show" (behind the warning) or "hide".
    content_warnings: String,
    min_pow: u8,
    min_zap_sats: u64,
    min_rank: u8,
    hide_compromised: bool,
}

impl From<&PostFilters> for WireFilters {
    fn from(f: &PostFilters) -> Self {
        Self {
            replies: f.replies,
            media_only: f.media_only,
            include_words: f.include_words.clone(),
            exclude_words: f.exclude_words.clone(),
            languages: f.languages.iter().filter_map(|l| crate::feedspec::iso639_1(l)).map(String::from).collect(),
            content_warnings: if f.hide_warned { "hide" } else { "show" }.into(),
            min_pow: f.min_pow,
            min_zap_sats: f.min_zap_sats,
            min_rank: f.min_rank,
            hide_compromised: f.hide_compromised,
        }
    }
}

impl From<WireFilters> for PostFilters {
    fn from(w: WireFilters) -> Self {
        Self {
            replies: w.replies,
            media_only: w.media_only,
            include_words: w.include_words,
            exclude_words: w.exclude_words,
            languages: w.languages.iter().filter_map(|l| crate::feedspec::iso639_3(l)).map(String::from).collect(),
            hide_warned: w.content_warnings == "hide",
            min_pow: w.min_pow.min(40),
            min_zap_sats: w.min_zap_sats,
            min_rank: w.min_rank.min(100),
            hide_compromised: w.hide_compromised,
        }
    }
}

/// One source as a shared column writes it: spell tags, or a discovery
/// service.
fn source_json(q: &Query, vars: &[Variable]) -> serde_json::Value {
    match &q.dvm {
        Some(pk) if q.kinds.is_empty() => serde_json::json!({ "dvm": pk }),
        Some(pk) => serde_json::json!({ "dvm": pk, "kinds": q.kinds }),
        None => serde_json::json!(spell_tags(q, vars)),
    }
}

/// Read one shared source back.
fn parse_source(v: &serde_json::Value) -> Result<(Query, Vec<Variable>), String> {
    if let Some(dvm) = v.get("dvm") {
        let pk = dvm
            .as_str()
            .filter(|d| PublicKey::from_hex(d).is_ok())
            .ok_or("a discovery service source needs its hex pubkey")?;
        let kinds = v
            .get("kinds")
            .and_then(|k| k.as_array())
            .map(|a| a.iter().filter_map(|k| k.as_u64()).filter_map(|k| u16::try_from(k).ok()).collect())
            .unwrap_or_default();
        return Ok((Query { dvm: Some(pk.to_string()), kinds, ..Default::default() }, Vec::new()));
    }
    let tags: Vec<Vec<String>> = serde_json::from_value(v.clone()).map_err(|_| "a source can't be read".to_string())?;
    parse_spell_tags(&tags)
}

/// The unsigned shared-column event for a spec.
pub fn column_event(spec: &FeedSpec, d: &str) -> EventBuilder {
    let body = SharedBody {
        sources: spec.sources.iter().map(|q| source_json(q, &spec.variables)).collect(),
        filters: WireFilters::from(&spec.filters),
        sort: spec.sort,
        similar_to: spec.ai.clone(),
        rule: spec.rule.clone(),
        display: Display { compact: spec.compact },
    };
    let mut b = EventBuilder::new(Kind::from(KIND_COLUMN), serde_json::to_string(&body).expect("serializes"))
        .tag(Tag::identifier(d))
        .tag(Tag::parse(["title", spec.title.as_str()]).expect("tag"))
        .tag(Tag::parse(["alt", &format!("Nostr column: {}", spec.title)]).expect("tag"));
    if !spec.description.is_empty() {
        b = b.tag(Tag::parse(["summary", spec.description.as_str()]).expect("tag"));
    }
    for k in spec.all_kinds() {
        b = b.tag(Tag::parse(["k", &k.to_string()]).expect("tag"));
    }
    let mut topics: Vec<String> =
        spec.sources.iter().flat_map(|q| q.tags.get("t").cloned().unwrap_or_default()).collect();
    topics.sort();
    topics.dedup();
    for t in topics.into_iter().filter(|t| !t.starts_with('$')).take(10) {
        b = b.tag(Tag::hashtag(t));
    }
    b
}

/// A spec from a shared column event or a plain spell.
pub fn spec_from_event(e: &Event) -> Result<FeedSpec, String> {
    let tag = |name: &str| e.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content()).map(str::to_string);
    match e.kind.as_u16() {
        KIND_SPELL => {
            let tags: Vec<Vec<String>> = e.tags.iter().map(|t| t.as_slice().to_vec()).collect();
            let (q, vars) = parse_spell_tags(&tags)?;
            let title = tag("name").unwrap_or_else(|| "Spell".into());
            Ok(FeedSpec {
                title: clip(&title, 80),
                description: clip(&e.content, 280),
                sources: vec![q],
                variables: vars,
                ..Default::default()
            })
        }
        KIND_COLUMN => {
            let body: SharedBody =
                serde_json::from_str(&e.content).map_err(|_| "this column can't be read".to_string())?;
            if body.sources.is_empty() || body.sources.len() > MAX_SOURCES {
                return Err(format!("a column needs 1–{MAX_SOURCES} sources"));
            }
            let mut spec = FeedSpec {
                title: clip(&tag("title").unwrap_or_else(|| "Column".into()), 80),
                description: clip(&tag("summary").unwrap_or_default(), 280),
                filters: body.filters.into(),
                sort: body.sort,
                ai: body.similar_to,
                rule: body.rule.map(|r| clip(&r, 280)),
                compact: body.display.compact,
                ..Default::default()
            };
            for source in &body.sources {
                let (q, vars) = parse_source(source)?;
                spec.sources.push(q);
                for v in vars {
                    if !spec.variables.iter().any(|x| x.name == v.name) {
                        spec.variables.push(v);
                    }
                }
            }
            Ok(spec)
        }
        _ => Err("that isn't a column or a spell".into()),
    }
}

pub fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// An imported column, ready to preview.
#[derive(Debug, Clone)]
pub struct Imported {
    pub spec: FeedSpec,
    pub origin: Origin,
    /// Relays this column would connect you to.
    pub relays: Vec<String>,
}

impl Core {
    fn decks_scope(me: &PublicKey) -> String {
        format!("account:{}", me.to_hex())
    }

    /// This account's decks (the default deck until changed).
    pub async fn decks(&self) -> Decks {
        let Some(me) = self.account().await else { return Decks::default() };
        match self.store.get_value(&Self::decks_scope(&me), "decks").await {
            Ok(Some(json)) => serde_json::from_str::<Decks>(&json).map(Decks::sanitize).unwrap_or_default(),
            _ => Decks::default(),
        }
    }

    /// First time this account is used here: no decks saved (not even by
    /// sync from another device) and the welcome prompt not answered yet.
    pub async fn first_run(&self) -> bool {
        let Some(me) = self.account().await else { return false };
        let scope = Self::decks_scope(&me);
        matches!(self.store.get_value(&scope, "decks").await, Ok(None))
            && matches!(self.store.get_value(&scope, "welcomed").await, Ok(None))
    }

    /// The welcome prompt was answered (or skipped): don't show it again.
    pub async fn mark_welcomed(&self) {
        if let Some(me) = self.account().await {
            let _ = self.store.set_value(&Self::decks_scope(&me), "welcomed", "1").await;
        }
    }

    /// Hashtags people you follow use most in recent notes on this computer,
    /// most used first (for the welcome prompt's suggestions).
    pub async fn welcome_hashtags(&self, limit: usize) -> Vec<String> {
        let Some(me) = self.account().await else { return Vec::new() };
        let follows = self.follows(&me).await;
        if follows.is_empty() {
            return Vec::new();
        }
        let filter = Filter::new().kind(Kind::TextNote).authors(follows).limit(2000);
        let events = self.store.query(filter).await.map(|e| e.into_iter().collect::<Vec<_>>()).unwrap_or_default();
        welcome_tags(&events, limit)
    }

    /// Save decks and sync them to your other devices.
    pub async fn save_decks(self: &Arc<Self>, decks: Decks) -> Result<Decks, CoreError> {
        let saved = self.save_decks_quietly(decks).await?;
        self.changed_locally(crate::sync::D_DECKS).await;
        Ok(saved)
    }

    /// Save decks on this device only (e.g. ones that just arrived by sync).
    pub(crate) async fn save_decks_quietly(&self, decks: Decks) -> Result<Decks, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let decks = decks.sanitize();
        let json = serde_json::to_string(&decks).map_err(|e| CoreError::Publish(e.to_string()))?;
        self.store
            .set_value(&Self::decks_scope(&me), "decks", &json)
            .await
            .map_err(|e| CoreError::Publish(e.to_string()))?;
        Ok(decks)
    }

    /// Publish a column as a shared (kind 30777) event; returns its naddr.
    /// Sharing again updates the same event.
    pub async fn share_column(self: &Arc<Self>, column_id: &str) -> Result<String, CoreError> {
        let mut decks = self.decks().await;
        let column = decks.column(column_id).cloned().ok_or_else(|| CoreError::Publish("no such column".into()))?;
        let spec = column.as_spec().ok_or_else(|| CoreError::Publish("this column is about you only".into()))?;
        let d = column.shared.clone().unwrap_or_else(new_id);
        let event =
            self.publish(column_event(&spec, &d), crate::PowChoice::Off, crate::pow::MiningJob::new()).await?.event;
        if let Some(c) = decks.column_mut(column_id) {
            c.shared = Some(d.clone());
        }
        self.save_decks(decks).await?;
        let relays: Vec<RelayUrl> =
            self.relay_config().await.outbox.iter().filter_map(|r| RelayUrl::parse(r).ok()).take(2).collect();
        let coord = Coordinate::new(Kind::from(KIND_COLUMN), event.pubkey).identifier(d);
        Nip19Coordinate::new(coord, relays).to_bech32().map_err(|e| CoreError::Publish(e.to_string()))
    }

    /// Stop sharing: a NIP-09 deletion of the shared column event.
    pub async fn unshare_column(self: &Arc<Self>, d: &str) -> Result<(), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let coord = Coordinate::new(Kind::from(KIND_COLUMN), me).identifier(d);
        let req = EventDeletionRequest::new().coordinate(coord).reason("column no longer shared");
        self.publish(req.into_event_builder(), crate::PowChoice::Off, crate::pow::MiningJob::new()).await?;
        Ok(())
    }

    /// Fetch a shared column or spell from an naddr/nevent/note link.
    pub async fn import_column(self: &Arc<Self>, link: &str) -> Result<Imported, CoreError> {
        let err = |s: &str| CoreError::Publish(s.to_string());
        let link = link.trim().trim_start_matches("nostr:");
        let (filter, relays, address) = match Nip19::from_bech32(link).map_err(|_| err("paste an naddr or nevent"))? {
            Nip19::Coordinate(c) => {
                let k = c.coordinate.kind.as_u16();
                if k != KIND_COLUMN {
                    return Err(err("that address isn't a column"));
                }
                let address = c.coordinate.to_string();
                (
                    Filter::new()
                        .kind(c.coordinate.kind)
                        .author(c.coordinate.public_key)
                        .identifier(c.coordinate.identifier.clone())
                        .limit(1),
                    c.relays,
                    address,
                )
            }
            Nip19::Event(e) => (Filter::new().id(e.event_id), e.relays, e.event_id.to_hex()),
            Nip19::EventId(id) => (Filter::new().id(id), Vec::new(), id.to_hex()),
            _ => return Err(err("paste an naddr or nevent")),
        };
        let relays = self.visit_relays(relays, crate::visits::HINTS, crate::visits::Stay::Once).await;
        let fetched = if relays.is_empty() {
            self.ask(filter.clone(), Duration::from_secs(8)).await
        } else {
            let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
            self.ask(target, Duration::from_secs(8)).await
        };
        let event = fetched
            .ok()
            .and_then(|events| events.into_iter().filter(|e| e.verify().is_ok()).max_by_key(|e| e.created_at))
            .ok_or_else(|| err("couldn't find that column on its relays"))?;
        let spec = spec_from_event(&event).map_err(|e| err(&e))?;
        // However it was linked, a shared column is followed by its address.
        let address = if event.kind.as_u16() == KIND_COLUMN {
            let d = event.tags.identifier().unwrap_or_default().to_string();
            Coordinate::new(event.kind, event.pubkey).identifier(d).to_string()
        } else {
            address
        };
        let mut relays: Vec<String> = spec.sources.iter().flat_map(|q| q.relays.clone()).collect();
        relays.sort();
        relays.dedup();
        let origin = Origin {
            address,
            author: event.pubkey.to_hex(),
            version: event.created_at.as_secs(),
            keep_in_sync: false,
            held: Vec::new(),
        };
        Ok(Imported { spec, origin, relays })
    }

    /// Columns kept in sync with their author: pull newer versions. One
    /// that would connect you to relays the copy you have doesn't use
    /// (and that aren't yours) isn't applied: it waits (`Origin::held`)
    /// until you accept it. Returns how many columns changed.
    pub async fn sync_imported_columns(self: &Arc<Self>) -> usize {
        self.sync_columns(None).await
    }

    /// Take the author's latest version of one synced column, new relays
    /// and all (you were shown them).
    pub async fn accept_column_update(self: &Arc<Self>, column: &str) -> bool {
        self.sync_columns(Some(column)).await > 0
    }

    async fn sync_columns(self: &Arc<Self>, accept: Option<&str>) -> usize {
        let mut decks = self.decks().await;
        let synced: Vec<(String, Origin)> = decks
            .decks
            .iter()
            .flat_map(|d| d.columns.iter())
            .filter(|c| accept.is_none_or(|id| c.id == id))
            .filter_map(|c| c.origin.clone().filter(|o| o.keep_in_sync).map(|o| (c.id.clone(), o)))
            .collect();
        let mut changed = 0;
        for (id, origin) in synced {
            let Ok(coord) = Coordinate::parse(&origin.address) else { continue };
            let filter = Filter::new().kind(coord.kind).author(coord.public_key).identifier(coord.identifier).limit(1);
            let Ok(events) = self.ask(filter, Duration::from_secs(8)).await else { continue };
            let Some(newest) = events.into_iter().max_by_key(|e| e.created_at) else { continue };
            if newest.created_at.as_secs() <= origin.version {
                continue;
            }
            let Ok(spec) = spec_from_event(&newest) else { continue };
            // Relays it adds that you don't already use.
            let mut added: Vec<String> = Vec::new();
            if accept.is_none() {
                let have = decks.column_mut(&id).and_then(|c| c.spec.as_ref().map(spec_relays)).unwrap_or_default();
                for r in spec_relays(&spec) {
                    let mine = match RelayUrl::parse(&r) {
                        Ok(url) => self.is_own_relay(&url).await,
                        Err(_) => false,
                    };
                    if !mine && !have.contains(&r) {
                        added.push(r);
                    }
                }
            }
            if let Some(c) = decks.column_mut(&id) {
                if !added.is_empty() {
                    if let Some(o) = c.origin.as_mut().filter(|o| o.held != added) {
                        tracing::info!("a synced column's update adds relays; it waits for you");
                        o.held = added;
                        changed += 1;
                    }
                    continue;
                }
                c.title = spec.title.clone();
                c.subtitle = spec.description.clone();
                c.spec = Some(spec);
                if let Some(o) = c.origin.as_mut() {
                    o.version = newest.created_at.as_secs();
                    o.held.clear();
                }
                changed += 1;
            }
        }
        if changed > 0 {
            let _ = self.save_decks(decks).await;
        }
        changed
    }
}

/// Every relay a column names (its sources and its variables' lookups).
pub fn spec_relays(spec: &FeedSpec) -> std::collections::BTreeSet<String> {
    spec.sources
        .iter()
        .flat_map(|q| q.relays.iter())
        .chain(spec.variables.iter().flat_map(|v| v.filter.relays.iter()))
        .cloned()
        .collect()
}

/// A shared column found on the network, for the builder's list.
#[derive(Debug, Clone, Serialize)]
pub struct Listed {
    pub naddr: String,
    pub title: String,
    pub summary: String,
    pub author: String,
    pub author_name: String,
    pub at: u64,
}

impl Core {
    /// Columns shared by people you follow (or by one person), newest first.
    pub async fn shared_columns(self: &Arc<Self>, author: Option<PublicKey>) -> Vec<Listed> {
        use nm_store::nostr_database::NostrDatabase;
        let authors: Vec<PublicKey> = match (author, self.account().await) {
            (Some(a), _) => vec![a],
            (None, Some(me)) => {
                let mut f = self.follows(&me).await;
                f.push(me);
                f
            }
            (None, None) => return Vec::new(),
        };
        let filter = Filter::new().authors(authors).kind(Kind::from(KIND_COLUMN)).limit(200);
        if let Ok(events) = self.ask(filter.clone(), Duration::from_secs(8)).await {
            self.announce(events.into_iter().collect());
        }
        let events: Vec<Event> = self.store.query(filter).await.map(|s| s.into_iter().collect()).unwrap_or_default();
        let pks: Vec<PublicKey> = events.iter().map(|e| e.pubkey).collect();
        let names: std::collections::HashMap<PublicKey, String> = self
            .profiles(&pks)
            .await
            .into_iter()
            .filter_map(|e| crate::display_name(&e).map(|n| (e.pubkey, n)))
            .collect();
        let mut out: Vec<Listed> = events
            .iter()
            .filter(|e| spec_from_event(e).is_ok())
            .filter_map(|e| {
                let d = e.tags.identifier()?.to_string();
                let coord = Coordinate::new(e.kind, e.pubkey).identifier(d);
                let tag =
                    |n: &str| e.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap_or("").to_string();
                Some(Listed {
                    naddr: Nip19Coordinate::new(coord, Vec::<RelayUrl>::new()).to_bech32().ok()?,
                    title: clip(&tag("title"), 80),
                    summary: clip(&tag("summary"), 200),
                    author: e.pubkey.to_hex(),
                    author_name: names
                        .get(&e.pubkey)
                        .cloned()
                        .unwrap_or_else(|| format!("{}…", &e.pubkey.to_hex()[..8])),
                    at: e.created_at.as_secs(),
                })
            })
            .collect();
        out.sort_by_key(|l| std::cmp::Reverse(l.at));
        out
    }
}

/// Most used hashtags in `events`, counting each author once per tag (so
/// one prolific poster can't fill the list), most first.
fn welcome_tags(events: &[Event], limit: usize) -> Vec<String> {
    let mut seen: std::collections::HashSet<(String, PublicKey)> = std::collections::HashSet::new();
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for e in events {
        for t in e.tags.hashtags() {
            let tag = t.trim().trim_start_matches('#').to_lowercase();
            let ok = (2..=24).contains(&tag.chars().count()) && tag.chars().all(|c| c.is_alphanumeric() || c == '_');
            // Every client's own tags aren't interests.
            if !ok || matches!(tag.as_str(), "nostr" | "grownostr" | "introductions" | "plebchain" | "zapathon") {
                continue;
            }
            if seen.insert((tag.clone(), e.pubkey)) {
                *counts.entry(tag).or_default() += 1;
            }
        }
    }
    let mut tags: Vec<(String, usize)> = counts.into_iter().filter(|(_, n)| *n >= 2).collect();
    tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    tags.into_iter().take(limit).map(|(t, _)| t).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feedspec::presets;

    #[test]
    fn decks_from_before_icons_load_and_unknown_icons_stay() {
        let old = r#"{"active":0,"decks":[{"id":"a","name":"Home","columns":[]}]}"#;
        let mut decks: Decks = serde_json::from_str(old).unwrap();
        assert_eq!(decks.decks[0].icon, "");
        assert_eq!(serde_json::to_string(&decks).unwrap(), old);
        decks.decks[0].icon = "icon:from-the-future".into();
        let json = serde_json::to_string(&decks.sanitize()).unwrap();
        assert_eq!(serde_json::from_str::<Decks>(&json).unwrap().decks[0].icon, "icon:from-the-future");
    }

    #[test]
    fn welcome_tags_count_people_not_posts() {
        let (a, b, c) = (Keys::generate(), Keys::generate(), Keys::generate());
        let note = |k: &Keys, tags: &[&str]| {
            EventBuilder::new(Kind::TextNote, "x").tags(tags.iter().map(|t| Tag::hashtag(*t))).finalize(k).unwrap()
        };
        let mut events = vec![note(&a, &["rust", "nostr"]), note(&b, &["Rust"]), note(&c, &["bitcoin", "rust"])];
        // One person posting #spam fifty times is still one person.
        events.extend((0..50).map(|_| note(&a, &["spam"])));
        events.push(note(&b, &["bitcoin"]));
        assert_eq!(welcome_tags(&events, 5), vec!["rust".to_string(), "bitcoin".to_string()]);
    }

    #[test]
    fn shared_columns_round_trip() {
        let k = Keys::generate();
        let set = Coordinate::new(Kind::FollowSet, k.public_key()).identifier("rust");
        let mut spec = presets::list(&set);
        spec.title = "Rustaceans".into();
        spec.description = "People in my Rust list".into();
        spec.sources.push(presets::hashtag("rust").sources[0].clone());
        spec.filters.min_pow = 8;
        spec.filters.exclude_words = vec!["airdrop".into()];
        let event = column_event(&spec, "abc").finalize(&k).unwrap();
        assert!(event.tags.iter().any(|t| t.as_slice() == ["k", "30023"]));
        assert!(event.tags.iter().any(|t| t.as_slice() == ["t", "rust"]));
        let back = spec_from_event(&event).unwrap();
        assert_eq!(back, spec);
    }

    #[test]
    fn follows_are_shared_as_a_variable() {
        let k = Keys::generate();
        let event = column_event(&presets::notes(), "n").finalize(&k).unwrap();
        assert!(event.content.contains("$contacts"));
        assert!(!event.content.contains(&k.public_key().to_hex()), "no real keys in a follows column");
        // Its definition rides along for Spells 2 clients...
        let body: serde_json::Value = serde_json::from_str(&event.content).unwrap();
        let tags = body["sources"][0].as_array().unwrap();
        assert!(tags.iter().any(|t| t == &serde_json::json!(["variable", "$contacts", "p", "kinds:3", "authors:$me"])));
        // ...and reading it back keeps the built-in, not a query.
        let back = spec_from_event(&event).unwrap();
        assert!(back.variables.is_empty());
        assert_eq!(back.sources, presets::notes().sources);
    }

    #[test]
    fn every_setting_survives_sharing() {
        let k = Keys::generate();
        let dvm = Keys::generate().public_key().to_hex();
        let mut spec = presets::hashtag("rust");
        spec.title = "Everything".into();
        spec.sources.push(Query { dvm: Some(dvm.clone()), kinds: vec![1], ..Default::default() });
        spec.sources.push(Query { dvm: Some(dvm.clone()), ..Default::default() });
        spec.filters = PostFilters {
            replies: Replies::Hide,
            min_pow: 12,
            min_rank: 30,
            media_only: true,
            exclude_words: vec!["airdrop".into()],
            include_words: vec!["cargo".into()],
            languages: vec!["eng".into(), "spa".into()],
            min_zap_sats: 21,
            hide_warned: true,
            hide_compromised: true,
        };
        spec.sort = Sort::Trusted;
        spec.ai =
            Some(AiFilter { description: "Rust".into(), examples: vec!["borrow checker".into()], threshold: 0.4 });
        spec.rule = Some("no memes".into());
        spec.compact = true;
        let event = column_event(&spec, "all").finalize(&k).unwrap();
        // The wire format is the draft NIP's.
        let body: serde_json::Value = serde_json::from_str(&event.content).unwrap();
        assert_eq!(body["sources"][1], serde_json::json!({ "dvm": dvm, "kinds": [1] }));
        assert_eq!(body["sources"][2], serde_json::json!({ "dvm": dvm }));
        assert_eq!(body["filters"]["languages"], serde_json::json!(["en", "es"]));
        assert_eq!(body["filters"]["content_warnings"], "hide");
        assert_eq!(body["sort"], "trusted");
        assert_eq!(body["similar_to"]["description"], "Rust");
        assert_eq!(body["rule"], "no memes");
        assert_eq!(body["display"]["compact"], true);
        for old in ["\"ai\"", "\"hide_warned\"", "\"dvm\",\""] {
            assert!(!event.content.contains(old), "old field {old} in {}", event.content);
        }
        assert_eq!(spec_from_event(&event).unwrap(), spec);
    }

    #[test]
    fn every_detected_language_has_a_two_letter_code() {
        for lang in whatlang::Lang::all() {
            let two =
                crate::feedspec::iso639_1(lang.code()).unwrap_or_else(|| panic!("{} has no ISO 639-1", lang.code()));
            assert_eq!(crate::feedspec::iso639_3(two), Some(lang.code()));
        }
    }

    #[test]
    fn plain_spells_import() {
        let k = Keys::generate();
        let spell = EventBuilder::new(Kind::from(KIND_SPELL), "Notes about Bitcoin from my contacts")
            .tags([
                Tag::parse(["cmd", "REQ"]).unwrap(),
                Tag::parse(["name", "Bitcoin from contacts"]).unwrap(),
                Tag::parse(["k", "1"]).unwrap(),
                Tag::parse(["authors", "$contacts"]).unwrap(),
                Tag::parse(["tag", "t", "bitcoin"]).unwrap(),
                Tag::parse(["since", "7d"]).unwrap(),
                Tag::parse(["variable", "$contacts", "p", "kinds:3", "authors:$me"]).unwrap(),
            ])
            .finalize(&k)
            .unwrap();
        let spec = spec_from_event(&spell).unwrap();
        assert_eq!(spec.title, "Bitcoin from contacts");
        assert_eq!(spec.sources[0].tags["t"], vec!["bitcoin"]);
        assert_eq!(spec.sources[0].since.as_deref(), Some("7d"));
    }

    #[test]
    fn hostile_columns_are_refused() {
        let k = Keys::generate();
        let bad = |tags: Vec<Vec<&str>>| {
            let tags: Vec<Vec<String>> = tags.into_iter().map(|t| t.into_iter().map(String::from).collect()).collect();
            parse_spell_tags(&tags)
        };
        assert!(bad(vec![vec!["k", "1"], vec!["relays", "ws://10.0.0.1"]]).is_err(), "plain ws");
        assert!(bad(vec![vec!["k", "1"], vec!["authors", "$whoever"]]).is_err(), "undefined variable");
        assert!(bad(vec![vec!["cmd", "COUNT"], vec!["k", "1"]]).is_err());
        assert!(bad(vec![vec!["limit", "5"]]).is_err(), "no filter at all");
        let junk = EventBuilder::new(Kind::from(KIND_COLUMN), "not json").finalize(&k).unwrap();
        assert!(spec_from_event(&junk).is_err());
    }

    #[test]
    fn builtins_have_specs_except_personal_ones() {
        assert!(builtin_spec("notes").is_some());
        assert!(builtin_spec("notifications").unwrap().sources[0].tags["p"] == vec!["$me"]);
        assert!(builtin_spec("bookmarks").is_none());
        let d = Decks::default();
        assert_eq!(d.decks[0].columns.len(), 4);
    }
}

/// A timeline key's pinned account (`as:<hex>|<key>`) and the key itself.
pub fn split_account(key: &str) -> (Option<PublicKey>, &str) {
    if let Some(rest) = key.strip_prefix("as:")
        && let Some((pk, base)) = rest.split_once('|')
        && let Ok(pk) = PublicKey::from_hex(pk)
    {
        return (Some(pk), base);
    }
    (None, key)
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    #[test]
    fn pinned_columns_carry_their_account_in_the_key() {
        let pk = Keys::generate().public_key();
        let mut c = Column::builtin("notifications", "Notifications", "");
        assert_eq!(c.feed_key(), "notifications");
        c.account = Some(pk.to_hex());
        assert_eq!(split_account(&c.feed_key()), (Some(pk), "notifications"));
        let mut b = Column::builtin("bookmarks", "Bookmarks", "");
        b.account = Some(pk.to_hex());
        assert_eq!(b.feed_key(), "bookmarks", "private columns are never pinned");
        assert_eq!(split_account("as:nothex|notes"), (None, "as:nothex|notes"));
    }
}
