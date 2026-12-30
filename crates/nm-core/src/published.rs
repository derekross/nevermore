//! Rankings other people asked TrustR for, as something a column can show:
//! `$ranking:<request id>`. One of people becomes their posts, one of notes
//! those notes. It fills that column and nothing else: who counts as spam,
//! and who you trust, never comes from here. Nothing is signed or sent.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::trustr::{self, KIND_REQUEST, KIND_RESULT, SCOPE, Service};
use crate::{Core, CoreError};

/// What a column writes, before the request's id.
pub const PREFIX: &str = "$ranking:";
/// People asked for by name, and notes shown.
const TOP_PEOPLE: usize = 500;
const TOP_NOTES: usize = 300;
/// Kept of one ranking, best first.
const MOST: usize = 10_000;
/// Rankings kept on disk (the least recently opened go first).
const KEPT: usize = 12;
/// Rankings one column may use.
pub(crate) const MOST_IN_COLUMN: usize = 3;
/// How long the list is good for.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// First pages asked for at once (about 100 kB each), and how many older
/// tries are looked at when the newest has no result.
const BATCH: usize = 8;
const ROUNDS: usize = 3;
/// Rankings looked into for one list.
const MOST_LISTED: usize = 60;
/// Notes asked for at once: relays refuse bigger requests.
const NOTES_AT_ONCE: usize = 80;
/// Which rankings are on disk, last opened last.
const INDEX: &str = "published";

/// The variable for one ranking.
pub fn variable(request: &EventId) -> String {
    format!("{PREFIX}{}", request.to_hex())
}

/// The ranking a variable names.
pub fn of_variable(name: &str) -> Option<EventId> {
    EventId::from_hex(name.strip_prefix(PREFIX)?).ok()
}

/// A ranking you can pick.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub request: EventId,
    pub title: String,
    pub author: PublicKey,
    /// When TrustR published it.
    pub at: u64,
    pub size: usize,
    /// Notes, not people.
    pub notes: bool,
}

/// What a ranking holds, best first.
#[derive(Debug, Clone, PartialEq)]
pub enum Ranked {
    People(Vec<PublicKey>),
    Notes(Vec<EventId>),
}

/// A ranking as a column uses it.
#[derive(Debug, Clone)]
pub(crate) enum Use {
    People { top: Vec<PublicKey>, all: Arc<HashSet<PublicKey>> },
    Notes(Vec<EventId>),
}

#[derive(Serialize, Deserialize)]
struct Saved {
    notes: bool,
    rows: Vec<String>,
}

impl Saved {
    fn of(r: &Ranked) -> Self {
        match r {
            Ranked::People(p) => Self { notes: false, rows: p.iter().map(|k| k.to_hex()).collect() },
            Ranked::Notes(n) => Self { notes: true, rows: n.iter().map(|k| k.to_hex()).collect() },
        }
    }
    fn read(self) -> Ranked {
        match self.notes {
            true => Ranked::Notes(self.rows.iter().filter_map(|r| EventId::from_hex(r).ok()).collect()),
            false => Ranked::People(self.rows.iter().filter_map(|r| PublicKey::from_hex(r).ok()).collect()),
        }
    }
}

#[derive(Default)]
pub(crate) struct Shared {
    list: Mutex<Option<(Instant, Vec<Listed>)>>,
    held: Mutex<HashMap<EventId, Arc<Ranked>>>,
    /// Found to be missing pages or rows: left out of the list.
    broken: Mutex<HashSet<EventId>>,
    /// One is read at a time: two columns of the same one ask once.
    reading: tokio::sync::Mutex<()>,
}

/// The TrustR service a request is addressed to.
fn asked(e: &Event, service: &Service) -> Option<PublicKey> {
    let named = |k: &PublicKey| {
        let hex = k.to_hex();
        e.tags.iter().any(|t| match (t.kind(), t.content()) {
            ("p", Some(v)) => v == hex,
            ("a", Some(v)) => v.split(':').nth(1) == Some(hex.as_str()),
            _ => false,
        })
    };
    [service.key, service.topics].into_iter().find(named)
}

/// What a request is about: its title, its topic, or what it plainly is.
/// Someone else wrote it: one short line.
fn title(e: &Event, service: &Service) -> String {
    let tag = |name: &str, key: Option<&str>| {
        e.tags.iter().map(|t| t.as_slice()).find_map(|t| match key {
            _ if t[0] != name => None,
            Some(k) => (t.get(1).map(String::as_str) == Some(k)).then(|| t.get(2).cloned()).flatten(),
            None => t.get(1).cloned(),
        })
    };
    let said = tag("title", None).or_else(|| tag("option", Some("context"))).unwrap_or_default();
    let line = said.split_whitespace().collect::<Vec<_>>().join(" ");
    if !line.is_empty() {
        return crate::decks::clip(&line, 80);
    }
    let from = tag("config", Some("pov")).or_else(|| tag("option", Some("pov"))).unwrap_or_default();
    match asked(e, service) {
        Some(k) if k == service.topics => "Topic ranking",
        _ if from.is_empty() || PublicKey::parse(&from).is_ok() => "Web of trust",
        _ => "People ranking",
    }
    .into()
}

/// A page's rows: people or notes (whichever the ranking is of), and scores
/// (some are 0).
fn rows<'a>(page: &'a Event, tag: &'a str) -> impl Iterator<Item = (&'a str, f64)> + 'a {
    page.tags.iter().map(|t| t.as_slice()).filter(move |t| t[0] == tag).filter_map(|t| {
        // The request's own `e` has no score.
        let score: f64 = t.get(2)?.parse().ok()?;
        (score.is_finite() && score >= 0.0).then_some((t[1].as_str(), score))
    })
}

/// Whether a result ranks notes (its first page decides). None: neither.
fn of_notes(first: &Event) -> Option<bool> {
    match (rows(first, "p").next(), rows(first, "e").next()) {
        (Some(_), _) => Some(false),
        (None, Some(_)) => Some(true),
        _ => None,
    }
}

/// The whole ranking, best first. None: a page or some rows are missing, or
/// it's empty. `familiar` orders equal scores.
fn assemble(name: &str, pages: &HashMap<String, Event>, familiar: impl Fn(&PublicKey) -> u32) -> Option<Ranked> {
    let first = pages.get(name)?;
    let notes = of_notes(first)?;
    let mut seen = HashSet::new();
    let mut all: Vec<(&str, f64)> = Vec::new();
    for d in trustr::page_names(first, name) {
        all.extend(rows(pages.get(&d)?, if notes { "e" } else { "p" }).filter(|(id, _)| seen.insert(*id)));
    }
    if trustr::stated_total(first).is_some_and(|n| all.len() < n) {
        return None;
    }
    // Nobody trusts these.
    all.retain(|(_, score)| *score > 0.0);
    if all.is_empty() {
        return None;
    }
    // The sort is stable: equal scores stay in the result's order.
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    if notes {
        return Some(Ranked::Notes(all.iter().filter_map(|(id, _)| EventId::from_hex(id).ok()).take(MOST).collect()));
    }
    let mut people: Vec<(PublicKey, f64, u32)> = all
        .iter()
        .filter_map(|(id, score)| PublicKey::from_hex(id).ok().map(|k| (k, *score)))
        .map(|(k, score)| (k, score, familiar(&k)))
        .collect();
    people.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
    Some(Ranked::People(people.into_iter().map(|p| p.0).take(MOST).collect()))
}

/// Tries at the same thing: one author's requests with the same title, to
/// the same service, newest first.
fn grouped(requests: Vec<Event>, service: &Service) -> Vec<Vec<Event>> {
    let mut requests = requests;
    requests.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
    let mut at: HashMap<(PublicKey, PublicKey, String), usize> = HashMap::new();
    let mut out: Vec<Vec<Event>> = Vec::new();
    for e in requests {
        let Some(k) = asked(&e, service) else { continue };
        let key = (e.pubkey, k, title(&e, service).to_lowercase());
        let i = *at.entry(key).or_insert_with(|| {
            out.push(Vec::new());
            out.len() - 1
        });
        out[i].push(e);
    }
    out
}

fn gone() -> CoreError {
    CoreError::RankingGone
}

impl Core {
    /// Rankings anyone asked TrustR for, that have a result: from you and
    /// people you trust first, then the newest.
    pub async fn published_rankings(self: &Arc<Self>) -> Result<Vec<Listed>, CoreError> {
        if let Some((at, list)) = &*self.published.list.lock().expect("not poisoned")
            && at.elapsed() < FRESH
        {
            let broken = self.published.broken.lock().expect("not poisoned");
            return Ok(list.iter().filter(|l| !broken.contains(&l.request)).cloned().collect());
        }
        let service = self.trustr_service();
        let relays = self.trustr_relays(&service).await;
        if relays.is_empty() {
            return Err(gone());
        }
        let me = self.account().await;
        let muted = self.mutes().await.people;
        let client = self.trustr_client(&relays).await;
        let found = client
            .fetch_events(Filter::new().kind(Kind::from(KIND_REQUEST)).limit(1000))
            .timeout(Duration::from_secs(12))
            .await;
        let Ok(found) = found else {
            client.shutdown().await;
            return Err(gone());
        };
        let mut requests: Vec<Event> = found.into_iter().collect();
        // Yours from Nevermore is `$trustr` already.
        requests.retain(|e| {
            let ours = e.tags.identifier().is_some_and(|d| d.starts_with(trustr::NAME));
            e.kind.as_u16() == KIND_REQUEST && !(ours && Some(e.pubkey) == me) && !muted.contains(&e.pubkey)
        });
        let mut groups = grouped(requests, &service);
        // Who asked decides which are looked into, too.
        let mut trust: HashMap<PublicKey, u8> = HashMap::new();
        for g in &groups {
            let who = g[0].pubkey;
            if let std::collections::hash_map::Entry::Vacant(v) = trust.entry(who) {
                let s = self.score(&who).await;
                let rank = if Some(who) == me { 101 } else { s.rank };
                v.insert(if s.flagged_by > 0 { 0 } else { rank });
            }
        }
        groups.sort_by_key(|g| std::cmp::Reverse(trust[&g[0].pubkey]));
        groups.truncate(MOST_LISTED);
        let mut out: Vec<Listed> = Vec::new();
        for round in 0..ROUNDS {
            let tries: Vec<Event> = groups.iter().filter_map(|g| g.get(round).cloned()).collect();
            let mut done: HashSet<EventId> = HashSet::new();
            for batch in tries.chunks(BATCH) {
                for (request, first) in first_pages(&client, &service, batch).await {
                    let (Some(notes), Some(e)) = (of_notes(&first), batch.iter().find(|e| e.id == request)) else {
                        continue;
                    };
                    done.insert(request);
                    out.push(Listed {
                        request,
                        title: title(e, &service),
                        author: e.pubkey,
                        at: first.created_at.as_secs(),
                        size: trustr::stated_total(&first)
                            .unwrap_or_else(|| rows(&first, if notes { "e" } else { "p" }).count()),
                        notes,
                    });
                }
            }
            groups.retain(|g| g.get(round).is_some_and(|e| !done.contains(&e.id)));
        }
        client.shutdown().await;
        out.sort_by_key(|l| std::cmp::Reverse((trust.get(&l.author).copied().unwrap_or(0), l.at)));
        *self.published.list.lock().expect("not poisoned") = Some((Instant::now(), out.clone()));
        Ok(out)
    }

    /// A ranking's rows: kept ones first (a result never changes), else
    /// read whole from TrustR's relays.
    pub async fn published_ranking(self: &Arc<Self>, request: &EventId) -> Result<Arc<Ranked>, CoreError> {
        let held = || self.published.held.lock().expect("not poisoned").get(request).cloned();
        if let Some(r) = held() {
            return Ok(r);
        }
        let _one = self.published.reading.lock().await;
        if let Some(r) = held() {
            return Ok(r);
        }
        let key = format!("{INDEX}:{}", request.to_hex());
        let saved = self.store.value(SCOPE, &key).await.ok().flatten();
        let ranked = match saved.and_then(|s| serde_json::from_str::<Saved>(&s).ok()) {
            Some(s) => s.read(),
            None => {
                let r = self.fetch_published(request).await?;
                if let Ok(json) = serde_json::to_string(&Saved::of(&r))
                    && let Err(e) = self.store.set_value(SCOPE, &key, &json).await
                {
                    tracing::warn!("couldn't keep a ranking: {e}");
                }
                r
            }
        };
        self.note_published(request).await;
        let ranked = Arc::new(ranked);
        self.published.held.lock().expect("not poisoned").insert(*request, ranked.clone());
        Ok(ranked)
    }

    /// Note that a ranking was opened, and drop the ones not opened lately.
    async fn note_published(&self, request: &EventId) {
        let json = self.store.value(SCOPE, INDEX).await.ok().flatten().unwrap_or_default();
        let mut kept: Vec<String> = serde_json::from_str(&json).unwrap_or_default();
        kept.retain(|k| *k != request.to_hex());
        kept.push(request.to_hex());
        while kept.len() > KEPT {
            let _ = self.store.delete_value(SCOPE, &format!("{INDEX}:{}", kept.remove(0))).await;
        }
        if let Ok(json) = serde_json::to_string(&kept) {
            let _ = self.store.set_value(SCOPE, INDEX, &json).await;
        }
    }

    async fn fetch_published(&self, request: &EventId) -> Result<Ranked, CoreError> {
        let service = self.trustr_service();
        let relays = self.trustr_relays(&service).await;
        if relays.is_empty() {
            return Err(gone());
        }
        let client = self.trustr_client(&relays).await;
        let asked_for = client
            .fetch_events(Filter::new().kind(Kind::from(KIND_REQUEST)).id(*request))
            .timeout(Duration::from_secs(10))
            .await;
        let found = asked_for.into_iter().flatten().find(|e| e.id == *request && e.verify().is_ok());
        let mut pages = HashMap::new();
        let mut name = String::new();
        if let Some(e) = &found
            && let Some(key) = asked(e, &service)
        {
            name = e.tags.identifier().unwrap_or_default().to_string();
            let by = Service { key, ..service };
            trustr::fetch_pages(&client, &by, request, &name, &mut pages).await;
        }
        client.shutdown().await;
        let graph = {
            let t = self.trust.read().await;
            t.ready.then(|| t.graph.clone())
        };
        let answered = !pages.is_empty();
        let ranked = tokio::task::spawn_blocking(move || {
            assemble(&name, &pages, |k| graph.as_ref().map_or(0, |g| g.followed_by(k)))
        })
        .await
        .ok()
        .flatten();
        if ranked.is_none() && answered {
            self.published.broken.lock().expect("not poisoned").insert(*request);
        }
        ranked.ok_or_else(gone)
    }

    /// A ranking for a column. Its notes are fetched too, the best now and
    /// the rest while the column opens.
    pub(crate) async fn use_published(self: &Arc<Self>, request: &EventId) -> Result<Use, CoreError> {
        match &*self.published_ranking(request).await? {
            Ranked::People(people) => {
                let muted = self.mutes().await.people;
                let kept: Vec<PublicKey> = people.iter().filter(|k| !muted.contains(k)).copied().collect();
                Ok(Use::People {
                    top: kept.iter().take(TOP_PEOPLE).copied().collect(),
                    all: Arc::new(kept.into_iter().collect()),
                })
            }
            Ranked::Notes(notes) => {
                let ids: Vec<EventId> = notes.iter().take(TOP_NOTES).copied().collect();
                let (now, later) = ids.split_at(ids.len().min(NOTES_AT_ONCE));
                self.fetch_by_ids(now, &[]).await;
                let (core, later) = (self.clone(), later.to_vec());
                tokio::spawn(async move {
                    for some in later.chunks(NOTES_AT_ONCE) {
                        core.fetch_by_ids(some, &[]).await;
                    }
                });
                Ok(Use::Notes(ids))
            }
        }
    }

    /// Where each note stands in the rankings a column shows, above any
    /// count of reactions. Empty: it shows none of notes.
    pub(crate) fn published_places(&self, spec: &crate::FeedSpec) -> HashMap<EventId, i64> {
        const ABOVE: i64 = 1 << 40;
        let held = self.published.held.lock().expect("not poisoned");
        let mut out = HashMap::new();
        for id in spec.rankings() {
            if let Some(Ranked::Notes(notes)) = held.get(&id).map(|r| &**r) {
                for (i, note) in notes.iter().take(TOP_NOTES).enumerate() {
                    let place = ABOVE + (TOP_NOTES - i) as i64;
                    out.entry(*note).and_modify(|p: &mut i64| *p = place.max(*p)).or_insert(place);
                }
            }
        }
        out
    }
}

/// The first page of each request's result, where there is one.
async fn first_pages(client: &Client, service: &Service, requests: &[Event]) -> Vec<(EventId, Event)> {
    let names: Vec<String> = requests.iter().filter_map(|e| e.tags.identifier()).collect();
    if names.is_empty() {
        return Vec::new();
    }
    let filter = Filter::new().kind(Kind::from(KIND_RESULT)).authors([service.key, service.topics]).identifiers(names);
    let found = client.fetch_events(filter).timeout(Duration::from_secs(15)).await;
    let pages: Vec<Event> = found.into_iter().flatten().collect();
    requests
        .iter()
        .filter_map(|r| {
            let (name, key) = (r.tags.identifier()?, asked(r, service)?);
            let first = pages
                .iter()
                .filter(|p| p.tags.identifier().as_ref() == Some(&name) && trustr::is_page(p, &key, &r.id, &name))
                .max_by_key(|p| p.created_at)?;
            Some((r.id, first.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(k: &Keys, kind: u16, at: u64, tags: &[&[&str]]) -> Event {
        EventBuilder::new(Kind::from(kind), "")
            .custom_created_at(Timestamp::from(at))
            .tags(tags.iter().map(|t| Tag::parse(t.iter().copied()).unwrap()))
            .finalize(k)
            .unwrap()
    }

    #[test]
    fn a_ranking_of_notes_pages_by_its_total() {
        let k = Keys::generate();
        let [a, b, c] = [[1u8; 32], [2; 32], [3; 32]].map(EventId::from_byte_array);
        let request = EventId::from_byte_array([9; 32]).to_hex();
        let one = event(
            &k,
            KIND_RESULT,
            1,
            &[
                &["d", "t"],
                &["e", &request],
                &["total", "3"],
                &["page-size", "2"],
                &["e", &a.to_hex(), "0.5", "1"],
                &["e", &b.to_hex(), "1.000000", "1"],
            ],
        );
        let two = event(
            &k,
            KIND_RESULT,
            1,
            &[&["d", "t:2"], &["e", &request], &["total", "3"], &["page-size", "2"], &["e", &c.to_hex(), "0.5", "1"]],
        );
        let mut pages = HashMap::from([("t".to_string(), one)]);
        assert_eq!(assemble("t", &pages, |_| 0), None, "the second page is missing");
        pages.insert("t:2".into(), two);
        assert_eq!(assemble("t", &pages, |_| 0), Some(Ranked::Notes(vec![b, a, c])), "not the request itself");
    }

    #[test]
    fn people_by_score_then_familiar_ones() {
        let k = Keys::generate();
        let [a, b, c] = std::array::from_fn(|_| Keys::generate().public_key());
        let (x, y, z) = (a.to_hex(), b.to_hex(), c.to_hex());
        let page = event(&k, KIND_RESULT, 1, &[&["d", "t"], &["p", &x, "0.9"], &["p", &y, "0.9"], &["p", &z, "1"]]);
        let r = assemble("t", &HashMap::from([("t".to_string(), page)]), |k| u32::from(*k == b));
        assert_eq!(r, Some(Ranked::People(vec![c, b, a])));
        let empty = event(&k, KIND_RESULT, 1, &[&["d", "t"], &["v", "total:0"]]);
        assert_eq!(assemble("t", &HashMap::from([("t".to_string(), empty)]), |_| 0), None);
    }

    #[test]
    fn repeats_are_one_ranking_and_strangers_services_none() {
        let (k, other) = (Keys::generate(), Keys::generate().public_key().to_hex());
        let service = Service::default();
        let (g, s) = (service.key.to_hex(), service.topics.to_hex());
        let ask = |at, to: &str, extra: &[&str]| event(&k, KIND_REQUEST, at, &[&["d", "x"], &["p", to], extra]);
        let groups = grouped(
            vec![
                ask(1, &s, &["option", "context", "Beer"]),
                ask(3, &s, &["option", "context", " beer\n"]),
                ask(2, &g, &["config", "pov", &other]),
                ask(4, &other, &["title", "Not TrustR"]),
            ],
            &service,
        );
        let names: Vec<(String, usize)> = groups.iter().map(|g| (title(&g[0], &service), g.len())).collect();
        assert_eq!(names, [("beer".to_string(), 2), ("Web of trust".into(), 1)]);
        assert_eq!(groups[0][0].created_at.as_secs(), 3, "newest first");
    }

    /// Reads what's published now. `cargo test -p nm-core --lib
    /// real_rankings -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "asks TrustR's real relays"]
    async fn reads_the_real_rankings() {
        let dir = std::env::temp_dir().join(format!("nm-real-rankings-{}", std::process::id()));
        let config = crate::Config {
            paths: crate::Paths { data: dir.clone() },
            relays: Vec::new(),
            discovery_relays: Vec::new(),
        };
        let core = Core::start(config, nm_keyring::Keyring::in_memory()).await.unwrap();
        let t = Instant::now();
        let list = core.published_rankings().await.unwrap();
        println!("{} rankings in {:?}", list.len(), t.elapsed());
        let mut whole = 0;
        for l in &list {
            let t = Instant::now();
            let r = core.published_ranking(&l.request).await;
            let n = r.as_ref().map(|r| match &**r {
                Ranked::People(p) => p.len(),
                Ranked::Notes(n) => n.len(),
            });
            whole += usize::from(r.is_ok());
            println!("{} {:?} notes={} says {} has {n:?} in {:?}", l.at, l.title, l.notes, l.size, t.elapsed());
        }
        let _ = std::fs::remove_dir_all(&dir);
        // Some hold pages of different runs, which don't add up.
        assert!(whole * 2 >= list.len(), "most of the list can be opened");
    }

    #[test]
    fn a_column_of_one_can_be_edited_and_shared() {
        let id = EventId::from_byte_array([7; 32]).to_hex();
        let source = crate::colform::SourceForm {
            kinds: vec![1],
            who: "ranking".into(),
            ranking: id.clone(),
            ..Default::default()
        };
        let mut form = crate::colform::ColumnForm { title: "Beer".into(), sort: "top".into(), ..Default::default() };
        form.sources.push(source.clone());
        let spec = form.to_spec(None).unwrap();
        assert_eq!(spec.rankings().iter().map(|r| r.to_hex()).collect::<Vec<_>>(), [id]);
        assert_eq!(crate::colform::ColumnForm::from_spec(&spec).sources, [source]);
        // An older Nevermore refuses it (a variable nobody defined).
        let tags = crate::decks::spell_tags(&spec.sources[0], &[]);
        assert_eq!(crate::decks::parse_spell_tags(&tags).unwrap().0, spec.sources[0]);
        let odd = vec![vec!["k".into(), "1".into()], vec!["authors".into(), "$ranking:nope".into()]];
        assert!(crate::decks::parse_spell_tags(&odd).is_err());
        form.sources[0].ranking.clear();
        assert!(form.to_spec(None).is_err());
    }

    #[test]
    fn variables_name_a_request() {
        let id = EventId::from_byte_array([7; 32]);
        assert_eq!(of_variable(&variable(&id)), Some(id));
        assert_eq!(of_variable("$ranking:nope"), None);
        assert_eq!(of_variable("$trustr"), None);
    }
}
