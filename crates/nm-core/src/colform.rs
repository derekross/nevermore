//! The column builder's form: a plain, editable shape for a FeedSpec.
//! Anything the form can't express (an imported spell with custom
//! variables, say) is carried through untouched as a "raw" source.

use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::feedspec::{FeedSpec, PostFilters, Query, Replies, Sort, Variable};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceForm {
    pub kinds: Vec<u16>,
    /// "follows" (+ you), "me", "everyone", "people", "list", "mentions".
    pub who: String,
    /// npubs or hex, separated by spaces/commas/newlines.
    pub people: String,
    /// naddr of a follow set (30000) or follow pack (39089).
    pub list: String,
    /// Hashtags, separated by spaces or commas (# optional).
    pub hashtags: String,
    pub search: String,
    /// A relay to ask instead of outbox routing.
    pub relay: String,
    /// "1d", "7d"… empty = no limit.
    pub since: String,
    /// Sources the form can't edit: kept as-is (JSON of query + variables).
    pub raw: Option<String>,
    /// Plain description of a raw source.
    pub summary: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColumnForm {
    pub title: String,
    pub description: String,
    pub sources: Vec<SourceForm>,
    /// "all", "hide", "only".
    pub replies: String,
    pub min_pow: u8,
    pub min_rank: u8,
    pub media_only: bool,
    pub include: String,
    pub exclude: String,
    pub compact: bool,
    /// Semantic filter: what the posts should be about, in plain words
    /// ("" = none). Checked on this computer by a small local model.
    pub about: String,
    /// How close a post must be to `about` (0.1 loose – 0.6 strict; 0 = default).
    pub closeness: f32,
    /// "recent", "top" or "trusted".
    pub sort: String,
    /// Languages to keep, as codes ("eng, spa"); empty = any.
    pub languages: String,
    pub min_zap_sats: u64,
    pub hide_warned: bool,
    pub hide_compromised: bool,
}

fn words(s: &str) -> Vec<String> {
    s.split([',', '\n']).map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect()
}

fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| c == ',' || c.is_whitespace())
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

#[derive(Serialize, Deserialize)]
struct Raw {
    query: Query,
    variables: Vec<Variable>,
}

impl ColumnForm {
    pub fn from_spec(spec: &FeedSpec) -> Self {
        let f = &spec.filters;
        Self {
            title: spec.title.clone(),
            description: spec.description.clone(),
            sources: spec.sources.iter().map(|q| source_form(q, &spec.variables)).collect(),
            replies: match f.replies {
                Replies::All => "all",
                Replies::Hide => "hide",
                Replies::Only => "only",
            }
            .into(),
            min_pow: f.min_pow,
            min_rank: f.min_rank,
            media_only: f.media_only,
            include: f.include_words.join(", "),
            exclude: f.exclude_words.join(", "),
            compact: spec.compact,
            about: spec.ai.as_ref().map(|a| a.description.clone()).unwrap_or_default(),
            closeness: spec.ai.as_ref().map(|a| a.threshold).unwrap_or(0.0),
            sort: match spec.sort {
                Sort::Recent => "recent",
                Sort::Top => "top",
                Sort::Trusted => "trusted",
            }
            .into(),
            languages: f.languages.join(", "),
            min_zap_sats: f.min_zap_sats,
            hide_warned: f.hide_warned,
            hide_compromised: f.hide_compromised,
        }
    }

    /// The spec, or what's wrong with the form.
    pub fn to_spec(&self, ai: Option<crate::feedspec::AiFilter>) -> Result<FeedSpec, String> {
        let title = self.title.trim();
        if title.is_empty() {
            return Err("Give the column a name".into());
        }
        if self.sources.is_empty() {
            return Err("Add at least one source".into());
        }
        let mut spec = FeedSpec {
            title: title.chars().take(80).collect(),
            description: self.description.trim().chars().take(280).collect(),
            filters: PostFilters {
                replies: match self.replies.as_str() {
                    "hide" => Replies::Hide,
                    "only" => Replies::Only,
                    _ => Replies::All,
                },
                min_pow: self.min_pow.min(40),
                min_rank: self.min_rank.min(100),
                media_only: self.media_only,
                include_words: words(&self.include),
                exclude_words: words(&self.exclude),
                languages: tokens(&self.languages)
                    .into_iter()
                    .map(|l| l.to_lowercase())
                    .filter(|l| l.len() == 3 && l.chars().all(|c| c.is_ascii_lowercase()))
                    .collect(),
                min_zap_sats: self.min_zap_sats.min(10_000_000),
                hide_warned: self.hide_warned,
                hide_compromised: self.hide_compromised,
            },
            sort: match self.sort.as_str() {
                "top" => Sort::Top,
                "trusted" => Sort::Trusted,
                _ => Sort::Recent,
            },
            compact: self.compact,
            // The form's "about" decides; examples saved before are kept.
            ai: {
                let about = self.about.trim();
                (!about.is_empty()).then(|| crate::feedspec::AiFilter {
                    description: about.chars().take(500).collect(),
                    examples: ai.map(|a| a.examples).unwrap_or_default(),
                    threshold: if self.closeness > 0.0 { self.closeness.clamp(0.1, 0.8) } else { 0.0 },
                })
            },
            ..Default::default()
        };
        for (i, s) in self.sources.iter().enumerate() {
            if let Some(raw) = &s.raw {
                let raw: Raw = serde_json::from_str(raw).map_err(|_| "a source couldn't be read".to_string())?;
                spec.sources.push(raw.query);
                for v in raw.variables {
                    if !spec.variables.iter().any(|x| x.name == v.name) {
                        spec.variables.push(v);
                    }
                }
                continue;
            }
            let n = i + 1;
            let mut q = Query { kinds: s.kinds.clone(), ..Default::default() };
            if q.kinds.is_empty() {
                return Err(format!("Source {n}: pick at least one kind of post"));
            }
            match s.who.as_str() {
                "follows" | "" => q.authors = vec!["$contacts".into(), "$me".into()],
                "me" => q.authors = vec!["$me".into()],
                "mentions" => {
                    q.tags.insert("p".into(), vec!["$me".into()]);
                }
                "everyone" => {}
                "people" => {
                    for p in tokens(&s.people) {
                        let pk = PublicKey::parse(p.trim_start_matches("nostr:"))
                            .map_err(|_| format!("Source {n}: “{p}” isn't an npub"))?;
                        q.authors.push(pk.to_hex());
                    }
                    if q.authors.is_empty() {
                        return Err(format!("Source {n}: add at least one person"));
                    }
                }
                "list" => {
                    let link = s.list.trim().trim_start_matches("nostr:");
                    let c = Nip19Coordinate::from_bech32(link)
                        .map_err(|_| format!("Source {n}: paste the list's naddr"))?;
                    if !matches!(c.coordinate.kind.as_u16(), 30000 | 39089 | 3) {
                        return Err(format!("Source {n}: that address isn't a follow set or follow pack"));
                    }
                    let var = format!("$list{n}");
                    q.authors = vec![var.clone()];
                    let mut filter = Query {
                        kinds: vec![c.coordinate.kind.as_u16()],
                        authors: vec![c.coordinate.public_key.to_hex()],
                        ..Default::default()
                    };
                    if !c.coordinate.identifier.is_empty() {
                        filter.tags.insert("d".into(), vec![c.coordinate.identifier.clone()]);
                    }
                    spec.variables.push(Variable { name: var, extract: "p".into(), filter });
                }
                other => return Err(format!("Source {n}: unknown source “{other}”")),
            }
            let tags: Vec<String> = tokens(&s.hashtags)
                .into_iter()
                .map(|t| t.trim_start_matches('#').to_lowercase())
                .filter(|t| !t.is_empty())
                .collect();
            if !tags.is_empty() {
                q.tags.insert("t".into(), tags);
            }
            if !s.search.trim().is_empty() {
                q.search = Some(s.search.trim().to_string());
            }
            if !s.relay.trim().is_empty() {
                let r = s.relay.trim();
                if !r.starts_with("wss://") || RelayUrl::parse(r).is_err() {
                    return Err(format!("Source {n}: relays must start with wss://"));
                }
                q.relays = vec![r.to_string()];
            }
            if !s.since.trim().is_empty() {
                if crate::feedspec::resolve_time(s.since.trim(), Timestamp::now()).is_none() {
                    return Err(format!("Source {n}: “{}” isn't a time like 7d or 12h", s.since.trim()));
                }
                q.since = Some(s.since.trim().to_string());
            }
            if s.who == "everyone"
                && q.tags.is_empty()
                && q.search.is_none()
                && q.relays.is_empty()
                && q.since.is_none()
            {
                return Err(format!("Source {n}: “everyone” needs a hashtag, search words, a relay or a time limit"));
            }
            spec.sources.push(q);
        }
        Ok(spec)
    }
}

fn source_form(q: &Query, vars: &[Variable]) -> SourceForm {
    let raw = || {
        let used = q.variables();
        let variables: Vec<Variable> = vars.iter().filter(|v| used.contains(&v.name)).cloned().collect();
        SourceForm {
            kinds: q.kinds.clone(),
            raw: Some(serde_json::to_string(&Raw { query: q.clone(), variables }).expect("serializes")),
            summary: summarize(q),
            ..Default::default()
        }
    };
    let mut f = SourceForm { kinds: q.kinds.clone(), ..Default::default() };
    let other_tags = q.tags.keys().any(|k| k != "t" && k != "p");
    if other_tags || q.limit.is_some() || q.relays.len() > 1 {
        return raw();
    }
    let authors: Vec<&str> = q.authors.iter().map(String::as_str).collect();
    let mentions = q.tags.get("p").is_some_and(|p| p == &["$me"]);
    if q.tags.contains_key("p") && !mentions {
        return raw();
    }
    f.who = match authors.as_slice() {
        [] if mentions => "mentions".into(),
        [] => "everyone".into(),
        ["$contacts", "$me"] | ["$me", "$contacts"] | ["$contacts"] if !mentions => "follows".into(),
        ["$me"] if !mentions => "me".into(),
        [v] if v.starts_with("$list") && !mentions => {
            let Some(var) = vars.iter().find(|x| x.name == *v) else { return raw() };
            let (Some(kind), Some(author)) = (var.filter.kinds.first(), var.filter.authors.first()) else {
                return raw();
            };
            let Ok(pk) = PublicKey::from_hex(author) else { return raw() };
            let d = var.filter.tags.get("d").and_then(|d| d.first()).cloned().unwrap_or_default();
            let coord = Coordinate::new(Kind::from(*kind), pk).identifier(d);
            f.list = Nip19Coordinate::new(coord, Vec::<RelayUrl>::new()).to_bech32().unwrap_or_default();
            "list".into()
        }
        list if !mentions && list.iter().all(|a| PublicKey::from_hex(a).is_ok()) => {
            f.people = list
                .iter()
                .filter_map(|a| PublicKey::from_hex(a).ok()?.to_bech32().ok())
                .collect::<Vec<_>>()
                .join("\n");
            "people".into()
        }
        _ => return raw(),
    };
    f.hashtags = q.tags.get("t").map(|t| t.join(", ")).unwrap_or_default();
    f.search = q.search.clone().unwrap_or_default();
    f.relay = q.relays.first().cloned().unwrap_or_default();
    f.since = q.since.clone().unwrap_or_default();
    f
}

/// One line describing a query, for sources the form can't edit.
pub fn summarize(q: &Query) -> String {
    let mut parts = Vec::new();
    if !q.kinds.is_empty() {
        parts.push(format!("kinds {}", q.kinds.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")));
    }
    if !q.authors.is_empty() {
        let shown: Vec<String> = q
            .authors
            .iter()
            .take(2)
            .map(|a| if a.starts_with('$') { a.clone() } else { format!("{}…", &a[..8.min(a.len())]) })
            .collect();
        parts.push(format!(
            "by {}{}",
            shown.join(", "),
            if q.authors.len() > 2 { format!(" +{}", q.authors.len() - 2) } else { String::new() }
        ));
    }
    for (k, v) in &q.tags {
        parts.push(format!("#{k}: {}", v.join(", ")));
    }
    if let Some(s) = &q.search {
        parts.push(format!("search “{s}”"));
    }
    if !q.relays.is_empty() {
        parts.push(format!("on {}", q.relays.join(", ")));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feedspec::presets;

    #[test]
    fn presets_round_trip_through_the_form() {
        let k = Keys::generate();
        let list = Coordinate::new(Kind::FollowSet, k.public_key()).identifier("rust");
        for spec in [presets::notes(), presets::hashtag("nostr"), presets::proof_of_work(20), presets::list(&list)] {
            let form = ColumnForm::from_spec(&spec);
            assert!(form.sources.iter().all(|s| s.raw.is_none()), "{form:?}");
            let mut back = form.to_spec(None).unwrap();
            // The form names list variables by position.
            for (a, b) in back.variables.iter_mut().zip(&spec.variables) {
                a.name = b.name.clone();
            }
            for (q, orig) in back.sources.iter_mut().zip(&spec.sources) {
                if orig.authors.first().is_some_and(|a| a.starts_with("$list")) {
                    q.authors = orig.authors.clone();
                }
            }
            assert_eq!(back, spec);
        }
    }

    #[test]
    fn unusual_sources_pass_through_untouched() {
        let mut q = Query { kinds: vec![1], ..Default::default() };
        q.tags.insert("e".into(), vec!["a".repeat(64)]);
        q.limit = Some(20);
        let spec = FeedSpec { title: "x".into(), sources: vec![q.clone()], ..Default::default() };
        let form = ColumnForm::from_spec(&spec);
        assert!(form.sources[0].raw.is_some());
        assert!(form.sources[0].summary.contains("#e"));
        assert_eq!(form.to_spec(None).unwrap().sources, vec![q]);
    }

    #[test]
    fn form_errors_are_specific() {
        let mut form = ColumnForm { title: "T".into(), ..Default::default() };
        assert!(form.to_spec(None).unwrap_err().contains("source"));
        form.sources.push(SourceForm { kinds: vec![1], who: "everyone".into(), ..Default::default() });
        assert!(form.to_spec(None).unwrap_err().contains("everyone"));
        form.sources[0].hashtags = "#Rust, nostr".into();
        let spec = form.to_spec(None).unwrap();
        assert_eq!(spec.sources[0].tags["t"], vec!["rust", "nostr"]);
        form.sources[0].relay = "ws://evil".into();
        assert!(form.to_spec(None).is_err());
        form.sources[0].relay = String::new();
        form.sources[0].who = "people".into();
        form.sources[0].people = "npub-nope".into();
        assert!(form.to_spec(None).unwrap_err().contains("npub"));
    }
}
