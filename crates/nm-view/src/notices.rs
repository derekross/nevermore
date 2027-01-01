//! The Notifications column: likes, reposts and zaps of one note on one day
//! are a single card, replies and mentions stand alone, and a filter picks
//! the sort. It sits between a column's task and the app's list: it takes
//! the plain rows and hands on what to show. The whole list is worked out
//! afresh from the rows each time and compared with what's shown, so a like
//! that arrives live gives exactly the cards a reload would.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use nm_core::nostr_sdk::prelude::*;
use nm_core::notices::Sort;

use crate::column::Update;
use crate::rows::{Context, Row};

/// What the bar at the top shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Replies,
    /// Mentions, quotes, and posts that only tag you.
    Mentions,
    /// Likes and reposts.
    Reactions,
    Zaps,
}

impl Filter {
    pub fn parse(key: &str) -> Self {
        match key {
            "replies" => Self::Replies,
            "mentions" => Self::Mentions,
            "reactions" => Self::Reactions,
            "zaps" => Self::Zaps,
            _ => Self::All,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Replies => "replies",
            Self::Mentions => "mentions",
            Self::Reactions => "reactions",
            Self::Zaps => "zaps",
        }
    }

    /// Which one a row is under. What only tags you is a mention, and a like
    /// or zap of someone else's note that tags you is still a like or a zap.
    fn of(r: &Row) -> Self {
        match r.notice.as_ref().map_or(Sort::Mention, |n| n.sort) {
            Sort::Reply => Self::Replies,
            Sort::Mention | Sort::Quote | Sort::Vouch => Self::Mentions,
            Sort::Reaction | Sort::Repost => Self::Reactions,
            Sort::Zap => Self::Zaps,
            Sort::Tagged => match doing(r).map(|d| d.did) {
                None => Self::Mentions,
                Some(Did::Zapped { .. }) => Self::Zaps,
                Some(_) => Self::Reactions,
            },
        }
    }

    fn takes(self, r: &Row) -> bool {
        self == Self::All || self == Self::of(r)
    }
}

/// How many of each came in the last 24 hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub replies: u32,
    pub mentions: u32,
    pub reactions: u32,
    pub zaps: u32,
    pub sats: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Did {
    /// The face ("❤️" for a plain like), and a custom emoji's picture.
    Reacted {
        face: String,
        image: Option<String>,
    },
    Reposted,
    Zapped {
        sats: u64,
        words: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Doing {
    pub id: EventId,
    pub who: PublicKey,
    pub at: Timestamp,
    pub did: Did,
}

/// One card: everything people did with a note in a day, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Group {
    pub doings: Vec<Doing>,
    /// It's about a note of yours (a like further down a thread isn't).
    pub yours: bool,
}

pub struct Headline {
    /// "Edgar", "Edgar and Mara", "Edgar and 9 others".
    pub who: String,
    /// "liked your note", "liked and zapped your note".
    pub did: String,
    pub sats: u64,
    /// The faces used, most used first.
    pub faces: Vec<(String, Option<String>, u32)>,
}

impl Group {
    /// Everyone in it once, by their latest.
    pub fn people(&self) -> Vec<PublicKey> {
        let mut seen = HashSet::new();
        self.doings.iter().map(|d| d.who).filter(|pk| seen.insert(*pk)).collect()
    }

    pub fn has(&self, mut is: impl FnMut(&PublicKey) -> bool) -> bool {
        self.doings.iter().any(|d| is(&d.who))
    }

    pub fn headline(&self, name: impl Fn(&PublicKey) -> String) -> Headline {
        let people = self.people();
        let who = match people.as_slice() {
            [] => String::new(),
            [one] => name(one),
            [one, two] => format!("{} and {}", name(one), name(two)),
            [one, rest @ ..] => format!("{} and {} others", name(one), rest.len()),
        };
        let (mut faces, mut sats, mut reposts, mut zaps) = (Vec::<(String, Option<String>, u32)>::new(), 0u64, 0, 0);
        for d in &self.doings {
            match &d.did {
                Did::Reacted { face, image } => match faces.iter_mut().find(|(f, i, _)| f == face && i == image) {
                    Some((_, _, n)) => *n += 1,
                    None => faces.push((face.clone(), image.clone(), 1)),
                },
                Did::Reposted => reposts += 1,
                Did::Zapped { sats: s, .. } => {
                    zaps += 1;
                    sats = sats.saturating_add(*s);
                }
            }
        }
        faces.sort_by_key(|(_, _, n)| std::cmp::Reverse(*n));
        let liked = faces.iter().all(|(f, i, _)| f == LIKE && i.is_none());
        let mut did = Vec::new();
        if !faces.is_empty() {
            did.push(if liked { "liked" } else { "reacted to" });
        }
        if reposts > 0 {
            did.push("reposted");
        }
        if zaps > 0 {
            did.push("zapped");
        }
        let verbs = match did.as_slice() {
            [a, b, c] => format!("{a}, {b} and {c}"),
            [a, b] => format!("{a} and {b}"),
            other => other.concat(),
        };
        let did = format!("{verbs} {}", if self.yours { "your note" } else { "a note" });
        Headline { who, did, sats, faces }
    }
}

/// A plain like ("+" or nothing).
pub const LIKE: &str = "❤️";

/// What one row did, if it belongs on a card.
fn doing(r: &Row) -> Option<Doing> {
    let (who, did) = if let Some(by) = r.reposted_by {
        (by, Did::Reposted)
    } else if let Some((sats, words)) = &r.zap {
        (r.author, Did::Zapped { sats: *sats, words: words.clone() })
    } else {
        (r.author, Did::Reacted { face: r.face.clone()?, image: r.reaction_image.clone() })
    };
    Some(Doing { id: r.id, who, at: r.created_at, did })
}

/// The note a row is about, and its author and text if it's here.
fn about(r: &Row) -> Option<Context> {
    match (r.reposted_by, r.subject) {
        (Some(_), Some(id)) => Some(Context {
            id,
            relays: Vec::new(),
            found: (!r.waits_for_original()).then(|| (r.author, r.text.clone())),
        }),
        _ => r.context.clone(),
    }
}

/// A card's id: the same for the same note, day and state, however many
/// are on it, so the list keeps its place as it grows.
fn card_id(note: Option<EventId>, day: i64, hidden: bool, tagged: bool) -> EventId {
    let mut b: [u8; 32] = note.map_or([0x5a; 32], |id| *id.as_bytes());
    for (at, v) in day.to_be_bytes().into_iter().enumerate() {
        b[at] ^= v;
    }
    b[8] ^= 1 + u8::from(hidden) + 2 * u8::from(tagged);
    EventId::from_slice(&b).expect("32 bytes")
}

const DAY: i64 = 24 * 60 * 60;
const MOST_ROWS: usize = 3000;
const KEEP_ROWS: usize = 2500;
const READING_BACK: Duration = Duration::from_secs(30 * 60);

/// The column's rows as they came, and what's shown of them.
#[derive(Debug)]
pub struct Notices {
    me: Option<PublicKey>,
    rows: HashMap<EventId, Row>,
    filter: Filter,
    /// Seconds east of UTC: a day ends at your midnight.
    offset: i64,
    /// What the app's list holds: each row's time and a mark of its content.
    shown: HashMap<EventId, (Timestamp, u64)>,
    /// The shown rows' ids and times, newest first.
    order: Vec<(Timestamp, EventId)>,
    /// You last looked up to here; and where the line is drawn.
    seen: Option<Timestamp>,
    marker: Option<Timestamp>,
    paged_at: Option<Instant>,
}

impl Notices {
    pub fn new(offset: i64) -> Self {
        Self {
            me: None,
            rows: HashMap::new(),
            filter: Filter::All,
            offset,
            shown: HashMap::new(),
            order: Vec::new(),
            seen: None,
            marker: None,
            paged_at: None,
        }
    }

    /// The time to ask for the page before, when scrolling back (whatever
    /// the filter shows).
    pub fn oldest(&self) -> Option<Timestamp> {
        self.rows.values().map(|r| r.created_at).min()
    }

    pub fn filter(&self) -> Filter {
        self.filter
    }

    pub fn set_filter(&mut self, filter: Filter) -> Vec<Update> {
        if self.filter == filter {
            return Vec::new();
        }
        self.filter = filter;
        self.refresh()
    }

    /// The rows from the column's task, turned into what the list shows.
    pub fn apply(&mut self, update: Update) -> Vec<Update> {
        match update {
            Update::Restart => {
                self.rows.clear();
                self.shown.clear();
                self.order.clear();
                vec![Update::Restart]
            }
            Update::Seen { me, at } => {
                self.me = Some(me);
                self.seen = Some(at);
                self.marker.get_or_insert(at);
                Vec::new()
            }
            Update::Rows(rows) => {
                self.add(rows);
                self.trim();
                self.refresh()
            }
            Update::Older(rows) => {
                self.paged_at = Some(Instant::now());
                let added = self.add(rows);
                let mut out = self.refresh();
                out.push(Update::OlderEnd { done: added == 0 });
                out
            }
            Update::Remove(ids) => {
                self.rows.retain(|id, _| !ids.contains(id));
                self.refresh()
            }
            Update::Deleted { gone, .. } => {
                self.rows.retain(|id, r| !gone.contains(id) && !about(r).is_some_and(|c| gone.contains(&c.id)));
                self.refresh()
            }
            Update::Rejudge(verdicts) => {
                for (id, hidden) in &verdicts {
                    if let Some(r) = self.rows.get_mut(id) {
                        r.hidden = hidden.clone();
                    }
                }
                self.passing(Update::Rejudge(verdicts))
            }
            Update::Quotes(found) => {
                for r in self.rows.values_mut() {
                    r.fill_quotes(&found);
                }
                self.passing(Update::Quotes(found))
            }
            Update::Articles(found) => {
                for r in self.rows.values_mut() {
                    r.fill_articles(&found);
                }
                vec![Update::Articles(found)]
            }
            Update::Reposts(originals) => {
                for r in self.rows.values_mut().filter(|r| r.waits_for_original()) {
                    if let Some(o) = r.subject.and_then(|id| originals.get(&id)) {
                        r.fill_original(o);
                    }
                }
                self.refresh()
            }
            other => vec![other],
        }
    }

    /// The list applies it too, then what it changed about the grouping.
    fn passing(&mut self, update: Update) -> Vec<Update> {
        let mut out = vec![update];
        out.extend(self.refresh());
        out
    }

    fn add(&mut self, rows: Vec<Row>) -> usize {
        let before = self.rows.len();
        for r in rows {
            self.rows.entry(r.id).or_insert(r);
        }
        self.rows.len() - before
    }

    /// A column open for days keeps its newest rows (older ones are in the
    /// store, and come back when you scroll).
    fn trim(&mut self) {
        if self.rows.len() <= MOST_ROWS || self.paged_at.is_some_and(|at| at.elapsed() < READING_BACK) {
            return;
        }
        let mut times: Vec<(Timestamp, EventId)> = self.rows.values().map(|r| (r.created_at, r.id)).collect();
        times.sort_by(|a, b| b.cmp(a));
        for (_, id) in &times[KEEP_ROWS..] {
            self.rows.remove(id);
        }
    }

    /// Everything to show, from the rows alone.
    fn cards(&self) -> Vec<Row> {
        let mut out = Vec::new();
        let mut groups: HashMap<EventId, Vec<&Row>> = HashMap::new();
        for r in self.rows.values() {
            let sort = r.notice.as_ref().map_or(Sort::Mention, |n| n.sort);
            if !self.filter.takes(r) {
                continue;
            }
            if doing(r).is_none() {
                out.push(r.clone());
                continue;
            }
            let day = (r.created_at.as_secs() as i64 + self.offset).div_euclid(DAY);
            let id = card_id(about(r).map(|c| c.id), day, r.hidden.is_some(), sort == Sort::Tagged);
            groups.entry(id).or_default().push(r);
        }
        for (id, mut members) in groups {
            members.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
            let newest = members[0];
            let context = members.iter().filter_map(|r| about(r)).max_by_key(|c| c.found.is_some());
            let tagged = newest.notice.as_ref().is_some_and(|n| n.sort == Sort::Tagged);
            let author = context.as_ref().and_then(|c| c.found.as_ref()).map(|(pk, _)| *pk);
            // (A share of a zap to someone else's note is yours; the note isn't.)
            let yours =
                !tagged && (members.iter().any(|r| r.zap.is_none()) || author.is_none_or(|pk| Some(pk) == self.me));
            let doings = members.iter().filter_map(|r| doing(r)).collect();
            let mut card = crate::rows::empty(id, newest.author, newest.created_at);
            card.author = newest.reposted_by.unwrap_or(newest.author);
            card.subject = context.as_ref().map(|c| c.id);
            card.hidden = newest.hidden.clone();
            card.notice = newest.notice.clone();
            card.kind = 7;
            card.context = context;
            card.group = Some(Group { doings, yours });
            out.push(card);
        }
        out
    }

    /// Work out the list and say what changed since last time.
    fn refresh(&mut self) -> Vec<Update> {
        let cards = self.cards();
        let (mut fresh, mut changed) = (Vec::new(), Vec::new());
        let mut shown = HashMap::with_capacity(cards.len());
        for card in cards {
            let mut h = DefaultHasher::new();
            card.group.hash(&mut h);
            if card.group.is_some() {
                card.context.as_ref().is_some_and(|c| c.found.is_some()).hash(&mut h);
            }
            let mark = (card.created_at, h.finish());
            shown.insert(card.id, mark);
            match self.shown.get(&card.id) {
                None => fresh.push(card),
                Some(before) if *before != mark => changed.push(card),
                Some(_) => {}
            }
        }
        let gone: HashSet<EventId> = self.shown.keys().filter(|id| !shown.contains_key(id)).copied().collect();
        self.order = shown.iter().map(|(id, (at, _))| (*at, *id)).collect();
        self.order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.shown = shown;
        let mut out = Vec::new();
        if !gone.is_empty() {
            out.push(Update::Remove(gone));
        }
        if !changed.is_empty() {
            out.push(Update::Replace(changed));
        }
        if !fresh.is_empty() {
            out.push(Update::Rows(fresh));
        }
        out
    }

    /// You've looked, up to `at`. The line stays where it was, so you can
    /// see what was new; it moves once something newer comes.
    pub fn looked(&mut self, at: Timestamp) {
        self.seen = self.seen.max(Some(at));
    }

    /// The first row you had already seen, when there are newer ones above
    /// it: the line between new and old goes over it.
    pub fn divider(&mut self) -> Option<EventId> {
        let newest = self.order.first()?.0;
        if self.seen.is_some_and(|seen| newest > seen) {
            self.marker = self.seen;
        }
        let marker = self.marker?;
        let at = self.order.partition_point(|(t, _)| *t > marker);
        if at == 0 { None } else { self.order.get(at).map(|(_, id)| *id) }
    }

    /// The last 24 hours, whatever the filter.
    pub fn counts(&self) -> Counts {
        let since = Timestamp::now().as_secs().saturating_sub(DAY as u64);
        let mut c = Counts::default();
        for r in self.rows.values().filter(|r| r.hidden.is_none() && r.created_at.as_secs() >= since) {
            match Filter::of(r) {
                Filter::Replies => c.replies += 1,
                Filter::Reactions => c.reactions += 1,
                Filter::Zaps => {
                    c.zaps += 1;
                    // (Not the sats of a zap to someone else.)
                    if r.notice.as_ref().is_some_and(|n| n.sort == Sort::Zap) {
                        c.sats = c.sats.saturating_add(r.zap.as_ref().map_or(0, |(sats, _)| *sats));
                    }
                }
                _ => c.mentions += 1,
            }
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rows::{repost_row, row};
    use crate::state::Rows;

    fn event(by: &Keys, kind: Kind, text: &str, at: u64, tags: &[[&str; 2]]) -> Event {
        EventBuilder::new(kind, text)
            .tags(tags.iter().map(|t| Tag::parse(*t).unwrap()))
            .custom_created_at(Timestamp::from(at))
            .finalize(by)
            .unwrap()
    }

    struct World {
        me: Keys,
        note: Event,
    }

    impl World {
        fn new() -> Self {
            let me = Keys::generate();
            let note = event(&me, Kind::TextNote, "nevermore", 1000, &[]);
            Self { me, note }
        }

        fn row(&self, e: &Event) -> Row {
            let mut r = if e.kind == Kind::Repost { repost_row(e, Some(&self.note)) } else { row(e) };
            r.notice = Some(nm_core::notices::sort(e, &self.me.public_key(), |id| {
                (*id == self.note.id).then(|| self.me.public_key())
            }));
            r
        }

        fn does(&self, by: &Keys, kind: Kind, text: &str, at: u64) -> Row {
            let (id, me) = (self.note.id.to_hex(), self.me.public_key().to_hex());
            self.row(&event(by, kind, text, at, &[["e", &id], ["p", &me]]))
        }
    }

    /// An app's list, fed through the grouping.
    struct List {
        notices: Notices,
        rows: Rows,
    }

    impl List {
        fn new(offset: i64) -> Self {
            Self { notices: Notices::new(offset), rows: Rows::new(false) }
        }

        fn apply(&mut self, update: Update) {
            for u in self.notices.apply(update) {
                self.rows.apply(u);
            }
        }

        fn filter(&mut self, filter: Filter) {
            for u in self.notices.set_filter(filter) {
                self.rows.apply(u);
            }
        }

        fn cards(&self) -> Vec<(EventId, Option<Group>)> {
            self.rows.rows().iter().map(|r| (r.id, r.group.clone())).collect()
        }
    }

    const NOON: u64 = 1_800_000_000 - 1_800_000_000 % 86_400 + 43_200;

    #[test]
    fn a_days_likes_are_one_card_and_live_ones_join_it() {
        let w = World::new();
        let people: Vec<Keys> = (0..12).map(|_| Keys::generate()).collect();
        let mut rows: Vec<Row> =
            people.iter().enumerate().map(|(i, k)| w.does(k, Kind::Reaction, "+", NOON + i as u64)).collect();
        rows.push(w.does(&people[0], Kind::Repost, "", NOON + 50));
        rows.push(w.does(&people[1], Kind::TextNote, "well said", NOON + 5));
        let mut fresh = List::new(0);
        fresh.apply(Update::Rows(rows.clone()));
        assert_eq!(fresh.rows.rows().len(), 2, "one card, one reply");
        let group = fresh.rows.rows()[0].group.clone().unwrap();
        assert_eq!(group.doings.len(), 13);
        let h = group.headline(|_| "Edgar".into());
        assert_eq!((h.who.as_str(), h.did.as_str()), ("Edgar and 11 others", "liked and reposted your note"));

        let mut live = List::new(0);
        for r in rows.iter().rev() {
            live.apply(Update::Rows(vec![r.clone()]));
        }
        assert_eq!(live.cards(), fresh.cards(), "live gives what a reload gives");
        let times: Vec<Timestamp> = live.rows.rows().iter().map(|r| r.created_at).collect();
        assert!(times.is_sorted_by(|a, b| a >= b), "newest first as cards move up");
    }

    #[test]
    fn a_day_ends_at_your_midnight() {
        let w = World::new();
        let k = Keys::generate();
        let midnight = NOON + 43_200;
        let rows =
            vec![w.does(&k, Kind::Reaction, "+", midnight - 60), w.does(&k, Kind::Reaction, "🔥", midnight + 60)];
        let mut utc = List::new(0);
        utc.apply(Update::Rows(rows.clone()));
        assert_eq!(utc.rows.rows().len(), 2);
        let mut west = List::new(-5 * 3600);
        west.apply(Update::Rows(rows));
        assert_eq!(west.rows.rows().len(), 1, "still the same evening there");
    }

    #[test]
    fn the_filter_picks_a_sort_and_tagged_is_a_mention() {
        let w = World::new();
        let k = Keys::generate();
        let me = w.me.public_key().to_hex();
        let tagged = w.row(&event(&k, Kind::TextNote, "gm all", NOON, &[["p", &me]]));
        let mut list = List::new(0);
        list.apply(Update::Rows(vec![
            tagged,
            w.does(&k, Kind::TextNote, "yes", NOON),
            w.does(&k, Kind::Reaction, "+", NOON),
        ]));
        let shown = |l: &List| l.rows.rows().len();
        assert_eq!(shown(&list), 3);
        for (filter, n) in
            [(Filter::Replies, 1), (Filter::Zaps, 0), (Filter::Mentions, 1), (Filter::Reactions, 1), (Filter::All, 3)]
        {
            list.filter(filter);
            assert_eq!(shown(&list), n, "{filter:?}");
        }
        // Nothing to show of a page isn't the end of the pages.
        list.filter(Filter::Zaps);
        list.apply(Update::Older(vec![w.does(&k, Kind::Reaction, "+", NOON - 90_000)]));
        assert!(!list.rows.older_done);
        list.apply(Update::Older(vec![]));
        assert!(list.rows.older_done);
    }

    #[test]
    fn taken_back_deleted_and_collapsed() {
        let w = World::new();
        let (a, b) = (Keys::generate(), Keys::generate());
        let (one, two) = (w.does(&a, Kind::Reaction, "+", NOON), w.does(&b, Kind::Reaction, "+", NOON + 1));
        let mut list = List::new(0);
        list.apply(Update::Rows(vec![one.clone(), two.clone()]));
        // Someone outside your network: their like leaves the card for a collapsed one.
        list.apply(Update::Rejudge([(two.id, Some("outside your network".to_string()))].into()));
        assert_eq!(list.rows.rows().iter().map(|r| r.hidden.is_some()).collect::<Vec<_>>(), [true, false]);
        list.apply(Update::Rejudge([(two.id, None)].into()));
        assert_eq!(list.rows.rows().len(), 1);
        list.apply(Update::Deleted { gone: [two.id].into(), keep_through: None });
        assert_eq!(list.rows.rows()[0].group.as_ref().unwrap().doings.len(), 1);
        list.apply(Update::Deleted { gone: [one.id].into(), keep_through: None });
        assert!(list.rows.rows().is_empty());
    }

    #[test]
    fn a_reply_to_someone_else_turns_into_a_mention_once_its_parent_is_here() {
        let w = World::new();
        let (k, other) = (Keys::generate(), Keys::generate());
        let parent = event(&other, Kind::TextNote, "theirs", 900, &[]);
        let me = w.me.public_key().to_hex();
        let e = event(&k, Kind::TextNote, "no, you", NOON, &[["e", &parent.id.to_hex()], ["p", &me]]);
        let mut list = List::new(0);
        list.apply(Update::Rows(vec![w.row(&e)]));
        list.filter(Filter::Replies);
        assert_eq!(list.rows.rows().len(), 1, "unsure: a reply");
        list.apply(Update::Quotes([(parent.id, (other.public_key(), "theirs".to_string()))].into()));
        assert!(list.rows.rows().is_empty());
        list.filter(Filter::Mentions);
        assert_eq!(list.rows.rows().len(), 1);
    }

    #[test]
    fn the_line_is_drawn_where_you_left_off() {
        let w = World::new();
        let k = Keys::generate();
        let replies: Vec<Row> = (0..4).map(|i| w.does(&k, Kind::TextNote, &format!("{i}"), NOON + i * 10)).collect();
        let mut n = Notices::new(0);
        n.apply(Update::Seen { me: w.me.public_key(), at: Timestamp::from(NOON + 15) });
        n.apply(Update::Rows(replies[..3].to_vec()));
        assert_eq!(n.divider(), Some(replies[1].id));
        n.looked(Timestamp::from(NOON + 25));
        assert_eq!(n.divider(), Some(replies[1].id), "it stays while you read");
        n.apply(Update::Rows(replies[3..].to_vec()));
        assert_eq!(n.divider(), Some(replies[2].id), "and moves when something newer comes");
    }

    #[test]
    fn a_thousand_likes_are_quick() {
        let w = World::new();
        let rows: Vec<Row> = (0..1000).map(|i| w.does(&Keys::generate(), Kind::Reaction, "+", NOON + i)).collect();
        let mut list = List::new(0);
        list.apply(Update::Rows(rows));
        let more: Vec<Row> =
            (0..50).map(|i| w.does(&Keys::generate(), Kind::Reaction, "🔥", NOON + 2000 + i)).collect();
        let started = Instant::now();
        for r in more {
            list.apply(Update::Rows(vec![r]));
        }
        let each = started.elapsed() / 50;
        eprintln!("one like joining a thousand: {each:?}");
        assert!(each < Duration::from_millis(100), "{each:?}");
        assert_eq!(list.rows.rows().len(), 1);
    }
}
