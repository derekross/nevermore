//! TrustR: a ranking of people from your point of view. You sign one public
//! request (a TSM kind 37572 to its GrapeRank service); it reads public
//! follows, mutes and reports outward from you and publishes the ranked
//! result (kind 37573, a thousand people a page). Nevermore reads the whole
//! result, not TrustR's NIP-85 cards: those stop at a thousand people.
//!
//! Only a result for your own request is used, and only once all of it is
//! here, so a refresh that fails keeps the ranking you had. Each account's
//! ranking stays in the encrypted store.
//!
//! TrustR runs each signed request once, so a refresh is a new request. You
//! can let Nevermore send those on a schedule (off until you turn it on, for
//! this account on this device): it then skips its own question, for this one
//! request and nothing else, and your signer still decides. When one is due,
//! a request another of your devices sent lately is used instead of a new one.
//!
//! Which relays it uses comes from its own signed announcement (kind 37570),
//! so it can move. Its key can't change that way: whoever could name a new one
//! could rank people in its place.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::describe::Change;
use crate::{Core, CoreError, CoreEvent};

pub const KIND_ANNOUNCEMENT: u16 = 37570;
pub const KIND_REQUEST: u16 = 37572;
pub const KIND_RESULT: u16 = 37573;
const KIND_NOTE: u16 = 7000;

/// TrustR's GrapeRank service, and the relays it announced when this was
/// written: where its announcement is looked for, and used until one is found.
const GRAPERANK: &str = "9331ff6ecb651162f64ff1a54f8b69f82d72cb93b979bf4635b59b989ec543ae";
/// Its service that ranks notes by topic.
const TOPICS: &str = "68bb72c016397a902d087a7ad594e9e10c070bc3158d0af77d708d006ff6a2f4";
const RELAYS: &[&str] = &["wss://relay.trustr.ing", "wss://relay.primal.net"];

/// Offer a refresh once a ranking is this many days old.
const STALE_DAYS: u64 = 7;
/// How often it can refresh by itself, in days.
const EVERY: std::ops::RangeInclusive<u32> = 7..=90;
/// How often to see whether a refresh is due (nothing is asked of any relay
/// until one is). Short, as a timer stands still while a computer sleeps.
const TICK: Duration = Duration::from_secs(30 * 60);
/// What Nevermore's requests are called, before the random part.
pub(crate) const NAME: &str = "nevermore-wot-";
/// A thousand people each: far more than any result so far (55).
const MOST_PAGES: usize = 200;
/// The lowest rank asked for, out of 100.
const LEAST: f64 = 5.0;
/// The most relays taken from its announcement.
const MOST_RELAYS: usize = 5;
/// Where rankings and unfinished requests are kept, by account.
pub(crate) const SCOPE: &str = "trustr";
/// Its relays as last announced, in that scope.
const RELAYS_KEY: &str = "relays";
/// Back on screen: how long connections get before a refresh may start (one
/// that fails for lack of them isn't tried again for a day).
const SETTLE_IN: Duration = Duration::from_secs(5);

/// Who ranks, where, and how patient to be. Tests stand in for all of it.
#[derive(Debug, Clone)]
pub struct Service {
    pub key: PublicKey,
    /// The one that ranks notes by topic.
    pub topics: PublicKey,
    pub relays: Vec<RelayUrl>,
    /// How often to look for news.
    pub look: Duration,
    /// No sign of life within this: it didn't take the request.
    pub pickup: Duration,
    /// It started, then said nothing for this long.
    pub quiet: Duration,
    /// It says it's finished: how long its pages may take to show up.
    pub settle: Duration,
    /// Seconds in a day.
    pub day: u64,
}

impl Default for Service {
    fn default() -> Self {
        Self {
            key: PublicKey::from_hex(GRAPERANK).expect("a valid key"),
            topics: PublicKey::from_hex(TOPICS).expect("a valid key"),
            relays: RELAYS.iter().filter_map(|r| RelayUrl::parse(r).ok()).collect(),
            look: Duration::from_secs(4),
            pickup: Duration::from_secs(90),
            quiet: Duration::from_secs(6 * 60),
            settle: Duration::from_secs(45),
            day: 86_400,
        }
    }
}

/// A finished ranking, for one account.
#[derive(Debug, Clone)]
pub struct Ranking {
    pub owner: PublicKey,
    /// When TrustR published it.
    pub at: u64,
    /// 1–100. Anyone below the request's minimum isn't in it.
    pub ranks: HashMap<PublicKey, u8>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    at: u64,
    ranks: HashMap<String, u8>,
}

impl Ranking {
    fn to_json(&self) -> serde_json::Result<String> {
        let ranks = self.ranks.iter().map(|(k, r)| (k.to_hex(), *r)).collect();
        serde_json::to_string(&Saved { at: self.at, ranks })
    }
}

/// A request that was sent and has no result here yet.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pending {
    request: String,
    name: String,
    at: u64,
}

/// Refreshing by itself: kept for an account while it's on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Auto {
    every_days: u32,
    /// When a refresh was last tried here.
    tried: u64,
    /// The last request that came to nothing, so it isn't waited for again.
    failed: String,
}

impl Auto {
    /// When the next refresh is due: once the ranking is old enough, and a
    /// day after the last try at the soonest.
    fn next(&self, ranked: u64, day: u64) -> u64 {
        let tried = if self.tried == 0 { 0 } else { self.tried + day };
        (ranked + u64::from(self.every_days) * day).max(tried)
    }
}

/// What the settings screen shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// A ranking is in use.
    pub on: bool,
    pub people: usize,
    /// When it was made (unix seconds).
    pub at: u64,
    /// Old enough to offer a refresh.
    pub stale: bool,
    pub working: bool,
    /// How it's going, in plain words.
    pub step: String,
    /// Why the last try didn't work.
    pub error: String,
    /// A request was sent and may still finish: it can be looked for again
    /// without signing anything.
    pub waiting: bool,
    /// It refreshes by itself, this often, next at (unix seconds).
    pub auto: bool,
    pub every_days: u32,
    pub next: u64,
}

#[derive(Default)]
pub(crate) struct Shared {
    service: std::sync::RwLock<Service>,
    /// Goes up whenever a try starts or is called off; a try whose number
    /// has passed stops at its next step and changes nothing.
    run: AtomicU64,
    /// The last try you called off yourself: its request isn't waited for
    /// again (one interrupted by switching accounts is).
    cancelled: AtomicU64,
    /// How often TrustR was turned off. Read before loading or saving a
    /// ranking and again when it's put to use: one from before that stays out.
    off: AtomicU64,
    /// The app is back on screen: see whether a refresh is due.
    pub(crate) back: Arc<tokio::sync::Notify>,
    now: std::sync::Mutex<Now>,
    /// Whose saved ranking has been read (or found missing). Until then
    /// nobody can say a refresh is due.
    loaded: std::sync::Mutex<Option<PublicKey>>,
}

#[derive(Default, Clone)]
struct Now {
    owner: Option<PublicKey>,
    working: bool,
    step: String,
    error: String,
}

/// The request: your follows three steps out bring people in; mutes and
/// reports weigh against them. The same settings TrustR's Discovery uses
/// for real networks (its gentler ones tie half of them at the top).
fn request_tags(service: &PublicKey, me: &PublicKey, name: &str) -> Vec<Tag> {
    let who = |more: serde_json::Value| {
        let mut p = serde_json::json!({"actorType": "pubkey", "subjectType": "p", "value": 0, "confidence": 0.5});
        for (k, v) in more.as_object().into_iter().flatten() {
            p[k] = v.clone();
        }
        p
    };
    let interpreters = serde_json::json!([
        {"id": "nostr-3", "iterate": 3, "params": who(serde_json::json!({"value": 1}))},
        {"id": "nostr-10000", "params": who(serde_json::json!({}))},
        {"id": "nostr-1984", "params": who(serde_json::json!({
            "nudity": 0, "malware": 0, "profanity": 0, "illegal": 0, "spam": 0, "impersonation": 0, "other": 0
        }))},
    ])
    .to_string();
    let (service, me) = (service.to_hex(), me.to_hex());
    let tags: &[&[&str]] = &[
        &["d", name],
        &["title", "Web of trust"],
        &["p", &service],
        &["k", "37573"],
        &["config", "type", "pubkey"],
        &["config", "pov", &me],
        &["config", "minrank", "0.05"],
        &["config", "attenuation", "0.5"],
        &["config", "rigor", "0.9"],
        &["config", "precision", "0.00001"],
        &["config", "prune_minimum", "0.5"],
        &["config", "prune_max_actors", "30000"],
        &["config", "interpreters", &interpreters],
    ];
    tags.iter().map(|t| Tag::parse(t.iter().copied()).expect("tags with names")).collect()
}

/// One of TrustR's progress notes (kind 7000).
#[derive(Debug, PartialEq)]
enum Note {
    Failed(String),
    Payment,
    Finished { empty: bool },
    Working(Option<String>),
}

fn read_note(e: &Event) -> Note {
    let status = e.tags.iter().find(|t| t.kind() == "status").map(|t| t.as_slice());
    let part = |i: usize| status.and_then(|s| s.get(i)).map(String::as_str).unwrap_or_default();
    let said = if part(2).is_empty() { e.content.as_str() } else { part(2) };
    match part(1) {
        "error" => {
            let why: String = said.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
            Note::Failed(if why.is_empty() { "no reason given".into() } else { why })
        }
        "payment-required" => Note::Payment,
        // Earlier steps report "success" too; only the closing notes count.
        "success" if said.starts_with("Request ") && said.to_lowercase().contains("complete") => {
            Note::Finished { empty: said.contains(" 0 output") || said.contains(" 0 rankings") }
        }
        _ => Note::Working(explain(said)),
    }
}

/// A progress note in plain words, when it says something worth showing.
fn explain(said: &str) -> Option<String> {
    let number = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok();
    if let Some(rest) = said.strip_prefix("Interpreter nostr-") {
        let what = match number(rest)? {
            3 => "follows",
            10000 => "mutes",
            1984 => "reports",
            _ => return None,
        };
        let people = number(rest.split_once(": ")?.1)?;
        return Some(format!("Reading {what} from {people} people"));
    }
    if let Some(rest) = said.split("Output page ").nth(1) {
        return Some(format!("Publishing page {} of {}", number(rest)?, number(rest.split_once('/')?.1)?));
    }
    said.starts_with("Calculat").then(|| "Calculating scores".into())
}

/// How far TrustR's calculator got: (settled, still being scored), summed
/// over "DOS 1: 6752 converged, 2853 calculating, avg rank 0.0003; DOS 2: …".
fn calculated(said: &str) -> Option<(u64, u64)> {
    let mut sum = (0, 0);
    for part in said.strip_prefix("Calculator iteration: ")?.split("; ") {
        let mut counts = part.split_once(": ")?.1.split(", ");
        sum.0 += counts.next()?.strip_suffix(" converged")?.parse::<u64>().ok()?;
        sum.1 += counts.next()?.strip_suffix(" calculating")?.parse::<u64>().ok()?;
    }
    Some(sum)
}

/// TrustR leaves out everyone it hadn't settled when it stopped, and calls
/// that a success. Runs that work settle nearly everyone; ones that stopped
/// early (seen December 2026: 40 people instead of 39,455) most of them not.
fn stopped_early((settled, left): (u64, u64)) -> bool {
    left > settled
}

/// Is a new ranking too small to be a whole one? TrustR's own account of how
/// far it got (above) is only as good as its wording, and may be gone by the
/// time the result is read, so the size has to make sense too: next to the
/// ranking you have, or for a first one, next to how many people you follow.
fn too_small(new: usize, had: Option<usize>, follows: usize) -> bool {
    match had {
        Some(had) => had >= 100 && new < had / 2,
        None => follows >= 50 && new < follows / 2,
    }
}

/// The relays in its announcement that carry requests and results. The one
/// it names beside a `p` tag serves its search (kind 7570) and has neither.
fn announced_relays(e: &Event) -> Vec<RelayUrl> {
    let tags = || e.tags.iter().map(|t| t.as_slice());
    let search: Vec<RelayUrl> =
        tags().filter(|t| t[0] == "p").filter_map(|t| RelayUrl::parse(t.get(2)?).ok()).collect();
    let mut out: Vec<RelayUrl> = Vec::new();
    for relay in tags().filter(|t| t[0] == "r").filter_map(|t| RelayUrl::parse(t.get(1)?).ok()) {
        if crate::network::public_relay(&relay) && !search.contains(&relay) && !out.contains(&relay) {
            out.push(relay);
        }
    }
    out.truncate(MOST_RELAYS);
    out
}

/// Is this a page of the result of *this* request? Results are stored under
/// the service's key and the request's name, which anyone may reuse, so the
/// request's id is what counts.
pub(crate) fn is_page(e: &Event, service: &PublicKey, request: &EventId, name: &str) -> bool {
    e.kind.as_u16() == KIND_RESULT
        && e.pubkey == *service
        && e.tags.iter().any(|t| t.kind() == "e" && t.content() == Some(request.to_hex().as_str()))
        && e.tags.identifier().is_some_and(|d| d == name || d.strip_prefix(name).is_some_and(|r| r.starts_with(':')))
        && e.verify().is_ok()
}

/// The names of all pages, from the first one (`["v", "page:1", "[…]"]`).
pub(crate) fn page_names(first: &Event, name: &str) -> Vec<String> {
    let listed: Vec<String> = first
        .tags
        .iter()
        .map(|t| t.as_slice())
        .find(|t| t[0] == "v" && t.get(1).is_some_and(|v| v.starts_with("page:")))
        .and_then(|t| serde_json::from_str(t.get(2)?).ok())
        .unwrap_or_else(|| {
            // Topic results don't list them, only how many rows there are.
            let size = number(first, "page-size").filter(|s| *s > 0);
            let pages = number(first, "total").zip(size).map_or(1, |(total, size)| total.div_ceil(size));
            (2..=pages.min(MOST_PAGES)).map(|n| format!("{name}:{n}")).collect()
        });
    let mut seen = HashSet::from([name.to_string()]);
    let mut out = vec![name.to_string()];
    for d in listed {
        if d.strip_prefix(name).is_some_and(|r| r.starts_with(':')) && seen.insert(d.clone()) {
            out.push(d);
        }
    }
    out
}

/// How many people the result says it holds.
pub(crate) fn stated_total(first: &Event) -> Option<usize> {
    let listed = first.tags.iter().find_map(|t| {
        let t = t.as_slice();
        (t[0] == "v").then(|| t.get(1)?.strip_prefix("total:")?.parse().ok()).flatten()
    });
    listed.or_else(|| number(first, "total"))
}

/// A tag that holds a number.
fn number(e: &Event, tag: &str) -> Option<usize> {
    e.tags.iter().find(|t| t.kind() == tag)?.content()?.parse().ok()
}

/// The people on a page, with their scores as written: `["p", key, "0.68"]`.
/// Other `p` tags (who asked) carry no number.
fn rows(page: &Event) -> impl Iterator<Item = (PublicKey, f64)> + '_ {
    page.tags.iter().filter(|t| t.kind() == "p").filter_map(|t| {
        let t = t.as_slice();
        let score: f64 = t.get(2)?.parse().ok()?;
        if !score.is_finite() || score <= 0.0 {
            return None;
        }
        Some((PublicKey::from_hex(t.get(1)?).ok()?, score))
    })
}

/// What a full score is, going by the highest one in the whole ranking.
/// TrustR sends 0 to 1 (December 2026), its standard says 0 to 100, and
/// nothing in a result tells which. `None` when it's neither: a best score
/// between 1 and [`LEAST`], or over 100.
fn full_score(highest: f64) -> Option<f64> {
    match highest {
        h if h <= 1.0 => Some(1.0),
        h if (LEAST..=100.0).contains(&h) => Some(100.0),
        _ => None,
    }
}

/// The whole ranking, or `None` while any of it is missing. The highest score
/// is the error when it fits neither scale.
fn assemble(owner: PublicKey, name: &str, pages: &HashMap<String, Event>) -> Result<Option<Ranking>, f64> {
    let Some(first) = pages.get(name) else { return Ok(None) };
    let mut scores = HashMap::new();
    for d in page_names(first, name) {
        let Some(page) = pages.get(&d) else { return Ok(None) };
        scores.extend(rows(page));
    }
    if stated_total(first).is_some_and(|n| scores.len() < n) {
        return Ok(None);
    }
    // One scale for all of it: a page of low scores looks like the other one.
    let highest = scores.values().copied().fold(0.0, f64::max);
    let full = full_score(highest).ok_or(highest)?;
    // The request's minimum is written for 0 to 1. Out of 100 it lets nearly
    // everyone in, so it's applied here.
    let ranks = scores
        .into_iter()
        .filter(|(_, score)| full == 1.0 || *score >= LEAST)
        .map(|(who, score)| (who, (score / full * 100.0).round().clamp(1.0, 100.0) as u8))
        .collect();
    Ok(Some(Ranking { owner, at: first.created_at.as_secs(), ranks }))
}

/// How a new ranking compares with the NIP-85 ranks known this session, over
/// the same people: (both score them, only TrustR, only NIP-85, the two
/// disagree about `cutoff`).
fn compare(ranking: &HashMap<PublicKey, u8>, nip85: &HashMap<PublicKey, u8>, cutoff: u8) -> [usize; 4] {
    let mut out = [0; 4];
    for (who, theirs) in nip85 {
        let ours = ranking.get(who).copied().unwrap_or(0);
        match (ours > 0, *theirs > 0) {
            (true, true) => out[0] += 1,
            (true, false) => out[1] += 1,
            (false, true) => out[2] += 1,
            (false, false) => continue,
        }
        if (ours >= cutoff) != (*theirs >= cutoff) {
            out[3] += 1;
        }
    }
    out
}

fn trouble(e: impl std::fmt::Display) -> CoreError {
    CoreError::Publish(e.to_string())
}

impl Core {
    /// Point at another service (tests).
    #[doc(hidden)]
    pub fn set_trustr_service(&self, service: Service) {
        *self.trustr.service.write().expect("not poisoned") = service;
    }

    /// How TrustR stands for the signed-in account.
    pub async fn trustr_status(&self) -> Status {
        let Some(me) = self.account().await else { return Status::default() };
        let mut out = Status::default();
        if let Some(r) = self.trust.read().await.trustr.as_ref().filter(|r| r.owner == me) {
            out.on = true;
            out.people = r.ranks.len();
            out.at = r.at;
        }
        let day = self.trustr_service().day;
        let mut stale_days = STALE_DAYS;
        if let Some(auto) = self.trustr_auto(&me).await {
            out.auto = true;
            out.every_days = auto.every_days;
            out.next = auto.next(out.at, day);
            // By itself, it's only worth a word once that hasn't worked.
            stale_days = u64::from(auto.every_days) + 2;
        }
        out.stale = out.on && Timestamp::now().as_secs().saturating_sub(out.at) > stale_days * day;
        {
            let now = self.trustr.now.lock().expect("not poisoned");
            if now.owner == Some(me) {
                out.working = now.working;
                out.step = now.step.clone();
                out.error = now.error.clone();
            }
        }
        out.waiting = !out.working && self.trustr_pending(&me).await.is_some();
        out
    }

    /// Ask TrustR to rank people from your point of view: the first time, or
    /// to refresh. Your app asks you first, then your signer signs. Returns
    /// once the request is sent; the result is waited for in the background.
    pub async fn ask_trustr(self: &Arc<Self>) -> Result<(), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let run = self
            .trustr_begin(me, "Looking up TrustR")
            .ok_or_else(|| CoreError::Publish("TrustR is already working on a ranking for you".into()))?;
        self.learn_trustr_relays().await;
        self.start_trustr(me, run, true).await
    }

    /// Send a request and wait for its result in the background.
    async fn start_trustr(self: &Arc<Self>, me: PublicKey, run: u64, ask: bool) -> Result<(), CoreError> {
        match self.send_trustr_request(me, run, ask).await {
            Ok(pending) => {
                self.trustr_say(run, "Sent. Waiting for TrustR");
                self.spawn_trustr_wait(run, me, pending, false);
                Ok(())
            }
            Err(e) => {
                let why = if matches!(e, CoreError::Cancelled) { String::new() } else { e.to_string() };
                self.trustr_end(run, why);
                Err(e)
            }
        }
    }

    /// `ask`: Nevermore's own question first. Only the schedule goes without:
    /// turning it on was the answer.
    async fn send_trustr_request(self: &Arc<Self>, me: PublicKey, run: u64, ask: bool) -> Result<Pending, CoreError> {
        let service = self.trustr_service();
        let relays = self.trustr_relays(&service).await;
        if relays.is_empty() {
            return Err(CoreError::Publish("TrustR's relays are in your blocked relays".into()));
        }
        let hosts: Vec<&str> =
            relays.iter().map(|r| r.as_str().split("://").last().unwrap_or_default().trim_end_matches('/')).collect();
        let change = Change {
            title: "Ask TrustR to rank people?".into(),
            lines: vec![
                format!("Signs a public request and sends it to {}", hosts.join(" and ")),
                "TrustR reads public follows, mutes and reports, up to three steps from you".into(),
                "The ranking it publishes from your point of view is public too".into(),
            ],
            confirm: true,
        };
        if ask {
            self.trustr_say(run, "Waiting for your approval");
        }
        if (ask && !self.confirm(change).await) || !self.trustr_current(run, &me).await {
            return Err(CoreError::Cancelled);
        }
        let name = format!("{NAME}{:016x}", rand::random::<u64>());
        let unsigned = EventBuilder::new(Kind::from(KIND_REQUEST), "")
            .tags(request_tags(&service.key, &me, &name))
            .finalize_unsigned(me);
        self.trustr_say(run, "Waiting for your signer");
        self.change_trustr_auto(&me, |a| a.tried = Timestamp::now().as_secs()).await;
        let summary = match ask {
            true => "asked TrustR to rank people from your point of view",
            false => "automatic refresh: asked TrustR to rank people from your point of view",
        };
        let request = self.sign_only(unsigned, summary).await?;
        if !self.trustr_current(run, &me).await {
            return Err(CoreError::Cancelled);
        }
        self.trustr_say(run, "Sending");
        // Noted before it goes out, in case Nevermore closes while sending.
        let pending = Pending { request: request.id.to_hex(), name, at: request.created_at.as_secs() };
        let json = serde_json::to_string(&pending).map_err(trouble)?;
        self.store.set_value(SCOPE, &pending_key(&me), &json).await.map_err(trouble)?;
        if self.trustr_cancelled(run) {
            self.drop_trustr_pending(&me, &pending.request).await;
            return Err(CoreError::Cancelled);
        }
        let client = self.trustr_client(&relays).await;
        let sent = tokio::time::timeout(Duration::from_secs(20), client.send_event(&request)).await;
        client.shutdown().await;
        if !matches!(sent, Ok(Ok(out)) if !out.success.is_empty()) {
            self.drop_trustr_pending(&me, &pending.request).await;
            return Err(CoreError::Publish(
                "TrustR's relays didn't take the request. Check your connection and try again.".into(),
            ));
        }
        Ok(pending)
    }

    /// Look again for the result of a request already sent.
    pub async fn check_trustr(self: &Arc<Self>) {
        let Some(me) = self.account().await else { return };
        let Some(pending) = self.trustr_pending(&me).await else { return };
        if let Some(run) = self.trustr_begin(me, "Checking on your request") {
            self.spawn_trustr_wait(run, me, pending, true);
        }
    }

    /// Call off the request under way, or stop waiting for one. The ranking
    /// you have stays in use, and so does the schedule: it tries again when
    /// the next refresh is due, a day from now at the soonest.
    pub async fn cancel_trustr(self: &Arc<Self>) -> Result<(), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        self.trustr_call_off();
        let pending = self.trustr_pending(&me).await;
        self.change_trustr_auto(&me, |a| {
            a.tried = Timestamp::now().as_secs();
            // Nor taken up again as "another device's".
            if let Some(p) = &pending {
                a.failed = p.request.clone();
            }
        })
        .await;
        self.store.delete_value(SCOPE, &pending_key(&me)).await.map_err(trouble)?;
        let _ = self.events.send(CoreEvent::TrustrChanged);
        Ok(())
    }

    /// Stop using TrustR for this account: forget its ranking here, and any
    /// request still under way. (What TrustR published stays on its relays.)
    pub async fn stop_trustr(self: &Arc<Self>) -> Result<(), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        self.trustr_call_off();
        self.trust.write().await.trustr = None;
        let forgotten = self.forget_trustr(&me).await;
        {
            // Again: the saved one may have been loading until it was deleted.
            let mut t = self.trust.write().await;
            self.trustr.off.fetch_add(1, Ordering::SeqCst);
            t.trustr = None;
        }
        forgotten?;
        let _ = self.events.send(CoreEvent::TrustUpdated);
        let _ = self.events.send(CoreEvent::TrustrChanged);
        Ok(())
    }

    /// Refresh by itself every so many days, or stop doing that (`None`).
    /// Turning it on lets Nevermore send these requests to your signer
    /// without asking you first. For this account, on this device.
    pub async fn set_trustr_auto(self: &Arc<Self>, every_days: Option<u32>) -> Result<(), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        match every_days {
            Some(days) => {
                let mut auto = self.trustr_auto(&me).await.unwrap_or_default();
                auto.every_days = days.clamp(*EVERY.start(), *EVERY.end());
                self.save_trustr_auto(&me, &auto).await?;
            }
            None => self.store.delete_value(SCOPE, &auto_key(&me)).await.map_err(trouble)?,
        }
        let _ = self.events.send(CoreEvent::TrustrChanged);
        let core = self.clone();
        tokio::spawn(async move { core.tick_trustr().await });
        Ok(())
    }

    async fn trustr_auto(&self, who: &PublicKey) -> Option<Auto> {
        let json = self.store.value(SCOPE, &auto_key(who)).await.ok()??;
        let auto: Auto = serde_json::from_str(&json).ok()?;
        EVERY.contains(&auto.every_days).then_some(auto)
    }

    async fn save_trustr_auto(&self, who: &PublicKey, auto: &Auto) -> Result<(), CoreError> {
        let json = serde_json::to_string(auto).map_err(trouble)?;
        self.store.set_value(SCOPE, &auto_key(who), &json).await.map_err(trouble)
    }

    /// Note something about the schedule, if there is one.
    async fn change_trustr_auto(&self, who: &PublicKey, change: impl FnOnce(&mut Auto)) {
        if let Some(mut auto) = self.trustr_auto(who).await {
            change(&mut auto);
            if let Err(e) = self.save_trustr_auto(who, &auto).await {
                tracing::warn!("couldn't note a TrustR refresh: {e}");
            }
        }
    }

    /// Look now and then whether a refresh is due, and when the app comes
    /// back on screen: a phone's is rarely there for a whole tick.
    pub(crate) fn spawn_trustr_schedule(self: &Arc<Self>) {
        let core = Arc::downgrade(self);
        let back = self.trustr.back.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(TICK) => {}
                    _ = back.notified() => tokio::time::sleep(SETTLE_IN).await,
                }
                let Some(core) = core.upgrade() else { return };
                core.tick_trustr().await;
            }
        });
    }

    /// Refresh the ranking if you let it do that and it's due.
    pub async fn tick_trustr(self: &Arc<Self>) {
        // A phone's app off the screen stays quiet (and can't ask its signer).
        if self.away.load(Ordering::Relaxed) {
            return;
        }
        let Some(me) = self.account().await else { return };
        if *self.trustr.loaded.lock().expect("not poisoned") != Some(me) {
            return;
        }
        let Some(mut auto) = self.trustr_auto(&me).await else { return };
        let (service, now) = (self.trustr_service(), Timestamp::now().as_secs());
        // One already sent comes first, unless it has had its chance.
        if let Some(pending) = self.trustr_pending(&me).await {
            if now.saturating_sub(pending.at) < service.day {
                return self.check_trustr().await;
            }
            auto.failed = pending.request;
            self.change_trustr_auto(&me, |a| a.failed = auto.failed.clone()).await;
            let _ = self.store.delete_value(SCOPE, &pending_key(&me)).await;
        }
        let ranked = self.trust.read().await.trustr.as_ref().filter(|r| r.owner == me).map_or(0, |r| r.at);
        if now < auto.next(ranked, service.day) {
            return;
        }
        let Some(run) = self.trustr_begin(me, "A refresh is due") else { return };
        self.learn_trustr_relays().await;
        let since = ranked.max(now.saturating_sub(u64::from(auto.every_days) * service.day)) + 1;
        if let Some(pending) = self.other_device_request(&service, &me, since, &auto.failed).await {
            // Turned off, or another account, in the meantime.
            if !self.trustr_current(run, &me).await {
                return;
            }
            self.change_trustr_auto(&me, |a| a.tried = now).await;
            if let Ok(json) = serde_json::to_string(&pending) {
                let _ = self.store.set_value(SCOPE, &pending_key(&me), &json).await;
            }
            if self.trustr_cancelled(run) {
                return self.drop_trustr_pending(&me, &pending.request).await;
            }
            self.trustr_say(run, "Using the request another of your devices sent");
            return self.spawn_trustr_wait(run, me, pending, true);
        }
        // Still wanted?
        if !self.trustr_current(run, &me).await || self.trustr_auto(&me).await.is_none() {
            return self.trustr_end(run, String::new());
        }
        if let Err(e) = self.start_trustr(me, run, false).await {
            tracing::info!("no automatic TrustR refresh: {e}");
        }
    }

    /// Your newest request for this same ranking, sent since then.
    async fn other_device_request(
        &self,
        service: &Service,
        me: &PublicKey,
        since: u64,
        failed: &str,
    ) -> Option<Pending> {
        let relays = self.trustr_relays(service).await;
        if relays.is_empty() {
            return None;
        }
        let client = self.trustr_client(&relays).await;
        let filter = Filter::new().kind(Kind::from(KIND_REQUEST)).author(*me).since(Timestamp::from(since)).limit(50);
        let found = client.fetch_events(filter).timeout(Duration::from_secs(8)).await;
        client.shutdown().await;
        let latest = Timestamp::now().as_secs() + 600;
        found
            .ok()?
            .into_iter()
            .filter(|e| e.created_at.as_secs() <= latest && is_our_request(e, service, me))
            .max_by_key(|e| e.created_at)
            // Only the newest: ones before a failure are no better.
            .filter(|e| e.id.to_hex() != failed)
            .map(|e| Pending {
                request: e.id.to_hex(),
                name: e.tags.identifier().unwrap_or_default().to_string(),
                at: e.created_at.as_secs(),
            })
    }

    /// Delete what's stored for an account.
    pub(crate) async fn forget_trustr(&self, who: &PublicKey) -> Result<(), CoreError> {
        self.store.delete_value(SCOPE, &auto_key(who)).await.map_err(trouble)?;
        self.store.delete_value(SCOPE, &pending_key(who)).await.map_err(trouble)?;
        self.store.delete_value(SCOPE, &before_key(who)).await.map_err(trouble)?;
        self.store.delete_value(SCOPE, &who.to_hex()).await.map_err(trouble)
    }

    /// Call off whatever is under way (another account, or turned off).
    pub(crate) fn trustr_reset(&self) {
        let mut now = self.trustr.now.lock().expect("not poisoned");
        self.trustr.run.fetch_add(1, Ordering::SeqCst);
        *now = Now::default();
        *self.trustr.loaded.lock().expect("not poisoned") = None;
    }

    /// Call off whatever is under way because you said so, for this account:
    /// what's stored for it is still known.
    fn trustr_call_off(&self) {
        let mut now = self.trustr.now.lock().expect("not poisoned");
        let run = self.trustr.run.fetch_add(1, Ordering::SeqCst);
        self.trustr.cancelled.store(run, Ordering::SeqCst);
        *now = Now::default();
    }

    fn trustr_cancelled(&self, run: u64) -> bool {
        self.trustr.cancelled.load(Ordering::SeqCst) >= run
    }

    /// Stop waiting for this request (a newer one is left alone).
    async fn drop_trustr_pending(&self, who: &PublicKey, request: &str) {
        if self.trustr_pending(who).await.is_some_and(|p| p.request == request) {
            let _ = self.store.delete_value(SCOPE, &pending_key(who)).await;
        }
    }

    /// An account's ranking: the one in use, or its saved one.
    pub(crate) async fn ranking_of(&self, me: &PublicKey) -> Option<Ranking> {
        if let Some(r) = self.trust.read().await.trustr.as_ref().filter(|r| r.owner == *me) {
            return Some(r.clone());
        }
        self.saved_ranking(me, &me.to_hex()).await
    }

    /// The one before that, kept to show what a refresh changed.
    pub(crate) async fn ranking_before(&self, me: &PublicKey) -> Option<Ranking> {
        self.saved_ranking(me, &before_key(me)).await
    }

    async fn saved_ranking(&self, me: &PublicKey, key: &str) -> Option<Ranking> {
        let json = self.store.value(SCOPE, key).await.ok()??;
        let me = *me;
        tokio::task::spawn_blocking(move || {
            let saved: Saved = serde_json::from_str(&json).ok()?;
            let ranks = saved.ranks.iter().filter_map(|(k, r)| Some((PublicKey::from_hex(k).ok()?, *r))).collect();
            Some(Ranking { owner: me, at: saved.at, ranks })
        })
        .await
        .ok()?
    }

    /// This account's saved ranking, back in use. It needs nothing but the
    /// store, so it's there as soon as you're signed in.
    pub(crate) async fn recall_trustr(self: &Arc<Self>) {
        let Some(me) = self.account().await else { return };
        if self.trust.read().await.trustr.as_ref().is_some_and(|r| r.owner == me) {
            return;
        }
        let off = self.trustr.off.load(Ordering::SeqCst);
        let Some(ranking) = self.ranking_of(&me).await else { return };
        {
            // Holding the signer still: the account can't change in between.
            let signer = self.signer.read().await;
            if signer.as_ref().is_none_or(|s| s.account() != me) {
                return;
            }
            let mut t = self.trust.write().await;
            // One that finished in the meantime is newer.
            if t.trustr.as_ref().is_some_and(|r| r.owner == me) || self.trustr.off.load(Ordering::SeqCst) != off {
                return;
            }
            t.trustr = Some(ranking);
        }
        let _ = self.events.send(CoreEvent::TrustrChanged);
    }

    /// The saved ranking, and a request that was under way when Nevermore
    /// closed, waited for again. Then the schedule may run: your relay lists
    /// are in by now, blocked relays too.
    pub(crate) async fn load_trustr(self: &Arc<Self>) {
        let Some(me) = self.account().await else { return };
        self.recall_trustr().await;
        if self.account().await != Some(me) {
            return;
        }
        *self.trustr.loaded.lock().expect("not poisoned") = Some(me);
        let _ = self.events.send(CoreEvent::TrustrChanged);
        self.check_trustr().await;
        self.tick_trustr().await;
    }

    pub(crate) fn trustr_service(&self) -> Service {
        self.trustr.service.read().expect("not poisoned").clone()
    }

    /// Its relays, without any you've blocked: the ones it last announced, or
    /// else the ones Nevermore knows.
    pub(crate) async fn trustr_relays(&self, service: &Service) -> Vec<RelayUrl> {
        let mut relays = self.trustr_announced(service).await;
        if relays.is_empty() {
            relays = service.relays.clone();
        }
        self.without_blocked(relays)
    }

    fn without_blocked(&self, mut relays: Vec<RelayUrl>) -> Vec<RelayUrl> {
        let blocked = self.blocked_relays.0.read().expect("not poisoned");
        relays.retain(|r| !blocked.contains(r));
        relays
    }

    /// The relays in its last announcement seen here. It's checked again each
    /// time: what's saved is the signed announcement itself.
    async fn trustr_announced(&self, service: &Service) -> Vec<RelayUrl> {
        self.trustr_announcement(service).await.map(|e| announced_relays(&e)).unwrap_or_default()
    }

    async fn trustr_announcement(&self, service: &Service) -> Option<Event> {
        let json = self.store.value(SCOPE, RELAYS_KEY).await.ok()??;
        Event::from_json(json).ok().filter(|e| is_announcement(e, service))
    }

    /// See whether TrustR has moved to other relays, before sending it
    /// anything. Not finding out is fine: the ones known are used.
    async fn learn_trustr_relays(&self) {
        let service = self.trustr_service();
        let known = self.trustr_announcement(&service).await;
        let mut look = service.relays.clone();
        look.extend(known.iter().flat_map(announced_relays).filter(|r| !service.relays.contains(r)));
        let look = self.without_blocked(look);
        if look.is_empty() {
            return;
        }
        let client = self.trustr_client(&look).await;
        let filter = Filter::new().kind(Kind::from(KIND_ANNOUNCEMENT)).author(service.key).limit(5);
        let found = client.fetch_events(filter).timeout(Duration::from_secs(5)).await;
        client.shutdown().await;
        let newest = found
            .into_iter()
            .flatten()
            .filter(|e| is_announcement(e, &service) && !announced_relays(e).is_empty())
            .max_by_key(|e| e.created_at);
        if let Some(e) = newest
            && known.is_none_or(|k| e.created_at > k.created_at)
            && let Err(why) = self.store.set_value(SCOPE, RELAYS_KEY, &e.as_json()).await
        {
            tracing::warn!("couldn't note TrustR's relays: {why}");
        }
    }

    async fn trustr_pending(&self, who: &PublicKey) -> Option<Pending> {
        let json = self.store.value(SCOPE, &pending_key(who)).await.ok()??;
        serde_json::from_str(&json).ok()
    }

    /// A connection of its own: a result is megabytes of tags that belong
    /// neither in the event store nor in anyone's feed.
    pub(crate) async fn trustr_client(&self, relays: &[RelayUrl]) -> Client {
        let mut builder = Client::builder().verify_subscriptions(true).relay_limits(crate::relay_limits());
        if let Some(proxy) = crate::network::relay_proxy(&self.network) {
            builder = builder.proxy(proxy);
        }
        let client = builder.build();
        for r in relays {
            let _ = client.add_relay(r.clone()).await;
        }
        client.connect().and_wait(Duration::from_secs(8)).await;
        client
    }

    /// Start a try, unless one is under way for this account.
    fn trustr_begin(&self, me: PublicKey, step: &str) -> Option<u64> {
        let run = {
            let mut now = self.trustr.now.lock().expect("not poisoned");
            if now.working && now.owner == Some(me) {
                return None;
            }
            *now = Now { owner: Some(me), working: true, step: step.into(), error: String::new() };
            self.trustr.run.fetch_add(1, Ordering::SeqCst) + 1
        };
        let _ = self.events.send(CoreEvent::TrustrChanged);
        Some(run)
    }

    fn trustr_say(&self, run: u64, step: &str) {
        {
            let mut now = self.trustr.now.lock().expect("not poisoned");
            if self.trustr.run.load(Ordering::SeqCst) != run || now.step == step {
                return;
            }
            now.step = step.into();
        }
        let _ = self.events.send(CoreEvent::TrustrChanged);
    }

    fn trustr_end(&self, run: u64, error: String) {
        {
            let mut now = self.trustr.now.lock().expect("not poisoned");
            if self.trustr.run.load(Ordering::SeqCst) != run {
                return;
            }
            now.working = false;
            now.step.clear();
            now.error = error;
        }
        let _ = self.events.send(CoreEvent::TrustrChanged);
    }

    /// Is this try still the one that counts, for the account it's for?
    async fn trustr_current(&self, run: u64, me: &PublicKey) -> bool {
        self.trustr.run.load(Ordering::SeqCst) == run && self.account().await == Some(*me)
    }

    fn spawn_trustr_wait(self: &Arc<Self>, run: u64, me: PublicKey, pending: Pending, resumed: bool) {
        let core = self.clone();
        tokio::spawn(async move {
            let service = core.trustr_service();
            let client = core.trustr_client(&core.trustr_relays(&service).await).await;
            let result = core.wait_for_trustr(&client, &service, run, me, &pending, resumed).await;
            client.shutdown().await;
            let error = match result {
                Ok(Some(ranking)) => match core.keep_trustr(run, ranking).await {
                    Ok(()) => String::new(),
                    Err(e) => format!("Couldn't save the ranking: {e}"),
                },
                // Called off: whoever did that has already tidied up.
                Ok(None) => return,
                Err(End { why, over }) => {
                    if over && core.trustr_current(run, &me).await {
                        core.change_trustr_auto(&me, |a| a.failed = pending.request.clone()).await;
                        core.drop_trustr_pending(&me, &pending.request).await;
                    }
                    why
                }
            };
            core.trustr_end(run, error);
        });
    }

    /// Follow one request to its result. Every way it can end badly says so:
    /// TrustR stays silent when it turns a request down.
    async fn wait_for_trustr(
        &self,
        client: &Client,
        service: &Service,
        run: u64,
        me: PublicKey,
        pending: &Pending,
        resumed: bool,
    ) -> Result<Option<Ranking>, End> {
        let request = EventId::from_hex(&pending.request).map_err(|_| End::over("That request can't be read."))?;
        let notes = Filter::new().kind(Kind::from(KIND_NOTE)).author(service.key).event(request).limit(60);
        let started = Instant::now();
        let mut seen: HashSet<EventId> = HashSet::new();
        let mut newest = Timestamp::from(0);
        let mut heard: Option<Instant> = None;
        let mut finished: Option<Instant> = None;
        let mut empty = false;
        // The furthest its calculator got (notes can arrive in any order).
        let mut furthest: Option<(u64, u64)> = None;
        let mut pages: HashMap<String, Event> = HashMap::new();
        // After a while away its notes may be gone and the result still there.
        // That's believed on the second look: one may just have come up short.
        let mut looks = 0;
        loop {
            looks += 1;
            let look_for_pages = resumed && looks == 2 && !furthest.is_some_and(stopped_early);
            if !self.trustr_current(run, &me).await {
                return Ok(None);
            }
            let mut found: Vec<Event> = client
                .fetch_events(notes.clone())
                .timeout(Duration::from_secs(8))
                .await
                .map(|e| e.into_iter().collect())
                .unwrap_or_default();
            found.sort_by_key(|e| e.created_at);
            for e in found {
                let ours = e.pubkey == service.key && e.tags.event_ids().any(|id| id == request);
                if !ours || !seen.insert(e.id) {
                    continue;
                }
                heard = Some(Instant::now());
                furthest = furthest.max(calculated(&e.content));
                match read_note(&e) {
                    Note::Failed(why) => return Err(End::over(format!("TrustR couldn't rank people: {why}"))),
                    Note::Payment => {
                        return Err(End::over("TrustR asks to be paid for this, which Nevermore can't do yet."));
                    }
                    Note::Finished { empty: nobody } => {
                        empty |= nobody;
                        finished.get_or_insert_with(Instant::now);
                    }
                    Note::Working(step) if e.created_at >= newest => {
                        newest = e.created_at;
                        self.trustr_say(run, step.as_deref().unwrap_or("TrustR has your request"));
                    }
                    Note::Working(_) => {}
                }
            }
            if finished.is_some()
                && let Some((settled, left)) = furthest.filter(|f| stopped_early(*f))
            {
                return Err(End::over(format!(
                    "TrustR stopped before it was done: {left} of {} people weren't scored yet, so its ranking isn't used. The fault is on TrustR's side; try again later.",
                    settled + left
                )));
            }
            if empty {
                return Err(End::over("TrustR finished but ranked nobody. It may not have found your follow list."));
            }
            if finished.is_some() || look_for_pages {
                if finished.is_some() {
                    self.trustr_say(run, "Fetching the ranking");
                }
                fetch_pages(client, service, &request, &pending.name, &mut pages).await;
                let whole = assemble(me, &pending.name, &pages).map_err(|highest| {
                    End::over(format!(
                        "TrustR's best score is {highest}, on a scale Nevermore doesn't know, so its ranking isn't used."
                    ))
                })?;
                if let Some(ranking) = whole {
                    if ranking.ranks.is_empty() {
                        return Err(End::over("TrustR's ranking came back empty."));
                    }
                    let had = self.trust.read().await.trustr.as_ref().filter(|r| r.owner == me).map(|r| r.ranks.len());
                    let new = ranking.ranks.len();
                    if too_small(new, had, self.follows(&me).await.len()) {
                        return Err(End::over(match had {
                            Some(had) => format!(
                                "TrustR ranked only {new} people, and the ranking you have holds {had}, so the new one isn't used. If that's right (you follow far fewer people now), turn TrustR off and ask again."
                            ),
                            None => format!(
                                "TrustR ranked only {new} people, fewer than half as many as you follow, so its ranking isn't used. Try again later."
                            ),
                        }));
                    }
                    return Ok(Some(ranking));
                }
            }
            if finished.is_some_and(|t| t.elapsed() > service.settle) {
                return Err(End::later("TrustR finished, but not all of its ranking has arrived."));
            }
            match heard {
                None if started.elapsed() > service.pickup => {
                    return Err(End::over("TrustR didn't pick up the request. It may be offline: try again later."));
                }
                Some(t) if finished.is_none() && t.elapsed() > service.quiet => {
                    return Err(End::later("TrustR started, then went quiet. It may still finish."));
                }
                _ => {}
            }
            tokio::time::sleep(service.look).await;
        }
    }

    /// Put a complete ranking to use, saved first.
    async fn keep_trustr(&self, run: u64, ranking: Ranking) -> Result<(), CoreError> {
        let me = ranking.owner;
        let off = self.trustr.off.load(Ordering::SeqCst);
        let json = ranking.to_json().map_err(trouble)?;
        if !self.trustr_current(run, &me).await {
            return Ok(());
        }
        let before = self.ranking_of(&me).await.filter(|r| r.at < ranking.at);
        self.store.set_value(SCOPE, &me.to_hex(), &json).await.map_err(trouble)?;
        // Turned off or signed out while it was being written: not kept.
        // (Only switched to another account: it's there for next time.)
        if !self.trustr_current(run, &me).await {
            let switched = self.account().await != Some(me) && self.accounts.read().await.all().contains(&me);
            if !switched {
                // Only this try was called off: the ranking in use goes back.
                let used = self.trust.read().await.trustr.clone().filter(|r| r.owner == me);
                let _ = match used.and_then(|r| r.to_json().ok()) {
                    Some(json) => self.store.set_value(SCOPE, &me.to_hex(), &json).await,
                    None => self.store.delete_value(SCOPE, &me.to_hex()).await,
                };
            }
            return Ok(());
        }
        let _ = self.store.delete_value(SCOPE, &pending_key(&me)).await;
        // Without it there's only no comparison.
        if let Some(json) = before.and_then(|r| r.to_json().ok())
            && let Err(e) = self.store.set_value(SCOPE, &before_key(&me), &json).await
        {
            tracing::warn!("couldn't keep the ranking before this one: {e}");
        }
        {
            // Holding the signer still, as when loading one.
            let signer = self.signer.read().await;
            if signer.as_ref().is_none_or(|s| s.account() != me) {
                return Ok(());
            }
            let mut t = self.trust.write().await;
            if self.trustr.off.load(Ordering::SeqCst) != off {
                drop(t);
                let _ = self.store.delete_value(SCOPE, &before_key(&me)).await;
                return Ok(());
            }
            let [both, ours, theirs, differ] = compare(&ranking.ranks, &t.provider_ranks, 5);
            tracing::info!(
                "TrustR ranked {} people; next to the NIP-85 ranks known this session: {both} in both, {ours} only in TrustR, {theirs} only in NIP-85, {differ} on different sides of the cutoff",
                ranking.ranks.len()
            );
            t.trustr = Some(ranking);
        }
        let _ = self.events.send(CoreEvent::TrustUpdated);
        Ok(())
    }
}

/// Fetch the pages not here yet: the first names the rest.
pub(crate) async fn fetch_pages(
    client: &Client,
    service: &Service,
    request: &EventId,
    name: &str,
    pages: &mut HashMap<String, Event>,
) {
    let filter = Filter::new().kind(Kind::from(KIND_RESULT)).author(service.key).event(*request);
    let mut wanted = vec![name.to_string()];
    if let Some(first) = pages.get(name) {
        wanted = page_names(first, name);
    }
    let mut next = 0;
    while next < wanted.len().min(MOST_PAGES) {
        // Ten at a time: about a megabyte.
        let batch: Vec<String> = wanted[next..].iter().take(10).filter(|d| !pages.contains_key(*d)).cloned().collect();
        let was_first = next == 0 && wanted.len() == 1;
        next += 10;
        if !batch.is_empty() {
            let asked = client.fetch_events(filter.clone().identifiers(batch)).timeout(Duration::from_secs(20));
            for e in asked.await.map(|e| e.into_iter().collect::<Vec<_>>()).unwrap_or_default() {
                if is_page(&e, &service.key, request, name) {
                    pages.insert(e.tags.identifier().unwrap_or_default().to_string(), e);
                }
            }
        }
        if was_first && let Some(first) = pages.get(name) {
            wanted = page_names(first, name);
            next = 0;
            if wanted.len() == 1 {
                return;
            }
        }
    }
}

/// Why waiting stopped. `over`: that request will never give a result.
struct End {
    why: String,
    over: bool,
}

impl End {
    fn over(why: impl Into<String>) -> Self {
        Self { why: why.into(), over: true }
    }
    fn later(why: impl Into<String>) -> Self {
        Self { why: why.into(), over: false }
    }
}

/// A request this account made for the ranking Nevermore asks for: same
/// service, same settings.
fn is_our_request(e: &Event, service: &Service, me: &PublicKey) -> bool {
    let Some(name) = e.tags.identifier().filter(|d| d.starts_with(NAME)) else { return false };
    e.pubkey == *me
        && e.kind.as_u16() == KIND_REQUEST
        && e.tags.iter().cloned().collect::<Vec<_>>() == request_tags(&service.key, me, &name)
        && e.verify().is_ok()
}

/// TrustR's own word on where it is.
fn is_announcement(e: &Event, service: &Service) -> bool {
    e.kind.as_u16() == KIND_ANNOUNCEMENT && e.pubkey == service.key && e.verify().is_ok()
}

fn auto_key(who: &PublicKey) -> String {
    format!("{}:auto", who.to_hex())
}

fn before_key(who: &PublicKey) -> String {
    format!("before:{}", who.to_hex())
}

fn pending_key(who: &PublicKey) -> String {
    format!("{}:pending", who.to_hex())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(k: &Keys, tags: &[&[&str]], content: &str) -> Event {
        EventBuilder::new(Kind::from(KIND_NOTE), content)
            .tags(tags.iter().map(|t| Tag::parse(t.iter().copied()).unwrap()))
            .finalize(k)
            .unwrap()
    }

    fn page(k: &Keys, request: &EventId, d: &str, total: usize, list: &[&str], who: &[(PublicKey, &str)]) -> Event {
        let mut tags = vec![
            Tag::parse(["e", &request.to_hex(), "", "request"]).unwrap(),
            Tag::parse(["p", &Keys::generate().public_key().to_hex()]).unwrap(),
            Tag::identifier(d),
            Tag::parse(["v", &format!("total:{total}")]).unwrap(),
            Tag::parse(["v", "page:1", &serde_json::to_string(list).unwrap()]).unwrap(),
        ];
        tags.extend(who.iter().map(|(p, r)| Tag::parse(["p", &p.to_hex(), r]).unwrap()));
        EventBuilder::new(Kind::from(KIND_RESULT), "").tags(tags).finalize(k).unwrap()
    }

    /// The settings are what TrustR's Discovery sends for its "Baseline Web
    /// of Trust" on a real network (copied from its output).
    #[test]
    fn the_request_matches_discovery() {
        let (service, me) = (Service::default().key, Keys::generate().public_key());
        let tags = request_tags(&service, &me, "x");
        let get = |k: &str| {
            tags.iter().map(|t| t.as_slice()).find(|t| t[0] == "config" && t[1] == k).map(|t| t[2].clone()).unwrap()
        };
        assert_eq!(get("pov"), me.to_hex());
        for (k, v) in [
            ("type", "pubkey"),
            ("minrank", "0.05"),
            ("attenuation", "0.5"),
            ("rigor", "0.9"),
            ("precision", "0.00001"),
            ("prune_minimum", "0.5"),
            ("prune_max_actors", "30000"),
        ] {
            assert_eq!(get(k), v, "{k}");
        }
        let ours: serde_json::Value = serde_json::from_str(&get("interpreters")).unwrap();
        let theirs: serde_json::Value = serde_json::from_str(
            r#"[{"id":"nostr-3","iterate":3,"params":{"actorType":"pubkey","subjectType":"p","value":1,"confidence":0.5}},
                {"id":"nostr-10000","params":{"actorType":"pubkey","subjectType":"p","value":0,"confidence":0.5}},
                {"id":"nostr-1984","params":{"actorType":"pubkey","subjectType":"p","value":0,"confidence":0.5,"nudity":0,"malware":0,"profanity":0,"illegal":0,"spam":0,"impersonation":0,"other":0}}]"#,
        )
        .unwrap();
        assert_eq!(ours, theirs);
    }

    /// Notes as TrustR really words them.
    #[test]
    fn progress_notes_in_plain_words() {
        let k = Keys::generate();
        let read = |tags: &[&[&str]], content: &str| read_note(&note(&k, tags, content));
        assert_eq!(
            read(
                &[&["status", "info"]],
                "Interpreter nostr-10000 DOS 0: 273 actors, 128 events fetched (1222ms), 4304 interactions"
            ),
            Note::Working(Some("Reading mutes from 273 people".into()))
        );
        assert_eq!(
            read(&[&["status", "success"]], "Calculation completed: 90 rankings generated"),
            Note::Working(Some("Calculating scores".into())),
            "a step's success isn't the end"
        );
        assert_eq!(
            read(&[&["status", "success"]], "Request 389941e1: Completed successfully (3 page(s), 2100 rankings)"),
            Note::Finished { empty: false }
        );
        assert_eq!(
            read(&[&["status", "success", "Request completed — 0 output event(s) published"]], ""),
            Note::Finished { empty: true }
        );
        assert_eq!(
            read(&[&["status", "success", "Request completed — 10 output event(s) published"]], ""),
            Note::Finished { empty: false }
        );
        assert_eq!(read(&[&["status", "error", "bad\n pov"]], ""), Note::Failed("bad pov".into()));
        assert_eq!(read(&[&["status", "payment-required"]], ""), Note::Payment);
    }

    #[test]
    fn a_refresh_is_due_when_old_enough_and_not_just_tried() {
        let day = 86_400;
        let mut auto = Auto { every_days: 7, ..Default::default() };
        let ranked = 100 * day;
        assert_eq!(auto.next(ranked, day), 107 * day);
        auto.tried = 107 * day + 60;
        assert_eq!(auto.next(ranked, day), 108 * day + 60, "it failed: a day later");
        assert_eq!(auto.next(107 * day + 300, day), 114 * day + 300, "it worked: a week later");
        assert_eq!(Auto { every_days: 7, ..Default::default() }.next(0, day), 7 * day, "long past: due now");
    }

    #[test]
    fn only_your_own_same_request_is_shared_between_devices() {
        let (me, other) = (Keys::generate(), Keys::generate());
        let service = Service::default();
        let make =
            |k: &Keys, tags: Vec<Tag>| EventBuilder::new(Kind::from(KIND_REQUEST), "").tags(tags).finalize(k).unwrap();
        let mine = me.public_key();
        let same = request_tags(&service.key, &mine, "nevermore-wot-1");
        assert!(is_our_request(&make(&me, same.clone()), &service, &mine));
        assert!(!is_our_request(&make(&other, same.clone()), &service, &mine), "someone else's");
        assert!(!is_our_request(&make(&me, request_tags(&service.key, &mine, "topic-1")), &service, &mine));
        let mut changed = same;
        changed.push(Tag::parse(["config", "minrank", "0.5"]).unwrap());
        assert!(!is_our_request(&make(&me, changed), &service, &mine), "other settings");
    }

    /// The last such note of three real runs.
    #[test]
    fn a_calculation_that_stopped_early_is_noticed() {
        let early = |s: &str| stopped_early(calculated(s).unwrap());
        assert!(early(
            "Calculator iteration: DOS 1: 6752 converged, 2853 calculating, avg rank 0.0003; DOS 2: 0 converged, 19586 calculating, avg rank 0.0000"
        ));
        assert!(early(
            "Calculator iteration: DOS 1: 101 converged, 2773 calculating, avg rank 0.0000; DOS 2: 0 converged, 20228 calculating, avg rank 0.0000"
        ));
        assert!(!early(
            "Calculator iteration: DOS 1: 37439 converged, 3 calculating, avg rank 0.1409; DOS 2: 42534 converged, 36 calculating, avg rank 0.2441; DOS 3: 85270 converged, 0 calculating, avg rank 0.0000"
        ));
        assert_eq!(calculated("Calculator iterations complete"), None);
    }

    #[test]
    fn a_ranking_counts_only_whole_and_only_yours() {
        let (service, forger, me) = (Keys::generate(), Keys::generate(), Keys::generate().public_key());
        let (request, other) = (EventId::from_byte_array([1; 32]), EventId::from_byte_array([2; 32]));
        let [a, b, c] = std::array::from_fn(|_| Keys::generate().public_key());
        let list = ["w", "w:2"];
        let one = page(&service, &request, "w", 3, &list, &[(a, "1.000000"), (b, "0.681000")]);
        let two = page(&service, &request, "w:2", 3, &list, &[(c, "0.050000")]);

        let ok = |e: &Event| is_page(e, &service.public_key(), &request, "w");
        assert!(ok(&one) && ok(&two));
        assert!(!ok(&page(&forger, &request, "w", 1, &["w"], &[(a, "1")])), "another key");
        assert!(!ok(&page(&service, &other, "w", 1, &["w"], &[(a, "1")])), "someone else's request, same name");
        assert!(!ok(&page(&service, &request, "wide", 1, &["w"], &[(a, "1")])), "another name");

        let mut pages = HashMap::from([("w".to_string(), one)]);
        assert!(assemble(me, "w", &pages).unwrap().is_none(), "a page is missing");
        pages.insert("w:2".into(), two);
        let r = assemble(me, "w", &pages).unwrap().unwrap();
        assert_eq!(r.ranks, HashMap::from([(a, 100), (b, 68), (c, 5)]), "who asked isn't ranked");
        assert_eq!(r.owner, me);

        // It says five people and holds one: not whole.
        let short = page(&service, &request, "w", 5, &["w"], &[(a, "1")]);
        assert!(assemble(me, "w", &HashMap::from([("w".to_string(), short)])).unwrap().is_none());
    }

    #[test]
    fn scores_are_read_on_either_scale() {
        let (service, me, request) =
            (Keys::generate(), Keys::generate().public_key(), EventId::from_byte_array([1; 32]));
        let [a, b, c] = std::array::from_fn(|_| Keys::generate().public_key());
        // Two pages: the second holds only low scores, which say nothing alone.
        let read = |high: &str, middle: &str, low: &str| {
            let list = ["w", "w:2"];
            let one = page(&service, &request, "w", 3, &list, &[(a, high), (b, middle)]);
            let two = page(&service, &request, "w:2", 3, &list, &[(c, low)]);
            assemble(me, "w", &HashMap::from([("w".into(), one), ("w:2".into(), two)])).map(|r| r.unwrap().ranks)
        };
        let expected = HashMap::from([(a, 100), (b, 68), (c, 5)]);
        assert_eq!(read("1.000000", "0.681000", "0.050000").unwrap(), expected, "out of 1");
        assert_eq!(read("100", "68.1", "5").unwrap(), expected, "out of 100");
        // Under the minimum: left out, and the ranking is still whole.
        assert_eq!(read("100", "68.1", "0.9").unwrap(), HashMap::from([(a, 100), (b, 68)]));
        // A weak ranking out of 1 (its best 0.051, seen December 2026).
        assert_eq!(read("0.051320", "0.051", "0.05").unwrap(), HashMap::from([(a, 5), (b, 5), (c, 5)]));
        for odd in ["1.5", "4.9", "100.1", "1000"] {
            assert_eq!(read(odd, "0.5", "0.05").unwrap_err(), odd.parse::<f64>().unwrap(), "{odd}");
        }
    }

    #[test]
    fn a_ranking_of_an_unlikely_size_is_noticed() {
        assert!(too_small(40, Some(39_455), 500), "seen December 2026");
        assert!(!too_small(30_000, Some(39_455), 500));
        assert!(!too_small(20, Some(60), 5), "small ones vary a lot");
        assert!(too_small(40, None, 500), "a first one");
        assert!(!too_small(400, None, 500));
        assert!(!too_small(3, None, 10), "a new account");
    }

    /// Its tags as they were on 2026-12-28, and what mustn't be followed.
    #[test]
    fn relays_come_from_the_announcement() {
        let k = Keys::generate();
        let make = |tags: &[&[&str]]| {
            EventBuilder::new(Kind::from(KIND_ANNOUNCEMENT), "")
                .tags(tags.iter().map(|t| Tag::parse(t.iter().copied()).unwrap()))
                .finalize(&k)
                .unwrap()
        };
        let me = k.public_key().to_hex();
        let real = make(&[
            &["d", "trustr_graperank"],
            &["p", &me, "wss://cache.trustr.ing", "7570"],
            &["r", "wss://cache.trustr.ing"],
            &["r", "wss://relay.trustr.ing"],
            &["r", "wss://relay.primal.net"],
        ]);
        assert_eq!(announced_relays(&real), Service::default().relays);
        let odd = make(&[&["r", "ws://127.0.0.1:7777"], &["r", "wss://192.168.1.4"], &["r", "nonsense"], &["r"]]);
        assert!(announced_relays(&odd).is_empty());
        let service = Service { key: k.public_key(), ..Default::default() };
        assert!(is_announcement(&real, &service));
        assert!(!is_announcement(&real, &Service::default()), "someone else's");
    }

    #[test]
    fn providers_arent_asked_about_people_trustr_ranks() {
        let [ranked, stranger, owner] = std::array::from_fn(|_| Keys::generate().public_key());
        let mut t = crate::trust::TrustState { provider_on: true, ..Default::default() };
        t.trustr = Some(Ranking { owner, at: 1, ranks: HashMap::from([(ranked, 5)]) });
        for pk in [&ranked, &stranger] {
            let _ = Core::provider_rank(&mut t, pk);
        }
        assert_eq!(t.provider_wanted, HashSet::from([stranger]));
    }

    #[test]
    fn page_names_stay_within_the_result() {
        let k = Keys::generate();
        let id = EventId::from_byte_array([1; 32]);
        let e = page(&k, &id, "w", 1, &["w", "w:2", "w:2", "elsewhere"], &[]);
        assert_eq!(page_names(&e, "w"), ["w", "w:2"]);
    }

    #[test]
    fn comparing_counts_people_not_blanks() {
        let [a, b, c, d] = std::array::from_fn(|_| Keys::generate().public_key());
        let ours = HashMap::from([(a, 60), (b, 5)]);
        let theirs = HashMap::from([(a, 2), (b, 0), (c, 40), (d, 0)]);
        assert_eq!(compare(&ours, &theirs, 5), [1, 1, 1, 3]);
    }

    /// The real thing, read only: TrustR's public baseline result, all of it.
    /// `NM_TRUSTR_LIVE=1 cargo test -p nm-core --lib trustr -- --nocapture`
    #[tokio::test]
    async fn reads_a_real_result() {
        if std::env::var_os("NM_TRUSTR_LIVE").is_none() {
            return;
        }
        crate::install_tls_provider();
        let service = Service::default();
        let request = EventId::from_hex("3fc49037d5c152e39819325772273ca04b24ad11d5866a1b76f8eb5027c58a14").unwrap();
        let client = Client::builder().verify_subscriptions(true).relay_limits(crate::relay_limits()).build();
        for r in &service.relays {
            client.add_relay(r.clone()).await.unwrap();
        }
        client.connect().and_wait(Duration::from_secs(8)).await;
        let filter = Filter::new().kind(Kind::from(KIND_ANNOUNCEMENT)).author(service.key);
        let said = client.fetch_events(filter).timeout(Duration::from_secs(8)).await.unwrap();
        let newest = said.into_iter().filter(|e| is_announcement(e, &service)).max_by_key(|e| e.created_at);
        let relays = announced_relays(&newest.expect("an announcement"));
        println!("announced: {relays:?}");
        assert!(!relays.is_empty());
        let (mut pages, started) = (HashMap::new(), Instant::now());
        fetch_pages(&client, &service, &request, "baseline_wot", &mut pages).await;
        let whole = assemble(service.key, "baseline_wot", &pages).expect("a known scale").expect("every page");
        println!("{} pages, {} people, {:?}", pages.len(), whole.ranks.len(), started.elapsed());
        assert!(whole.ranks.len() > 10_000);
        // Not everyone at the top, as when the scale is misread.
        let top = whole.ranks.values().filter(|r| **r == 100).count();
        println!("{top} at 100, {} below 50", whole.ranks.values().filter(|r| **r < 50).count());
        assert!(top < whole.ranks.len() / 2);
    }
}
