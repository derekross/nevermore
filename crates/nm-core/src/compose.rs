//! What the composer can make besides a plain note: content warnings and
//! custom emoji on any post, polls (NIP-88) and calendar events (NIP-52).

use std::sync::Arc;

use nostr_sdk::prelude::*;

use crate::pow::MiningJob;
use crate::{Core, CoreError, PowChoice, Published};

fn err(text: impl Into<String>) -> CoreError {
    CoreError::Publish(text.into())
}

/// Extras on a note or reply.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct PostExtras {
    /// NIP-36: readers see this reason and click to reveal.
    pub content_warning: Option<String>,
    /// NIP-30 custom emoji picked in the composer: (shortcode, image URL).
    pub emoji: Vec<(String, String)>,
}

fn valid_shortcode(code: &str) -> bool {
    !code.is_empty() && code.len() <= 64 && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

impl PostExtras {
    /// Tags for these extras. Emoji only for shortcodes the text uses, and
    /// only with https images.
    pub fn tags(&self, content: &str) -> Vec<Tag> {
        let mut tags = Vec::new();
        if let Some(reason) = &self.content_warning {
            let reason: String = reason.trim().chars().take(200).collect();
            tags.push(Tag::parse(["content-warning", reason.as_str()]).expect("valid tag"));
        }
        let mut seen = std::collections::HashSet::new();
        for (code, url) in &self.emoji {
            if valid_shortcode(code)
                && url.starts_with("https://")
                && content.contains(&format!(":{code}:"))
                && seen.insert(code.clone())
                && let Ok(t) = Tag::parse(["emoji", code.as_str(), url.as_str()])
            {
                tags.push(t);
            }
        }
        tags
    }
}

/// A new poll.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct PollDraft {
    pub question: String,
    pub options: Vec<String>,
    #[serde(default)]
    pub multiple: bool,
    /// Hours until voting closes; none = open-ended.
    #[serde(default)]
    pub hours: Option<u64>,
    #[serde(default)]
    pub extras: PostExtras,
}

/// A new calendar event.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct EventDraft {
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// All-day: `start`/`end` are dates (YYYY-MM-DD). Otherwise unix seconds.
    #[serde(default)]
    pub all_day: bool,
    pub start: String,
    #[serde(default)]
    pub end: String,
    /// IANA time zone the times were entered in, e.g. "Europe/London".
    #[serde(default)]
    pub tz: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub image: String,
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    s.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && s.chars().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && (1..=12).contains(&s[5..7].parse::<u8>().unwrap_or(0))
        && (1..=31).contains(&s[8..10].parse::<u8>().unwrap_or(0))
}

/// Tags for a poll (kind 1068), with `relays` as where votes go.
pub fn poll_tags(draft: &PollDraft, relays: &[RelayUrl], now: Timestamp) -> Result<Vec<Tag>, CoreError> {
    let options: Vec<String> = draft
        .options
        .iter()
        .map(|o| o.trim().chars().take(200).collect::<String>())
        .filter(|o| !o.is_empty())
        .collect();
    if draft.question.trim().is_empty() {
        return Err(err("Write the question"));
    }
    if options.len() < 2 {
        return Err(err("A poll needs at least two options"));
    }
    if options.len() > 12 {
        return Err(err("At most 12 options"));
    }
    let mut tags = Vec::new();
    for (i, o) in options.iter().enumerate() {
        let id: String = format!("opt{i}");
        tags.push(Tag::parse(["option", id.as_str(), o.as_str()]).map_err(|e| err(e.to_string()))?);
    }
    tags.push(Tag::parse(["polltype", if draft.multiple { "multiplechoice" } else { "singlechoice" }]).expect("tag"));
    if let Some(h) = draft.hours.filter(|h| *h > 0) {
        let ends = now.as_secs() + h.min(24 * 365) * 3600;
        tags.push(Tag::parse(["endsAt", &ends.to_string()]).expect("tag"));
    }
    for r in relays.iter().take(4) {
        tags.push(Tag::parse(["relay", r.as_str()]).expect("tag"));
    }
    tags.push(Tag::parse(["alt", &format!("Poll: {}", draft.question.trim())]).expect("tag"));
    Ok(tags)
}

/// The kind and tags for a calendar event (31922 all-day, 31923 timed).
pub fn event_tags(draft: &EventDraft, d: &str) -> Result<(Kind, Vec<Tag>), CoreError> {
    let title = draft.title.trim();
    if title.is_empty() {
        return Err(err("Give the event a title"));
    }
    let t = |v: &[&str]| Tag::parse(v.iter().copied()).map_err(|e| err(e.to_string()));
    let mut tags = vec![Tag::identifier(d), t(&["title", title])?];
    let kind = if draft.all_day {
        if !is_date(&draft.start) {
            return Err(err("Pick a start date"));
        }
        tags.push(t(&["start", &draft.start])?);
        if !draft.end.is_empty() {
            if !is_date(&draft.end) || draft.end < draft.start {
                return Err(err("The end date is before the start"));
            }
            tags.push(t(&["end", &draft.end])?);
        }
        Kind::from(31922)
    } else {
        let start: u64 = draft.start.parse().map_err(|_| err("Pick a start time"))?;
        tags.push(t(&["start", &start.to_string()])?);
        if !draft.end.is_empty() {
            let end: u64 = draft.end.parse().map_err(|_| err("Pick an end time"))?;
            if end <= start {
                return Err(err("The end is before the start"));
            }
            tags.push(t(&["end", &end.to_string()])?);
        }
        if !draft.tz.trim().is_empty() {
            tags.push(t(&["start_tzid", draft.tz.trim()])?);
            if !draft.end.is_empty() {
                tags.push(t(&["end_tzid", draft.tz.trim()])?);
            }
        }
        Kind::from(31923)
    };
    if !draft.location.trim().is_empty() {
        tags.push(t(&["location", draft.location.trim()])?);
    }
    if draft.image.starts_with("https://") {
        tags.push(t(&["image", draft.image.trim()])?);
    }
    tags.push(t(&["alt", &format!("Event: {title}")])?);
    Ok((kind, tags))
}

impl Core {
    /// A note, optionally with media and extras.
    pub async fn post(
        self: &Arc<Self>,
        text: &str,
        media: &[crate::Uploaded],
        extras: &PostExtras,
        pow: PowChoice,
        job: MiningJob,
    ) -> Result<Published, CoreError> {
        let (content, mut tags) = crate::note_with_media(text, media);
        tags.extend(extras.tags(&content));
        self.publish(EventBuilder::new(Kind::TextNote, content).tags(tags), pow, job).await
    }

    /// Publish a poll. Votes go to your write relays.
    pub async fn create_poll(self: &Arc<Self>, draft: &PollDraft) -> Result<Published, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let mut relays = self.write_relay_hints(&me).await;
        if relays.is_empty() {
            relays = self.client.relays().await.into_keys().take(3).collect();
        }
        let question = draft.question.trim().to_string();
        let mut tags = poll_tags(draft, &relays, Timestamp::now())?;
        tags.extend(draft.extras.tags(&question));
        self.publish(EventBuilder::new(Kind::from(1068), question).tags(tags), PowChoice::Default, MiningJob::new())
            .await
    }

    /// Publish a calendar event.
    pub async fn create_calendar_event(self: &Arc<Self>, draft: &EventDraft) -> Result<Published, CoreError> {
        let d = format!("{:016x}", rand::random::<u64>());
        let (kind, tags) = event_tags(draft, &d)?;
        let builder = EventBuilder::new(kind, draft.description.trim()).tags(tags);
        self.publish(builder, PowChoice::Off, MiningJob::new()).await
    }

    /// Your custom emoji: your NIP-30 emoji list (10030) and the emoji sets
    /// (30030) it points to, as (shortcode, image URL, set name).
    /// Your custom emoji, at once: the last resolved list from the store,
    /// refreshed in the background when it's older than ten minutes (and at
    /// sign-in). Only the very first time does this wait for relays.
    pub async fn my_custom_emoji(self: &Arc<Self>) -> Vec<(String, String, String)> {
        let Some(me) = self.account().await else { return Vec::new() };
        let scope = format!("emoji:{}", me.to_hex());
        let cached: Option<CachedEmoji> = match self.store.get_value(&scope, "mine").await {
            Ok(Some(json)) => serde_json::from_str(&json).ok(),
            _ => None,
        };
        // Your list changed since (edited here or in another app).
        let newer_list = match &cached {
            Some(c) => self
                .store
                .query(
                    Filter::new().author(me).kind(Kind::Custom(10030)).since(Timestamp::from_secs(c.at + 1)).limit(1),
                )
                .await
                .map(|s| !s.is_empty())
                .unwrap_or(false),
            None => false,
        };
        match cached {
            Some(_) if newer_list => self.refresh_custom_emoji().await,
            Some(c) => {
                if Timestamp::now().as_secs().saturating_sub(c.at) > EMOJI_FRESH_SECS {
                    let core = self.clone();
                    tokio::spawn(async move { core.refresh_custom_emoji().await });
                }
                c.list
            }
            None => self.refresh_custom_emoji().await,
        }
    }

    /// Resolve your emoji list (10030 and the sets it points to) and keep it.
    pub async fn refresh_custom_emoji(self: &Arc<Self>) -> Vec<(String, String, String)> {
        let Some(me) = self.account().await else { return Vec::new() };
        // One refresh at a time; a caller arriving during one waits for it.
        let _busy = self.emoji_refresh.lock().await;
        let list = self.resolve_custom_emoji(me).await;
        let cached = CachedEmoji { at: Timestamp::now().as_secs(), list: list.clone() };
        if self.account().await == Some(me)
            && let Ok(json) = serde_json::to_string(&cached)
        {
            let _ = self.store.set_value(&format!("emoji:{}", me.to_hex()), "mine", &json).await;
        }
        list
    }

    async fn resolve_custom_emoji(self: &Arc<Self>, me: PublicKey) -> Vec<(String, String, String)> {
        let list = Filter::new().author(me).kind(Kind::Custom(10030)).limit(1);
        let mut found: Vec<Event> =
            self.store.query(list.clone()).await.map(|s| s.into_iter().collect()).unwrap_or_default();
        if found.is_empty()
            && let Ok(more) = self.client.fetch_events(list).timeout(std::time::Duration::from_secs(4)).await
        {
            found = more.into_iter().collect();
        }
        let Some(list) = found.into_iter().max_by_key(|e| e.created_at) else { return Vec::new() };
        let mut out = Vec::new();
        let push = |code: &str, url: &str, set: &str, out: &mut Vec<(String, String, String)>| {
            if valid_shortcode(code) && url.starts_with("https://") && !out.iter().any(|o| o.0 == code) {
                out.push((code.to_string(), url.to_string(), set.to_string()));
            }
        };
        for t in list.tags.iter() {
            let s = t.as_slice();
            if s.first().map(String::as_str) == Some("emoji") && s.len() >= 3 {
                push(&s[1], &s[2], "", &mut out);
            }
        }
        // Sets the list points to.
        let sets: Vec<Coordinate> = list
            .tags
            .iter()
            .filter(|t| t.kind() == "a")
            .filter_map(|t| t.content())
            .filter_map(|a| Coordinate::parse(a).ok())
            .filter(|c| c.kind == Kind::Custom(30030))
            .take(20)
            .collect();
        if !sets.is_empty() {
            let filters: Vec<Filter> = sets
                .iter()
                .map(|c| Filter::new().kind(c.kind).author(c.public_key).identifier(c.identifier.clone()).limit(1))
                .collect();
            let mut events: Vec<Event> = Vec::new();
            for f in &filters {
                events.extend(
                    self.store.query(f.clone()).await.map(|s| s.into_iter().collect::<Vec<_>>()).unwrap_or_default(),
                );
            }
            // Sets not stored yet (or updated since): ask for all of them at
            // once, from their authors' relays.
            if let Ok(more) = self.client.fetch_events(filters).timeout(std::time::Duration::from_secs(5)).await {
                events.extend(more);
            }
            // The newest version of each set.
            events.sort_by_key(|e| std::cmp::Reverse(e.created_at));
            let mut seen = std::collections::HashSet::new();
            events.retain(|e| seen.insert((e.pubkey, e.tags.identifier())));
            for e in events {
                let name = e
                    .tags
                    .iter()
                    .find(|t| t.kind() == "title")
                    .and_then(|t| t.content())
                    .map(String::from)
                    .or_else(|| e.tags.identifier())
                    .unwrap_or_default();
                for t in e.tags.iter() {
                    let s = t.as_slice();
                    if s.first().map(String::as_str) == Some("emoji") && s.len() >= 3 {
                        push(&s[1], &s[2], &name, &mut out);
                    }
                }
            }
        }
        out.truncate(500);
        out
    }
}

/// How long a resolved emoji list is used before refreshing it.
const EMOJI_FRESH_SECS: u64 = 600;

#[derive(serde::Serialize, serde::Deserialize)]
struct CachedEmoji {
    at: u64,
    list: Vec<(String, String, String)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extras_tag_only_what_is_used() {
        let x = PostExtras {
            content_warning: Some("spoilers".into()),
            emoji: vec![
                ("raven".into(), "https://e.example/raven.png".into()),
                ("unused".into(), "https://e.example/u.png".into()),
                ("bad code".into(), "https://e.example/b.png".into()),
                ("plain".into(), "http://insecure.example/p.png".into()),
            ],
        };
        let tags: Vec<Vec<String>> =
            x.tags("hi :raven: :plain: :bad code:").iter().map(|t| t.as_slice().to_vec()).collect();
        assert_eq!(
            tags,
            vec![
                vec!["content-warning".to_string(), "spoilers".into()],
                vec!["emoji".to_string(), "raven".into(), "https://e.example/raven.png".into()],
            ]
        );
    }

    #[test]
    fn polls_are_well_formed() {
        let relay = RelayUrl::parse("wss://relay.example").unwrap();
        let draft = PollDraft {
            question: "Best relay?".into(),
            options: vec!["A".into(), " ".into(), "B".into()],
            multiple: true,
            hours: Some(24),
            extras: PostExtras::default(),
        };
        let tags = poll_tags(&draft, &[relay], Timestamp::from_secs(1000)).unwrap();
        let s: Vec<Vec<String>> = tags.iter().map(|t| t.as_slice().to_vec()).collect();
        assert!(s.contains(&vec!["option".into(), "opt0".into(), "A".into()]));
        assert!(s.contains(&vec!["option".into(), "opt1".into(), "B".into()]), "blank options dropped");
        assert!(s.contains(&vec!["polltype".into(), "multiplechoice".into()]));
        assert!(s.contains(&vec!["endsAt".into(), (1000 + 24 * 3600).to_string()]));
        assert!(s.contains(&vec!["relay".into(), "wss://relay.example".into()]));
        let one = PollDraft { options: vec!["only".into()], ..draft.clone() };
        assert!(poll_tags(&one, &[], Timestamp::now()).is_err());
        // What the reader understands is what we wrote.
        let live = poll_tags(&draft, &[], Timestamp::now()).unwrap();
        let poll = EventBuilder::new(Kind::from(1068), "Best relay?").tags(live).finalize(&Keys::generate()).unwrap();
        let voter = Keys::generate();
        let vote = EventBuilder::new(Kind::from(1018), "")
            .tags([
                Tag::event(poll.id),
                Tag::parse(["response", "opt1"]).unwrap(),
                Tag::parse(["response", "opt0"]).unwrap(),
            ])
            .finalize(&voter)
            .unwrap();
        let t = crate::polls::tally(&poll, &[vote], None);
        assert_eq!(
            (t.counts.get("opt0"), t.counts.get("opt1")),
            (Some(&1), Some(&1)),
            "a multiple-choice vote counts: {t:?}"
        );
        assert!(!t.ended);
    }

    #[test]
    fn calendar_events_check_their_dates() {
        let mut d = EventDraft {
            title: "Nostr meetup".into(),
            description: "Bring a relay".into(),
            all_day: true,
            start: "2027-01-15".into(),
            end: "2027-01-16".into(),
            tz: String::new(),
            location: "Manchester".into(),
            image: String::new(),
        };
        let (kind, tags) = event_tags(&d, "x").unwrap();
        assert_eq!(kind, Kind::from(31922));
        assert!(tags.iter().any(|t| t.as_slice() == ["start", "2027-01-15"]));
        assert!(tags.iter().any(|t| t.as_slice() == ["location", "Manchester"]));
        d.end = "2027-01-14".into();
        assert!(event_tags(&d, "x").is_err(), "end before start");
        d.start = "2027-13-01".into();
        assert!(event_tags(&d, "x").is_err(), "not a date");
        let timed = EventDraft {
            all_day: false,
            start: "1800000000".into(),
            end: "1800003600".into(),
            tz: "Europe/London".into(),
            ..d
        };
        let (kind, tags) = event_tags(&timed, "x").unwrap();
        assert_eq!(kind, Kind::from(31923));
        assert!(tags.iter().any(|t| t.as_slice() == ["start_tzid", "Europe/London"]));
    }
}
