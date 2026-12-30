//! Column specs: what a column shows, as data.
//!
//! A column is one or more *sources* (each a query in the NIP-A7 "spells"
//! shape: kinds, authors, tag filters, search, relays, relative `since`, with
//! variables like `$me` and `$contacts`) plus *post-filters* that relays
//! can't apply (hide replies, minimum proof of work, minimum web-of-trust
//! rank, media only, words), a sort, and presentation. The same structure is
//! what a shared column (kind 30777) carries.

use std::collections::{BTreeMap, HashMap};

use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

/// Shared column events (addressable; draft NIP, companion to NIP-A7).
pub const KIND_COLUMN: u16 = 30777;
/// NIP-A7 spells.
pub const KIND_SPELL: u16 = 777;

/// One query, spells-style. String values may be variables (`$me`,
/// `$contacts`, `$trustr`, or a name from `variables`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    pub kinds: Vec<u16>,
    pub authors: Vec<String>,
    /// Tag filters: letter → values (e.g. "t" → ["bitcoin"]).
    pub tags: BTreeMap<String, Vec<String>>,
    pub search: Option<String>,
    /// Relays to ask; empty = outbox routing (NIP-65).
    pub relays: Vec<String>,
    /// Relative ("7d", "12h") or absolute unix time.
    pub since: Option<String>,
    pub limit: Option<usize>,
    /// A NIP-90 content discovery DVM (hex pubkey): the notes it picks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dvm: Option<String>,
}

/// A variable defined by a query (spells 2): run `filter`, collect `extract`
/// ("pubkey" or a tag letter) from the results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    pub extract: String,
    pub filter: Query,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Replies {
    /// Everything.
    #[default]
    All,
    /// Top-level posts only (quotes and reposts included).
    Hide,
    /// Only replies.
    Only,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PostFilters {
    pub replies: Replies,
    /// NIP-13 committed bits.
    pub min_pow: u8,
    /// Web-of-trust rank 0–100 for people outside your follows.
    pub min_rank: u8,
    /// Only posts with pictures or video.
    pub media_only: bool,
    /// Hide posts containing any of these words (case-insensitive).
    pub exclude_words: Vec<String>,
    /// If set, only posts containing at least one of these words.
    pub include_words: Vec<String>,
    /// If set, only posts in these languages (ISO 639-3 codes as whatlang
    /// names them, e.g. "eng", "spa"). Posts too short to tell stay.
    pub languages: Vec<String>,
    /// Only posts zapped at least this many sats (counted from receipts
    /// this computer has).
    pub min_zap_sats: u64,
    /// Posts with a content warning (NIP-36): shown behind it (default) or
    /// left out of this column.
    pub hide_warned: bool,
    /// Leave out posts from keys people you trust say were compromised.
    pub hide_compromised: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Recent,
    /// Most engagement first (reactions, reposts, replies, zaps).
    Top,
    /// Most trusted authors first, then engagement.
    Trusted,
}

impl Sort {
    pub fn ranked(self) -> bool {
        self != Sort::Recent
    }
}

/// A topic filter run by the local model (M3 embeddings): keep posts close
/// to this description / these examples.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiFilter {
    pub description: String,
    pub examples: Vec<String>,
    pub threshold: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FeedSpec {
    pub title: String,
    pub description: String,
    pub sources: Vec<Query>,
    pub variables: Vec<Variable>,
    pub filters: PostFilters,
    pub sort: Sort,
    pub ai: Option<AiFilter>,
    /// A plain-language rule judged by your local LLM ("no memes").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// Compact rows.
    pub compact: bool,
}

/// The languages the detector knows: ISO 639-3 (how columns keep them) and
/// ISO 639-1 (how shared columns and NIP-32 write them).
const LANGUAGES: &[(&str, &str)] = &[
    ("epo", "eo"),
    ("eng", "en"),
    ("rus", "ru"),
    ("cmn", "zh"),
    ("spa", "es"),
    ("por", "pt"),
    ("ita", "it"),
    ("ben", "bn"),
    ("fra", "fr"),
    ("deu", "de"),
    ("ukr", "uk"),
    ("kat", "ka"),
    ("ara", "ar"),
    ("hin", "hi"),
    ("jpn", "ja"),
    ("heb", "he"),
    ("yid", "yi"),
    ("pol", "pl"),
    ("amh", "am"),
    ("jav", "jv"),
    ("kor", "ko"),
    ("nob", "nb"),
    ("dan", "da"),
    ("swe", "sv"),
    ("fin", "fi"),
    ("tur", "tr"),
    ("nld", "nl"),
    ("hun", "hu"),
    ("ces", "cs"),
    ("ell", "el"),
    ("bul", "bg"),
    ("bel", "be"),
    ("mar", "mr"),
    ("kan", "kn"),
    ("ron", "ro"),
    ("slv", "sl"),
    ("hrv", "hr"),
    ("srp", "sr"),
    ("mkd", "mk"),
    ("lit", "lt"),
    ("lav", "lv"),
    ("est", "et"),
    ("tam", "ta"),
    ("vie", "vi"),
    ("urd", "ur"),
    ("tha", "th"),
    ("guj", "gu"),
    ("uzb", "uz"),
    ("pan", "pa"),
    ("aze", "az"),
    ("ind", "id"),
    ("tel", "te"),
    ("pes", "fa"),
    ("mal", "ml"),
    ("ori", "or"),
    ("mya", "my"),
    ("nep", "ne"),
    ("sin", "si"),
    ("khm", "km"),
    ("tuk", "tk"),
    ("aka", "ak"),
    ("zul", "zu"),
    ("sna", "sn"),
    ("afr", "af"),
    ("lat", "la"),
    ("slk", "sk"),
    ("cat", "ca"),
    ("tgl", "tl"),
    ("hye", "hy"),
];

/// "eng" → "en".
pub fn iso639_1(code3: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|(three, _)| three.eq_ignore_ascii_case(code3)).map(|(_, two)| *two)
}

/// "en" → "eng".
pub fn iso639_3(code1: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|(_, two)| two.eq_ignore_ascii_case(code1)).map(|(three, _)| *three)
}

/// Parse "7d", "12h", "30m", "2w", "1mo", "1y", "now" or a unix time.
pub fn resolve_time(s: &str, now: Timestamp) -> Option<Timestamp> {
    let s = s.trim();
    if s == "now" {
        return Some(now);
    }
    if let Ok(t) = s.parse::<u64>() {
        return Some(Timestamp::from(t));
    }
    let split = s.find(|c: char| !c.is_ascii_digit())?;
    let (n, unit) = s.split_at(split);
    let n: u64 = n.parse().ok()?;
    let secs = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        "w" => 604_800,
        "mo" => 2_592_000,
        "y" => 31_536_000,
        _ => return None,
    };
    Some(Timestamp::from(now.as_secs().saturating_sub(n.saturating_mul(secs))))
}

/// Why a spec can't run yet (e.g. a variable resolved to nothing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecError {
    UnknownVariable(String),
    BadValue(String),
}

impl std::fmt::Display for SpecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpecError::UnknownVariable(v) => write!(f, "this column uses {v}, which isn't defined"),
            SpecError::BadValue(v) => write!(f, "this column has a value Nevermore can't use: {v}"),
        }
    }
}

fn expand(values: &[String], vars: &HashMap<String, Vec<String>>) -> Result<Vec<String>, SpecError> {
    let mut out = Vec::new();
    for v in values {
        if v.starts_with('$') {
            out.extend(vars.get(v).ok_or_else(|| SpecError::UnknownVariable(v.clone()))?.iter().cloned());
        } else {
            out.push(v.clone());
        }
    }
    Ok(out)
}

impl Query {
    /// The relay filter, with variables replaced. `None` when a variable
    /// list came out empty (e.g. no follows yet): nothing to ask for.
    pub fn to_filter(&self, vars: &HashMap<String, Vec<String>>, now: Timestamp) -> Result<Option<Filter>, SpecError> {
        let mut f = Filter::new();
        if !self.kinds.is_empty() {
            f = f.kinds(self.kinds.iter().map(|k| Kind::from(*k)));
        }
        if !self.authors.is_empty() {
            let authors = expand(&self.authors, vars)?;
            if authors.is_empty() {
                return Ok(None);
            }
            let pks: Vec<PublicKey> = authors
                .iter()
                .map(|a| PublicKey::parse(a).map_err(|_| SpecError::BadValue(a.clone())))
                .collect::<Result<_, _>>()?;
            f = f.authors(pks);
        }
        for (letter, values) in &self.tags {
            let values = expand(values, vars)?;
            if values.is_empty() {
                return Ok(None);
            }
            let tag = letter.chars().next().and_then(|c| SingleLetterTag::from_char(c).ok());
            let tag = tag.filter(|_| letter.len() == 1).ok_or_else(|| SpecError::BadValue(letter.clone()))?;
            f = f.custom_tags(tag, values);
        }
        if let Some(s) = self.search.as_ref().filter(|s| !s.trim().is_empty()) {
            f = f.search(s.trim());
        }
        if let Some(since) = &self.since {
            f = f.since(resolve_time(since, now).ok_or_else(|| SpecError::BadValue(since.clone()))?);
        }
        if let Some(limit) = self.limit {
            f = f.limit(limit.min(1000));
        }
        Ok(Some(f))
    }

    /// Posts tagged or matching something, from people in a ranking: too
    /// many to name, so everyone is asked and the rest left out here.
    fn asks_everyone(&self) -> bool {
        matches!(self.authors.as_slice(), [one] if one == crate::beyond::VARIABLE || crate::published::of_variable(one).is_some())
            && (!self.tags.is_empty() || self.search.is_some())
    }

    /// Names of variables this query uses.
    pub fn variables(&self) -> Vec<String> {
        self.authors.iter().chain(self.tags.values().flatten()).filter(|v| v.starts_with('$')).cloned().collect()
    }
}

impl FeedSpec {
    pub fn from_json(s: &str) -> Option<Self> {
        serde_json::from_str(s).ok()
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("spec serializes")
    }

    /// Does `event` pass the post-filters (everything except trust rank,
    /// which the verdict engine applies)?
    pub fn passes(&self, event: &Event) -> bool {
        let f = &self.filters;
        let reply = crate::is_reply(event) || event.kind == Kind::Comment;
        match f.replies {
            Replies::Hide if reply => return false,
            Replies::Only if !reply => return false,
            _ => {}
        }
        if f.min_pow > 0 && crate::pow::pow_of(event) < f.min_pow {
            return false;
        }
        if f.media_only && !has_media(event) {
            return false;
        }
        let lower = event.content.to_lowercase();
        if f.exclude_words.iter().any(|w| !w.trim().is_empty() && lower.contains(&w.trim().to_lowercase())) {
            return false;
        }
        if !f.include_words.is_empty()
            && !f.include_words.iter().any(|w| !w.trim().is_empty() && lower.contains(&w.trim().to_lowercase()))
        {
            return false;
        }
        if f.hide_warned && event.tags.iter().any(|t| t.kind() == "content-warning") {
            return false;
        }
        if !f.languages.is_empty()
            && let Some(lang) = language(event)
            && !f.languages.iter().any(|l| l.eq_ignore_ascii_case(&lang))
        {
            return false;
        }
        true
    }

    /// Kinds this column may show (for local store queries).
    pub fn all_kinds(&self) -> Vec<u16> {
        let mut k: Vec<u16> = self.sources.iter().flat_map(|q| q.kinds.iter().copied()).collect();
        k.sort_unstable();
        k.dedup();
        k
    }
}

/// Pictures or video in a post (URLs with media extensions, imeta, or media
/// kinds).
pub fn has_media(e: &Event) -> bool {
    if matches!(e.kind.as_u16(), 20 | 21 | 22 | 34235 | 34236) {
        return true;
    }
    if e.tags.iter().any(|t| t.kind() == "imeta") {
        return true;
    }
    let lower = e.content.to_lowercase();
    lower.split_whitespace().any(|w| {
        (w.starts_with("https://") || w.starts_with("http://"))
            && [".jpg", ".jpeg", ".png", ".gif", ".webp", ".avif", ".mp4", ".webm", ".mov"]
                .iter()
                .any(|ext| w.split(['?', '#']).next().is_some_and(|p| p.ends_with(ext)))
    })
}

/// Presets: the built-in columns as specs.
pub mod presets {
    use super::*;

    fn q(kinds: &[u16], authors: &[&str]) -> Query {
        Query { kinds: kinds.to_vec(), authors: authors.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }

    pub fn notes() -> FeedSpec {
        FeedSpec {
            title: "Notes".into(),
            description: "New posts from people you follow".into(),
            sources: vec![q(&[1, 6, 16], &["$contacts", "$me"])],
            filters: PostFilters { replies: Replies::Hide, ..Default::default() },
            ..Default::default()
        }
    }

    /// People TrustR trusts whom you don't follow.
    pub fn beyond() -> FeedSpec {
        FeedSpec {
            title: "Beyond my follows".into(),
            description: "New posts from people TrustR trusts".into(),
            sources: vec![q(&[1], &[crate::beyond::VARIABLE])],
            filters: PostFilters { replies: Replies::Hide, ..Default::default() },
            ..Default::default()
        }
    }

    pub fn hashtag(tag: &str) -> FeedSpec {
        let mut query = q(&[1, 1111], &[]);
        query.tags.insert("t".into(), vec![tag.to_lowercase()]);
        FeedSpec {
            title: format!("#{tag}"),
            sources: vec![query],
            filters: PostFilters { min_rank: 5, ..Default::default() },
            ..Default::default()
        }
    }

    pub fn proof_of_work(bits: u8) -> FeedSpec {
        FeedSpec {
            title: "Proof of work".into(),
            description: format!("Notes with at least {bits} bits of proof of work"),
            sources: vec![Query { kinds: vec![1], since: Some("2d".into()), ..Default::default() }],
            filters: PostFilters { min_pow: bits, ..Default::default() },
            ..Default::default()
        }
    }

    /// Everyone in a follow pack (39089) or follow set (30000).
    pub fn list(coordinate: &Coordinate) -> FeedSpec {
        let d = coordinate.identifier.clone();
        FeedSpec {
            title: if d.is_empty() { "List".into() } else { d.clone() },
            sources: vec![q(&[1, 6, 16, 30023], &["$list"])],
            variables: vec![Variable {
                name: "$list".into(),
                extract: "p".into(),
                filter: Query {
                    kinds: vec![coordinate.kind.as_u16()],
                    authors: vec![coordinate.public_key.to_hex()],
                    tags: [("d".to_string(), vec![d])].into_iter().collect(),
                    ..Default::default()
                },
            }],
            filters: PostFilters { replies: Replies::Hide, ..Default::default() },
            ..Default::default()
        }
    }
}

/// One of a column's sources, ready to ask for.
#[derive(Debug, Clone)]
pub struct Source {
    pub filter: Filter,
    /// The relays it names (empty = outbox routing).
    pub relays: Vec<RelayUrl>,
    /// Only these authors belong, whatever the filter lets through.
    pub only: Option<std::sync::Arc<std::collections::HashSet<PublicKey>>>,
}

impl Source {
    /// Whether its author may be shown (the filter is checked apart).
    pub fn allows(&self, event: &Event) -> bool {
        self.only.as_ref().is_none_or(|o| o.contains(&event.pubkey))
    }
}

impl FeedSpec {
    /// Every variable it uses, its own definitions' included.
    fn used_variables(&self) -> impl Iterator<Item = String> + '_ {
        self.sources.iter().flat_map(|q| q.variables()).chain(self.variables.iter().flat_map(|v| v.filter.variables()))
    }

    /// The published rankings it shows.
    pub fn rankings(&self) -> Vec<EventId> {
        let mut out: Vec<EventId> = Vec::new();
        for id in self.used_variables().filter_map(|v| crate::published::of_variable(&v)) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out.truncate(crate::published::MOST_IN_COLUMN);
        out
    }

    /// Whether it follows your TrustR ranking.
    pub fn uses_trustr(&self) -> bool {
        self.used_variables().any(|v| v == crate::beyond::VARIABLE)
    }
}

impl crate::Core {
    /// A spec's relay filters with variables resolved, each with the relays
    /// it names. Variables: `$me`, `$contacts`, `$trustr` (whoever opens the
    /// column: their ranking, not the one of who made it), and the spec's own (spells 2), resolved in order.
    pub async fn spec_filters(
        self: &std::sync::Arc<Self>,
        me: &PublicKey,
        spec: &FeedSpec,
    ) -> Result<Vec<Source>, crate::CoreError> {
        use nm_store::nostr_database::NostrDatabase;
        let err = |e: SpecError| crate::CoreError::Publish(e.to_string());
        let now = Timestamp::now();
        let mut vars: HashMap<String, Vec<String>> = HashMap::new();
        vars.insert("$me".into(), vec![me.to_hex()]);
        if spec.used_variables().any(|v| v == "$contacts") {
            let follows = self.wait_for_follows(me, std::time::Duration::from_secs(8)).await;
            vars.insert("$contacts".into(), follows.iter().map(|p| p.to_hex()).collect());
        }
        let beyond = match spec.uses_trustr() {
            true => Some(self.beyond(me).await.ok_or(crate::CoreError::NoRanking)?),
            false => None,
        };
        if let Some(b) = &beyond {
            vars.insert(crate::beyond::VARIABLE.into(), b.top.iter().map(|p| p.to_hex()).collect());
        }
        // Someone else's ranking only says whose posts, or which, belong here.
        let mut published: HashMap<String, crate::published::Use> = HashMap::new();
        for id in spec.rankings() {
            let used = self.use_published(&id).await?;
            let people = match &used {
                crate::published::Use::People { top, .. } => top.iter().map(|p| p.to_hex()).collect(),
                crate::published::Use::Notes(_) => Vec::new(),
            };
            vars.insert(crate::published::variable(&id), people);
            published.insert(crate::published::variable(&id), used);
        }
        for v in spec.variables.iter().take(8) {
            let Some(filter) = v.filter.to_filter(&vars, now).map_err(err)? else {
                vars.insert(v.name.clone(), Vec::new());
                continue;
            };
            let relays: Vec<RelayUrl> = v.filter.relays.iter().filter_map(|r| RelayUrl::parse(r).ok()).collect();
            let fetched = if relays.is_empty() {
                self.ask(filter.clone(), std::time::Duration::from_secs(6)).await
            } else {
                let target = ReqTarget::manual(relays.into_iter().map(|r| (r, vec![filter.clone()])));
                self.ask(target, std::time::Duration::from_secs(6)).await
            };
            if let Ok(events) = fetched {
                self.announce(events.into_iter().collect());
            }
            let found: Vec<Event> = self.store.query(filter).await.map(|s| s.into_iter().collect()).unwrap_or_default();
            let mut values: Vec<String> = Vec::new();
            for e in &found {
                if v.extract == "pubkey" {
                    values.push(e.pubkey.to_hex());
                } else {
                    values.extend(
                        e.tags
                            .iter()
                            .filter(|t| t.kind() == v.extract.as_str())
                            .filter_map(|t| t.content())
                            .map(str::to_string),
                    );
                }
            }
            values.sort();
            values.dedup();
            values.truncate(5000);
            vars.insert(v.name.clone(), values);
        }
        let mut out = Vec::new();
        for q in &spec.sources {
            if let Some(dvm) = &q.dvm {
                let pk = PublicKey::parse(dvm).map_err(|_| err(SpecError::BadValue(dvm.clone())))?;
                // A DVM that's slow or down leaves this source empty rather
                // than failing the whole column.
                let ids = match self.dvm_ids(&pk).await {
                    Ok(ids) => ids,
                    Err(e) => {
                        tracing::info!("discovery DVM: {e}");
                        Vec::new()
                    }
                };
                if ids.is_empty() {
                    continue;
                }
                let mut f = Filter::new().ids(ids);
                if !q.kinds.is_empty() {
                    f = f.kinds(q.kinds.iter().map(|k| Kind::from(*k)));
                }
                out.push(Source { filter: f, relays: Vec::new(), only: None });
                continue;
            }
            let shown = q.authors.first().filter(|_| q.authors.len() == 1).and_then(|a| published.get(a));
            if let Some(crate::published::Use::Notes(ids)) = shown {
                let open = Query { authors: Vec::new(), ..q.clone() };
                if let Some(filter) = open.to_filter(&vars, now).map_err(err)? {
                    out.push(Source { filter: filter.ids(ids.iter().copied()), relays: Vec::new(), only: None });
                }
                continue;
            }
            let ranked = match shown {
                Some(crate::published::Use::People { all, .. }) => Some(all),
                _ => beyond.as_ref().filter(|_| q.authors == [crate::beyond::VARIABLE]).map(|b| &b.all),
            };
            let only = ranked.filter(|_| q.asks_everyone()).cloned();
            let open = only.is_some().then(|| Query { authors: Vec::new(), ..q.clone() });
            if let Some(filter) = open.as_ref().unwrap_or(q).to_filter(&vars, now).map_err(err)? {
                let relays: Vec<RelayUrl> = q.relays.iter().filter_map(|r| RelayUrl::parse(r).ok()).collect();
                out.push(Source { filter, relays, only });
            }
        }
        Ok(out)
    }
}

/// The language a post is written in (ISO 639-3), when it's long enough to
/// tell with confidence. Links, mentions and hashtags are left out first.
pub fn language(event: &Event) -> Option<String> {
    let text: String = event
        .content
        .split_whitespace()
        .filter(|w| !(w.starts_with("http") || w.starts_with("nostr:") || w.starts_with('#') || w.starts_with('@')))
        .collect::<Vec<_>>()
        .join(" ");
    if text.chars().filter(|c| c.is_alphabetic()).count() < 24 {
        return None;
    }
    let info = whatlang::detect(&text)?;
    info.is_reliable().then(|| info.lang().code().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_times() {
        let now = Timestamp::from(100_000_000);
        assert_eq!(resolve_time("7d", now), Some(Timestamp::from(100_000_000 - 7 * 86_400)));
        assert_eq!(resolve_time("2mo", now), Some(Timestamp::from(100_000_000 - 2 * 2_592_000)));
        assert_eq!(resolve_time("now", now), Some(now));
        assert_eq!(resolve_time("123", now), Some(Timestamp::from(123)));
        assert_eq!(resolve_time("5x", now), None);
    }

    #[test]
    fn variables_expand_and_empty_means_nothing() {
        let me = Keys::generate().public_key().to_hex();
        let spec = presets::notes();
        let mut vars = HashMap::new();
        vars.insert("$me".to_string(), vec![me.clone()]);
        vars.insert("$contacts".to_string(), vec![]);
        let f = spec.sources[0].to_filter(&vars, Timestamp::now()).unwrap().unwrap();
        assert_eq!(f.authors.as_ref().unwrap().len(), 1, "$me only");
        vars.remove("$contacts");
        assert!(matches!(spec.sources[0].to_filter(&vars, Timestamp::now()), Err(SpecError::UnknownVariable(_))));
    }

    #[test]
    fn language_and_warning_filters() {
        let k = Keys::generate();
        let note = |c: &str| EventBuilder::new(Kind::TextNote, c).finalize(&k).unwrap();
        let english = note("The relay was down all morning, so I rewrote the reconnect logic and it works now.");
        let spanish =
            note("El relé estuvo caído toda la mañana, así que reescribí la lógica de reconexión y ahora funciona.");
        let short = note("gm https://example.com/a-very-long-link-that-should-not-count-as-words");
        let mut spec = FeedSpec::default();
        spec.filters.languages = vec!["eng".into()];
        assert!(spec.passes(&english));
        assert!(!spec.passes(&spanish), "other languages left out");
        assert!(spec.passes(&short), "too short to tell: kept");
        assert_eq!(language(&spanish).as_deref(), Some("spa"));

        let warned = EventBuilder::new(Kind::TextNote, "spoilers")
            .tag(Tag::parse(["content-warning", "spoilers"]).unwrap())
            .finalize(&k)
            .unwrap();
        let mut spec = FeedSpec::default();
        assert!(spec.passes(&warned), "shown behind the warning by default");
        spec.filters.hide_warned = true;
        assert!(!spec.passes(&warned));
    }

    #[test]
    fn new_fields_round_trip_through_the_form() {
        let mut spec = presets::notes();
        spec.sort = Sort::Trusted;
        spec.filters.languages = vec!["eng".into(), "deu".into()];
        spec.filters.min_zap_sats = 500;
        spec.filters.hide_compromised = true;
        let form = crate::colform::ColumnForm::from_spec(&spec);
        assert_eq!(form.sort, "trusted");
        let back = form.to_spec(None).unwrap();
        assert_eq!(back.sort, Sort::Trusted);
        assert_eq!(back.filters.languages, vec!["eng".to_string(), "deu".to_string()]);
        assert_eq!(back.filters.min_zap_sats, 500);
        assert!(back.filters.hide_compromised);
        // Old specs without these fields still load.
        let old = FeedSpec::from_json(r#"{"title":"x","sort":"recent"}"#).unwrap();
        assert_eq!(old.filters.min_zap_sats, 0);
    }

    #[test]
    fn post_filters() {
        let k = Keys::generate();
        let note = |c: &str| EventBuilder::new(Kind::TextNote, c).finalize(&k).unwrap();
        let reply = EventBuilder::new(Kind::TextNote, "yes")
            .tag(Tag::parse(["e", &"a".repeat(64), "", "root"]).unwrap())
            .finalize(&k)
            .unwrap();
        let mut spec = presets::notes();
        assert!(spec.passes(&note("gm")));
        assert!(!spec.passes(&reply), "replies hidden");
        spec.filters.replies = Replies::Only;
        assert!(spec.passes(&reply) && !spec.passes(&note("gm")));
        spec.filters.replies = Replies::All;
        spec.filters.media_only = true;
        assert!(spec.passes(&note("look https://x.example/a.JPG")) && !spec.passes(&note("text")));
        spec.filters.media_only = false;
        spec.filters.exclude_words = vec!["Airdrop".into()];
        assert!(!spec.passes(&note("free AIRDROP")));
        spec.filters.include_words = vec!["relay".into()];
        assert!(spec.passes(&note("my relay")) && !spec.passes(&note("gm")));
        let json = spec.to_json();
        assert_eq!(FeedSpec::from_json(&json), Some(spec));
    }
}
