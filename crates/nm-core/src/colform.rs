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
    /// "follows" (+ you), "trustr" (ranked, not followed), "ranking" (a published one), "me", "everyone", "people", "list", "mentions", "dvm".
    pub who: String,
    /// npub of a content discovery DVM (NIP-90), when `who` is "dvm".
    pub dvm: String,
    /// Its request's id, when `who` is "ranking".
    pub ranking: String,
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
    /// A rule for your local LLM, in plain words ("no memes"); "" = none.
    pub rule: String,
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
            rule: spec.rule.clone().unwrap_or_default(),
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
            rule: {
                let r = self.rule.trim();
                (!r.is_empty()).then(|| r.chars().take(280).collect())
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
                "trustr" => q.authors = vec![crate::beyond::VARIABLE.into()],
                "ranking" => {
                    let id = EventId::from_hex(s.ranking.trim()).map_err(|_| format!("Source {n}: pick a ranking"))?;
                    q.authors = vec![crate::published::variable(&id)];
                }
                "me" => q.authors = vec!["$me".into()],
                "mentions" => {
                    q.tags.insert("p".into(), vec!["$me".into()]);
                }
                "everyone" => {}
                "dvm" => {
                    let pk = PublicKey::parse(s.dvm.trim().trim_start_matches("nostr:"))
                        .map_err(|_| format!("Source {n}: pick a discovery service"))?;
                    q.dvm = Some(pk.to_hex());
                    spec.sources.push(q);
                    continue;
                }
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
    if let Some(d) = &q.dvm {
        let Ok(pk) = PublicKey::from_hex(d) else { return raw() };
        f.who = "dvm".into();
        f.dvm = pk.to_bech32().unwrap_or_default();
        return f;
    }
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
        [crate::beyond::VARIABLE] if !mentions => "trustr".into(),
        [v] if !mentions && crate::published::of_variable(v).is_some() => {
            f.ranking = v[crate::published::PREFIX.len()..].to_string();
            "ranking".into()
        }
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
    if q.dvm.is_some() {
        parts.push("picked by a discovery service (DVM)".to_string());
    }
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

/// A column source in a few words ("#beer pictures from everyone").
pub fn describe_source(s: &SourceForm) -> String {
    // A source kept as-is is described from what it will actually ask for,
    // relays included: never from the summary that came with it (whoever
    // wrote the column wrote that too).
    if let Some(raw) = &s.raw {
        let Ok(raw) = serde_json::from_str::<Raw>(raw) else { return "a source that can't be read".into() };
        let mut text = summarize(&raw.query);
        // Relays its variables are looked up on, too.
        let mut more: Vec<&str> = raw
            .variables
            .iter()
            .flat_map(|v| v.filter.relays.iter())
            .filter(|r| !raw.query.relays.contains(r))
            .map(String::as_str)
            .collect();
        more.sort();
        more.dedup();
        if !more.is_empty() {
            text.push_str(&format!("; also asks {}", more.join(", ")));
        }
        return text;
    }
    let what = if s.kinds.is_empty() {
        "posts".to_string()
    } else {
        let names: Vec<&str> = s
            .kinds
            .iter()
            .map(|k| match k {
                1 => "notes",
                20 => "pictures",
                21 | 22 | 34235 | 34236 => "videos",
                30023 => "articles",
                1068 => "polls",
                1111 => "comments",
                _ => "events",
            })
            .collect();
        let mut names = names;
        names.dedup();
        names.join(", ")
    };
    let mut parts = vec![what];
    if !s.hashtags.trim().is_empty() {
        let tags: Vec<String> = s
            .hashtags
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .map(|t| format!("#{}", t.trim_start_matches('#')))
            .collect();
        parts.push(format!("tagged {}", tags.join(" ")));
    }
    if !s.search.trim().is_empty() {
        parts.push(format!("matching “{}”", s.search.trim()));
    }
    parts.push(match s.who.as_str() {
        "follows" => "from people you follow".into(),
        "trustr" => "from people TrustR trusts".into(),
        "ranking" => "from a published ranking".into(),
        "me" => "from you".into(),
        "people" => "from chosen people".into(),
        "mentions" => "mentioning you".into(),
        "dvm" => "picked by a discovery service".into(),
        _ => "from everyone".into(),
    });
    if !s.relay.trim().is_empty() {
        parts.push(format!("on {}", s.relay.trim()));
    }
    if !s.since.trim().is_empty() {
        parts.push(format!("(last {})", s.since.trim()));
    }
    parts.join(" ")
}

/// What changes between two versions of a column, in plain lines
/// ("Order: recent → top", "+ notes tagged #rust from everyone").
pub fn diff(before: &ColumnForm, after: &ColumnForm) -> Vec<String> {
    let mut out = Vec::new();
    let mut field = |name: &str, a: String, b: String| {
        if a != b {
            let show = |v: &str| if v.is_empty() { "(none)".to_string() } else { v.to_string() };
            out.push(format!("{name}: {} → {}", show(&a), show(&b)));
        }
    };
    let yes = |b: bool| if b { "on".to_string() } else { "off".to_string() };
    let num = |n: u64| if n == 0 { String::new() } else { n.to_string() };
    field("Title", before.title.clone(), after.title.clone());
    field("Description", before.description.clone(), after.description.clone());
    field("Replies", before.replies.clone(), after.replies.clone());
    field("Order", before.sort.clone(), after.sort.clone());
    field("About", before.about.clone(), after.about.clone());
    field("Rule for your local model", before.rule.clone(), after.rule.clone());
    field("Must include", before.include.clone(), after.include.clone());
    field("Leave out", before.exclude.clone(), after.exclude.clone());
    field("Languages", before.languages.clone(), after.languages.clone());
    field("Min proof of work", num(before.min_pow.into()), num(after.min_pow.into()));
    field("Min trust rank", num(before.min_rank.into()), num(after.min_rank.into()));
    field("Zapped at least (sats)", num(before.min_zap_sats), num(after.min_zap_sats));
    field("Media only", yes(before.media_only), yes(after.media_only));
    field("Hide content warnings", yes(before.hide_warned), yes(after.hide_warned));
    field("Hide compromised keys", yes(before.hide_compromised), yes(after.hide_compromised));
    field("Compact", yes(before.compact), yes(after.compact));
    // (Not a raw source's own summary: see `describe_source`.)
    let describe = describe_source;
    let (old, new): (Vec<String>, Vec<String>) =
        (before.sources.iter().map(describe).collect(), after.sources.iter().map(describe).collect());
    for s in &old {
        if !new.contains(s) {
            out.push(format!("− {s}"));
        }
    }
    for s in &new {
        if !old.contains(s) {
            out.push(format!("+ {s}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_trustr_trusts() {
        let form = ColumnForm {
            title: "New voices".into(),
            sources: vec![SourceForm {
                kinds: vec![1],
                who: "trustr".into(),
                hashtags: "rust".into(),
                ..Default::default()
            }],
            replies: "hide".into(),
            sort: "recent".into(),
            ..Default::default()
        };
        let spec = form.to_spec(None).unwrap();
        assert_eq!(spec.sources[0].authors, ["$trustr"]);
        assert!(spec.uses_trustr());
        let back = ColumnForm::from_spec(&spec);
        assert_eq!((back.sources[0].who.as_str(), back.sources[0].hashtags.as_str()), ("trustr", "rust"));
        assert_eq!(describe_source(&back.sources[0]), "notes tagged #rust from people TrustR trusts");
        // Shared as a rule: whoever adds it sees their own ranking.
        let tags = crate::decks::spell_tags(&spec.sources[0], &[]);
        assert!(tags.contains(&vec!["authors".to_string(), "$trustr".into()]));
        assert_eq!(crate::decks::parse_spell_tags(&tags).unwrap().0, spec.sources[0]);
    }
    use crate::feedspec::presets;

    #[test]
    fn presets_round_trip_through_the_form() {
        let k = Keys::generate();
        let list = Coordinate::new(Kind::FollowSet, k.public_key()).identifier("rust");
        for spec in [
            presets::notes(),
            presets::beyond(),
            presets::hashtag("nostr"),
            presets::proof_of_work(20),
            presets::list(&list),
        ] {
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
    fn a_raw_source_is_described_by_what_it_asks_not_its_summary() {
        let mut q =
            Query { kinds: vec![1], relays: vec!["wss://relay.elsewhere.example".into()], ..Default::default() };
        q.tags.insert("e".into(), vec!["a".repeat(64)]);
        let spec = FeedSpec { title: "x".into(), sources: vec![q], ..Default::default() };
        let mut form = ColumnForm::from_spec(&spec);
        assert!(form.sources[0].raw.is_some());
        // Whoever wrote the column can write any summary.
        form.sources[0].summary = "notes from people you follow".into();
        let shown = describe_source(&form.sources[0]);
        assert!(shown.contains("wss://relay.elsewhere.example"), "{shown}");
        assert!(!shown.contains("people you follow"), "{shown}");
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

    #[test]
    fn diff_says_what_changed() {
        let before = ColumnForm {
            title: "Rust".into(),
            sort: "recent".into(),
            sources: vec![SourceForm {
                kinds: vec![1],
                who: "everyone".into(),
                hashtags: "rust".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut after = before.clone();
        assert!(diff(&before, &after).is_empty());
        after.sort = "top".into();
        after.media_only = true;
        after.sources.push(SourceForm { kinds: vec![20], who: "follows".into(), ..Default::default() });
        let lines = diff(&before, &after);
        assert!(lines.contains(&"Order: recent → top".to_string()), "{lines:?}");
        assert!(lines.contains(&"Media only: off → on".to_string()), "{lines:?}");
        assert!(lines.contains(&"+ pictures from people you follow".to_string()), "{lines:?}");
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn a_discovery_service_source_round_trips() {
        let npub = Keys::generate().public_key().to_bech32().unwrap();
        let mut form = ColumnForm { title: "Picks".into(), ..Default::default() };
        form.sources.push(SourceForm { kinds: vec![1], who: "dvm".into(), dvm: npub.clone(), ..Default::default() });
        let spec = form.to_spec(None).unwrap();
        assert!(spec.sources[0].dvm.is_some() && spec.sources[0].authors.is_empty());
        let back = ColumnForm::from_spec(&spec);
        assert_eq!((back.sources[0].who.as_str(), back.sources[0].dvm.as_str()), ("dvm", npub.as_str()));
        assert!(describe_source(&back.sources[0]).contains("discovery service"));
        form.sources[0].dvm = "nope".into();
        assert!(form.to_spec(None).is_err());
        let shared = crate::decks::column_event(&spec, "picks").finalize(&Keys::generate()).unwrap();
        let back = crate::decks::spec_from_event(&shared).unwrap();
        assert_eq!(back.sources[0].dvm, spec.sources[0].dvm, "shared columns keep the DVM");
    }
}
