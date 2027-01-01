//! What happened to you: one set of rules for what counts as a notification
//! and which sort it is, shared by the Notifications column, the bell, and
//! the alerts on the desktop and the phone, so they can't disagree.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;

use crate::feeds::{KIND_VOICE_REPLY, NOTIFICATION_KINDS, notification_filter};
use crate::{Core, FeedKind, is_reply, reply_parent};

/// The sort of thing that happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sort {
    /// Someone answered a note or comment of yours.
    Reply,
    /// A note names you in its text.
    Mention,
    /// A note quotes one of yours.
    Quote,
    Reaction,
    Repost,
    Zap,
    /// Someone asks you to vouch for their new key.
    Vouch,
    /// It only tags you: a long thread, a mass mention, a like on someone
    /// else's note. Kept apart, and never an alert.
    Tagged,
}

impl Sort {
    pub fn key(self) -> &'static str {
        match self {
            Self::Reply => "reply",
            Self::Mention => "mention",
            Self::Quote => "quote",
            Self::Reaction => "reaction",
            Self::Repost => "repost",
            Self::Zap => "zap",
            Self::Vouch => "vouch",
            Self::Tagged => "tagged",
        }
    }
}

/// A sort, and what it depends on when the note it's about isn't here yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Sorted {
    pub sort: Sort,
    /// Whose notifications these are, the note whose author decides, and
    /// what this is if that turns out not to be you.
    pending: Option<(PublicKey, EventId, Sort)>,
}

impl Sorted {
    fn sure(sort: Sort) -> Self {
        Self { sort, pending: None }
    }

    /// The note this depends on was found. Did the sort change?
    pub fn settle(&mut self, id: &EventId, author: &PublicKey) -> bool {
        let Some((me, about, otherwise)) = self.pending else { return false };
        if about != *id {
            return false;
        }
        self.pending = None;
        let before = self.sort;
        if *author != me {
            self.sort = otherwise;
        }
        self.sort != before
    }

    /// The note this waits for.
    pub fn waits_for(&self) -> Option<EventId> {
        self.pending.map(|(_, id, _)| id)
    }
}

/// A dated event may be a little ahead of this computer's clock; further
/// ahead than this it isn't news yet.
const CLOCK_SLACK: u64 = 5 * 60;

fn from_the_future(e: &Event) -> bool {
    e.created_at.as_secs() > Timestamp::now().as_secs() + CLOCK_SLACK
}

/// Could this be news to them: not their own doing, nor dated in the future?
pub fn is_news(e: &Event, me: &PublicKey) -> bool {
    e.pubkey != *me && !from_the_future(e)
}

/// The signed request inside a zap receipt (who zapped, and their words).
pub fn zap_request(receipt: &Event) -> Option<Event> {
    if receipt.kind != Kind::ZapReceipt {
        return None;
    }
    let json = receipt.tags.iter().find(|t| t.kind() == "description").and_then(|t| t.content())?;
    Event::from_json(json).ok().filter(|r| r.kind == Kind::ZapRequest)
}

/// Who did it: the zapper for a zap (the receipt itself is signed by a
/// wallet service), the author for everything else. The zapper's signature
/// is checked, so nobody can pass a receipt off as from someone you follow.
pub fn actor(e: &Event) -> PublicKey {
    zap_request(e).filter(|r| r.verify().is_ok()).map_or(e.pubkey, |r| r.pubkey)
}

/// The notes whose author decides the sort.
pub fn about(e: &Event) -> Vec<EventId> {
    match e.kind {
        // NIP-25: the last e tag is the note reacted to.
        Kind::Reaction => e.tags.event_ids().last().into_iter().collect(),
        Kind::Repost | Kind::GenericRepost => e.tags.event_ids().next().into_iter().collect(),
        _ => reply_parent(e).map(|p| p.id).into_iter().chain(quotes(e).map(|(id, _)| id)).collect(),
    }
}

/// `q` tags: the quoted event, and its author when the tag says.
fn quotes(e: &Event) -> impl Iterator<Item = (EventId, Option<PublicKey>)> + '_ {
    e.tags.iter().filter(|t| t.kind() == "q").filter_map(|t| {
        let s = t.as_slice();
        Some((EventId::from_hex(s.get(1)?).ok()?, s.get(3).and_then(|p| PublicKey::from_hex(p).ok())))
    })
}

/// Does the text name this person (`nostr:npub…`, `nostr:nprofile…`, or the
/// old `#[0]`)?
fn names(e: &Event, who: &PublicKey) -> bool {
    let text = &e.content;
    let named = ["npub1", "nprofile1"].iter().any(|start| {
        text.match_indices(start).any(|(at, _)| {
            let word: &str = &text[at..];
            let end = word.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(word.len());
            PublicKey::parse(&word[..end]).is_ok_and(|pk| pk == *who)
                || Nip19Profile::from_bech32(&word[..end]).is_ok_and(|p| p.public_key == *who)
        })
    });
    named
        || e.tags.iter().enumerate().any(|(i, t)| {
            t.kind() == "p" && t.content() == Some(who.to_hex().as_str()) && text.contains(&format!("#[{i}]"))
        })
}

/// An address tag (an article, a badge…) of this person's.
fn names_address_of(e: &Event, who: &PublicKey) -> bool {
    let hex = who.to_hex();
    e.tags
        .iter()
        .filter(|t| matches!(t.kind(), "a" | "q"))
        .filter_map(|t| t.content())
        .any(|a| a.split(':').nth(1) == Some(hex.as_str()))
}

/// Which sort of notification this is for `me`. `author_of`: who wrote a
/// note, when it's known. A note that isn't here yet goes by its tags, and
/// counts as being about you until it turns out otherwise (`Sorted::settle`).
pub fn sort(e: &Event, me: &PublicKey, author_of: impl Fn(&EventId) -> Option<PublicKey>) -> Sorted {
    let last_person = || e.tags.public_keys().last();
    // Yours if the author is you; if the author isn't known, perhaps.
    let about_mine = |id: EventId, hint: Option<PublicKey>, yes: Sort, no: Sort| match author_of(&id).or(hint) {
        Some(author) => Sorted::sure(if author == *me { yes } else { no }),
        None => Sorted { sort: yes, pending: Some((*me, id, no)) },
    };
    match e.kind {
        k if k.as_u16() == crate::migration::KIND_ATTESTATION_REQUEST => Sorted::sure(Sort::Vouch),
        // The money went to you, whoever's note it was for.
        Kind::ZapReceipt => {
            Sorted::sure(if e.tags.public_keys().next() == Some(*me) { Sort::Zap } else { Sort::Tagged })
        }
        Kind::Reaction | Kind::Repost | Kind::GenericRepost => {
            let yes = if e.kind == Kind::Reaction { Sort::Reaction } else { Sort::Repost };
            match about(e).first() {
                // The last p tag is the note's author (NIP-25), but apps
                // copy a whole thread's tags: only the note itself is sure.
                Some(id) if last_person() == Some(*me) => about_mine(*id, None, yes, Sort::Tagged),
                Some(id) => about_mine(*id, last_person(), yes, Sort::Tagged),
                None if names_address_of(e, me) => Sorted::sure(yes),
                None => Sorted::sure(Sort::Tagged),
            }
        }
        _ => {
            let words = if names(e, me) { Sort::Mention } else { Sort::Tagged };
            let quoted = || {
                if words == Sort::Mention {
                    return Sorted::sure(words);
                }
                let mut perhaps = None;
                for (id, hint) in quotes(e) {
                    let s = about_mine(id, hint, Sort::Quote, Sort::Tagged);
                    match (s.sort, s.pending.is_some()) {
                        (Sort::Quote, false) => return s,
                        (Sort::Quote, true) => perhaps = perhaps.or(Some(s)),
                        _ => {}
                    }
                }
                if names_address_of(e, me) && !is_reply(e) {
                    return Sorted::sure(Sort::Quote);
                }
                perhaps.unwrap_or(Sorted::sure(words))
            };
            if !is_reply(e) {
                return quoted();
            }
            let comment = e.kind == Kind::Comment || e.kind.as_u16() == KIND_VOICE_REPLY;
            match reply_parent(e) {
                Some(parent) => {
                    // NIP-22: the lowercase p is the parent's author.
                    let hint = parent.author.or_else(|| comment.then(|| e.tags.public_keys().next()).flatten());
                    let otherwise = quoted();
                    let reply = about_mine(parent.id, hint, Sort::Reply, otherwise.sort);
                    if reply.sort == Sort::Reply { reply } else { otherwise }
                }
                // A comment on an article or a web page.
                None if comment && e.tags.public_keys().next() == Some(*me) => Sorted::sure(Sort::Reply),
                None => quoted(),
            }
        }
    }
}

/// Something that happened to you, judged and sorted.
#[derive(Debug, Clone)]
pub struct Notice {
    pub event: Event,
    pub sort: Sort,
    pub who: PublicKey,
}

impl Core {
    /// Is it of a kind that notifies the signed-in account?
    pub fn is_notification(&self, e: &Event) -> bool {
        NOTIFICATION_KINDS.iter().any(|k| k.as_u16() == e.kind.as_u16())
    }

    /// Each event with its sort, going by the notes already here.
    pub async fn sort_notices(&self, me: &PublicKey, events: &[Event]) -> Vec<Sorted> {
        let authors = self.authors_of(events).await;
        events.iter().map(|e| sort(e, me, |id| authors.get(id).copied())).collect()
    }

    async fn authors_of(&self, events: &[Event]) -> HashMap<EventId, PublicKey> {
        let ids: Vec<EventId> =
            events.iter().flat_map(about).collect::<std::collections::HashSet<_>>().into_iter().collect();
        self.stored(&ids).await.into_iter().map(|e| (e.id, e.pubkey)).collect()
    }

    /// What of these is news for the account: not its own doing, not muted,
    /// not collapsed, a genuine zap if it's a zap, and about it rather than
    /// only tagging it. Newest first.
    pub async fn news_among(&self, me: &PublicKey, events: Vec<Event>) -> Vec<Notice> {
        let policy = FeedKind::Notifications.policy();
        let mutes = self.mutes().await;
        let events: Vec<Event> = events.into_iter().filter(|e| is_news(e, me) && !mutes.hides(e)).collect();
        let parents: Vec<EventId> = events.iter().filter_map(|e| reply_parent(e).map(|p| p.id)).collect();
        let posted: HashMap<EventId, Timestamp> =
            self.stored(&parents).await.into_iter().map(|e| (e.id, e.created_at)).collect();
        let sorts = self.sort_notices(me, &events).await;
        let mut out = Vec::new();
        for (event, sorted) in events.into_iter().zip(sorts) {
            let who = actor(&event);
            if sorted.sort == Sort::Tagged || who == *me {
                continue;
            }
            let parent_at = reply_parent(&event).and_then(|p| posted.get(&p.id).copied());
            if self.judge(&event, policy, parent_at).await != nm_trust::verdict::Verdict::Show {
                continue;
            }
            if event.kind == Kind::ZapReceipt && self.verify_zap(&event).await.is_err() {
                continue;
            }
            out.push(Notice { event, sort: sorted.sort, who });
        }
        out.sort_by(|a, b| b.event.created_at.cmp(&a.event.created_at).then(a.event.id.cmp(&b.event.id)));
        out
    }

    /// How many notifications came after you last looked (from the store:
    /// instant). Stops counting at 100.
    pub async fn unread_notices(&self) -> usize {
        let Some(me) = self.account().await else { return 0 };
        let since = self.notices_seen(&me).await;
        let filter = notification_filter(me).since(since + 1u64).limit(300);
        let events = self.store.query(filter).await.unwrap_or_default();
        self.news_among(&me, events.into_iter().collect()).await.len().min(100)
    }

    /// When this account last looked at its notifications. The first time
    /// ever it's now: old news isn't counted.
    pub async fn notices_seen(&self, account: &PublicKey) -> Timestamp {
        match self.seen_at(account).await {
            Some(at) => at,
            None => {
                let now = Timestamp::now();
                let _ = self.store.set_value(&scope(account), "seen", &now.as_secs().to_string()).await;
                now
            }
        }
    }

    async fn seen_at(&self, account: &PublicKey) -> Option<Timestamp> {
        let saved = self.store.get_value(&scope(account), "seen").await.ok().flatten()?;
        saved.parse::<u64>().ok().map(Timestamp::from)
    }

    /// You've looked at your notifications up to `at`. It only moves
    /// forward, and never past now: a note dated tomorrow would otherwise
    /// hide everything until then.
    pub async fn mark_notices_seen(&self, account: &PublicKey, at: Timestamp) {
        let at = at.min(Timestamp::now());
        if self.seen_at(account).await.is_none_or(|before| at > before) {
            let _ = self.store.set_value(&scope(account), "seen", &at.as_secs().to_string()).await;
        }
    }

    /// What happened to the account after `since`, asked of the relays
    /// once (see `notifications_since`), with the notes it's about looked
    /// up too so a long thread isn't taken for a reply to you.
    pub async fn news_since(self: &Arc<Self>, since: Timestamp, wait: Duration) -> Vec<Notice> {
        let Some(me) = self.account().await else { return Vec::new() };
        let fresh = self.notifications_since(since, wait).await;
        self.find_what_they_are_about(&me, &fresh, wait.min(Duration::from_secs(6))).await;
        self.news_among(&me, fresh).await
    }

    /// Fetch the notes these depend on, when they aren't here.
    pub async fn find_what_they_are_about(self: &Arc<Self>, me: &PublicKey, events: &[Event], wait: Duration) {
        let missing: Vec<EventId> = self.sort_notices(me, events).await.iter().filter_map(Sorted::waits_for).collect();
        if missing.is_empty() {
            return;
        }
        let hints: Vec<RelayUrl> = events.iter().filter_map(|e| reply_parent(e)?.relay).take(5).collect();
        let _ = tokio::time::timeout(wait, self.fetch_by_ids(&missing, &hints)).await;
    }
}

fn scope(account: &PublicKey) -> String {
    format!("notices:{}", account.to_hex())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(by: &Keys, kind: Kind, text: &str, tags: &[&[&str]]) -> Event {
        EventBuilder::new(kind, text)
            .tags(tags.iter().map(|t| Tag::parse(t.iter().copied()).unwrap()))
            .finalize(by)
            .unwrap()
    }

    struct World {
        me: Keys,
        them: Keys,
        mine: Event,
        theirs: Event,
    }

    impl World {
        fn new() -> Self {
            let (me, them) = (Keys::generate(), Keys::generate());
            let (mine, theirs) = (note(&me, Kind::TextNote, "mine", &[]), note(&them, Kind::TextNote, "theirs", &[]));
            Self { me, them, mine, theirs }
        }

        fn sort(&self, e: &Event) -> Sort {
            sort(e, &self.me.public_key(), |id| {
                [&self.mine, &self.theirs].into_iter().find(|n| n.id == *id).map(|n| n.pubkey)
            })
            .sort
        }
    }

    #[test]
    fn a_reply_is_one_to_you() {
        let w = World::new();
        let (mine, theirs, me) = (w.mine.id.to_hex(), w.theirs.id.to_hex(), w.me.public_key().to_hex());
        let to_me = note(&w.them, Kind::TextNote, "yes", &[&["e", &mine, "", "reply"], &["p", &me]]);
        assert_eq!(w.sort(&to_me), Sort::Reply);
        // A long thread you were once in.
        let thread = [&["e", mine.as_str(), "", "root"][..], &["e", &theirs, "", "reply"], &["p", &me]];
        assert_eq!(w.sort(&note(&w.them, Kind::TextNote, "no, you", &thread)), Sort::Tagged);
        // The same, but it speaks to you.
        let npub = w.me.public_key().to_bech32().unwrap();
        assert_eq!(w.sort(&note(&w.them, Kind::TextNote, &format!("ask nostr:{npub}."), &thread)), Sort::Mention);
        let comment = [&["e", theirs.as_str()][..], &["p", &w.them.public_key().to_hex()], &["p", &me]];
        assert_eq!(w.sort(&note(&w.them, Kind::Comment, "hm", &comment)), Sort::Tagged);
    }

    #[test]
    fn a_mass_mention_only_tags_you() {
        let w = World::new();
        let people: Vec<String> = (0..50).map(|_| Keys::generate().public_key().to_hex()).collect();
        let me = w.me.public_key().to_hex();
        let mut tags: Vec<Vec<&str>> = people.iter().map(|p| vec!["p", p.as_str()]).collect();
        tags.push(vec!["p", &me]);
        let tags: Vec<&[&str]> = tags.iter().map(Vec::as_slice).collect();
        assert_eq!(w.sort(&note(&w.them, Kind::TextNote, "gm everyone", &tags)), Sort::Tagged);
        // The old way of naming someone in the text.
        assert_eq!(w.sort(&note(&w.them, Kind::TextNote, "gm #[50]", &tags)), Sort::Mention);
    }

    #[test]
    fn quotes_and_likes_go_by_whose_note_it_is() {
        let w = World::new();
        let (mine, theirs, me) = (w.mine.id.to_hex(), w.theirs.id.to_hex(), w.me.public_key().to_hex());
        assert_eq!(w.sort(&note(&w.them, Kind::TextNote, "look", &[&["q", &mine], &["p", &me]])), Sort::Quote);
        assert_eq!(w.sort(&note(&w.them, Kind::TextNote, "look", &[&["q", &theirs], &["p", &me]])), Sort::Tagged);
        for (kind, yes) in [(Kind::Reaction, Sort::Reaction), (Kind::Repost, Sort::Repost)] {
            assert_eq!(w.sort(&note(&w.them, kind, "", &[&["e", &mine], &["p", &me]])), yes);
            // A like further down your thread carries your tag along.
            assert_eq!(w.sort(&note(&w.them, kind, "", &[&["e", &theirs], &["p", &me]])), Sort::Tagged);
        }
        let article = format!("30023:{me}:hello");
        assert_eq!(w.sort(&note(&w.them, Kind::Reaction, "+", &[&["a", &article], &["p", &me]])), Sort::Reaction);
    }

    #[test]
    fn a_note_not_here_yet_counts_until_it_turns_out_otherwise() {
        let w = World::new();
        let me = w.me.public_key();
        let parent = note(&w.them, Kind::TextNote, "not here", &[]).id;
        let reply = note(&w.them, Kind::TextNote, "?", &[&["e", &parent.to_hex(), "", "reply"], &["p", &me.to_hex()]]);
        let mut unsure = sort(&reply, &me, |_| None);
        assert_eq!((unsure.sort, unsure.waits_for()), (Sort::Reply, Some(parent)));
        let mut other = unsure.clone();
        assert!(!unsure.settle(&parent, &me), "it was yours after all");
        assert!(other.settle(&parent, &w.them.public_key()));
        assert_eq!((other.sort, other.waits_for()), (Sort::Tagged, None));
    }

    #[test]
    fn a_zap_is_from_the_zapper_and_cannot_be_passed_off() {
        let (zapper, wallet, me) = (Keys::generate(), Keys::generate(), Keys::generate().public_key());
        let request = note(&zapper, Kind::ZapRequest, "", &[&["p", &me.to_hex()]]);
        let receipt = |json: &str| note(&wallet, Kind::ZapReceipt, "", &[&["p", &me.to_hex()], &["description", json]]);
        assert_eq!(actor(&receipt(&request.as_json())), zapper.public_key());
        let forged = request.as_json().replace(&zapper.public_key().to_hex(), &me.to_hex());
        assert_eq!(actor(&receipt(&forged)), wallet.public_key(), "an unsigned claim counts for nothing");
    }
}
