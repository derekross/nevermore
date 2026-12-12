//! One verdict per note: show it, collapse it (with a reason), or hide it.
//! Collapse, never delete: collapsed notes stay one click away.

use nostr::prelude::*;

use crate::spam;
use crate::wot::{Hop, Score};

#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    /// Their content repeats across many posts.
    Flooding,
    TooManyHashtags,
    /// Replied within seconds of the post.
    TooFast,
    /// Reported or muted by this many people you follow.
    Flagged(u32),
    /// Outside your network, below the column's minimum trust.
    LowTrust,
    /// nspam scored their recent replies as spam.
    LikelySpam,
    /// People you trust say this key was compromised (posted after that).
    Compromised,
}

impl Reason {
    pub fn describe(&self) -> String {
        match self {
            Reason::Flooding => "posting the same thing repeatedly".into(),
            Reason::TooManyHashtags => "too many hashtags".into(),
            Reason::TooFast => "replied within seconds".into(),
            Reason::Flagged(n) => format!("muted or reported by {n} people you follow"),
            Reason::LowTrust => "outside your network".into(),
            Reason::LikelySpam => "likely spam".into(),
            Reason::Compromised => "⚠ people you trust say this account was compromised".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Show normally.
    Show,
    /// Collapse behind "Hidden: <reason> · Show".
    Collapse(Reason),
    /// You muted them (or the thread / a word). Not shown.
    Hide,
}

/// What the column asks of a note.
#[derive(Debug, Clone, Copy, Default)]
pub struct Policy {
    /// Collapse authors below this rank who aren't in your network (0 = off).
    pub min_rank: u8,
    /// This column's rank rule follows the "only from my network" setting
    /// (notifications) instead of always applying.
    pub network_rule: bool,
}

/// Everything known about a note when judging it.
pub struct Facts<'a> {
    pub event: &'a Event,
    pub score: Score,
    pub safelisted: bool,
    pub muted: bool,
    pub flooding: bool,
    /// For replies: when the parent was posted.
    pub parent_created_at: Option<Timestamp>,
    /// nspam said this author looks like a reply spammer.
    pub nspam_flag: bool,
    /// The note carries enough proof of work that you let it past the
    /// trust rule (an optional setting). Spam checks still apply.
    pub pow_pass: bool,
}

pub fn judge(f: &Facts, policy: Policy) -> Verdict {
    if f.muted {
        return Verdict::Hide;
    }
    // Never second-guess yourself, people you follow, or your safelist.
    if f.safelisted || matches!(f.score.hop, Hop::Me | Hop::Follow) {
        return Verdict::Show;
    }
    if f.score.flagged_by >= spam::REPORT_LIMIT {
        return Verdict::Collapse(Reason::Flagged(f.score.flagged_by));
    }
    if f.flooding {
        return Verdict::Collapse(Reason::Flooding);
    }
    if spam::too_many_hashtags(f.event) {
        return Verdict::Collapse(Reason::TooManyHashtags);
    }
    if let Some(parent) = f.parent_created_at
        && spam::too_fast_reply(f.event, parent)
    {
        return Verdict::Collapse(Reason::TooFast);
    }
    if f.nspam_flag {
        return Verdict::Collapse(Reason::LikelySpam);
    }
    if policy.min_rank > 0 && f.score.rank < policy.min_rank && !f.pow_pass {
        return Verdict::Collapse(Reason::LowTrust);
    }
    Verdict::Show
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(e: &Event, hop: Hop, rank: u8) -> Facts<'_> {
        Facts {
            event: e,
            score: Score { hop, rank, followed_by: 0, flagged_by: 0 },
            safelisted: false,
            muted: false,
            flooding: false,
            parent_created_at: None,
            nspam_flag: false,
            pow_pass: false,
        }
    }

    #[test]
    fn proof_of_work_passes_the_trust_rule_but_not_spam_checks() {
        let k = Keys::generate();
        let e = EventBuilder::new(Kind::TextNote, "a stranger's reply").finalize(&k).unwrap();
        let strict = Policy { min_rank: 5, network_rule: false };
        let mut f = facts(&e, Hop::Unknown, 0);
        assert_eq!(judge(&f, strict), Verdict::Collapse(Reason::LowTrust));
        f.pow_pass = true;
        assert_eq!(judge(&f, strict), Verdict::Show);
        f.nspam_flag = true;
        assert_eq!(judge(&f, strict), Verdict::Collapse(Reason::LikelySpam));
    }

    #[test]
    fn follows_are_never_collapsed() {
        let k = Keys::generate();
        let tags: Vec<Tag> = (0..20).map(|i| Tag::hashtag(format!("t{i}"))).collect();
        let e = EventBuilder::new(Kind::TextNote, "x").tags(tags).finalize(&k).unwrap();
        let mut f = facts(&e, Hop::Follow, 100);
        f.flooding = true;
        assert_eq!(judge(&f, Policy { min_rank: 50, network_rule: false }), Verdict::Show);
    }

    #[test]
    fn strangers_get_reasons() {
        let k = Keys::generate();
        let e = EventBuilder::new(Kind::TextNote, "x").finalize(&k).unwrap();
        assert_eq!(judge(&facts(&e, Hop::Unknown, 0), Policy::default()), Verdict::Show);
        assert_eq!(
            judge(&facts(&e, Hop::Unknown, 0), Policy { min_rank: 5, network_rule: false }),
            Verdict::Collapse(Reason::LowTrust)
        );
        let mut f = facts(&e, Hop::FollowOfFollow, 60);
        f.nspam_flag = true;
        assert_eq!(judge(&f, Policy::default()), Verdict::Collapse(Reason::LikelySpam));
    }

    #[test]
    fn mutes_hide_even_follows() {
        let k = Keys::generate();
        let e = EventBuilder::new(Kind::TextNote, "x").finalize(&k).unwrap();
        let mut f = facts(&e, Hop::Follow, 100);
        f.muted = true;
        assert_eq!(judge(&f, Policy::default()), Verdict::Hide);
    }
}
