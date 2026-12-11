//! Polls (NIP-88): vote (kind 1018) and count: one vote per person, their
//! latest within the poll's time, read from the poll's relays.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::pow::MiningJob;
use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

#[derive(Debug, Clone, Default, Serialize)]
pub struct Tally {
    /// Votes per option id.
    pub counts: HashMap<String, u32>,
    pub voters: u32,
    /// What you chose, if you voted.
    pub mine: Vec<String>,
    pub ended: bool,
}

fn options(poll: &Event) -> Vec<String> {
    poll.tags.iter().filter(|t| t.kind() == "option").filter_map(|t| t.content().map(String::from)).collect()
}

fn ends(poll: &Event) -> Option<Timestamp> {
    poll.tags
        .iter()
        .find(|t| t.kind() == "endsAt")
        .and_then(|t| t.content())
        .and_then(|s| s.parse::<u64>().ok())
        .map(Timestamp::from_secs)
}

fn multi(poll: &Event) -> bool {
    poll.tags.iter().any(|t| t.kind() == "polltype" && t.content() == Some("multiplechoice"))
}

/// What a vote chose, by the poll's rules (first response for single
/// choice; each valid option once for multiple choice).
fn choices(poll: &Event, vote: &Event) -> Vec<String> {
    let valid: HashSet<String> = options(poll).into_iter().collect();
    let mut out: Vec<String> = Vec::new();
    for r in vote.tags.iter().filter(|t| t.kind() == "response").filter_map(|t| t.content()) {
        if valid.contains(r) && !out.iter().any(|o| o == r) {
            out.push(r.to_string());
            if !multi(poll) {
                break;
            }
        }
    }
    out
}

/// Count votes: one per person, the latest before the poll ended.
pub fn tally(poll: &Event, votes: &[Event], me: Option<&PublicKey>) -> Tally {
    let end = ends(poll);
    let mut latest: HashMap<PublicKey, &Event> = HashMap::new();
    for v in votes {
        if v.kind != Kind::Custom(1018) || !v.tags.event_ids().any(|id| id == poll.id) {
            continue;
        }
        if end.is_some_and(|e| v.created_at > e) || v.created_at < poll.created_at {
            continue;
        }
        if latest.get(&v.pubkey).is_none_or(|old| v.created_at > old.created_at) {
            latest.insert(v.pubkey, v);
        }
    }
    let mut t = Tally { ended: end.is_some_and(|e| e < Timestamp::now()), ..Default::default() };
    for (who, v) in latest {
        let picked = choices(poll, v);
        if picked.is_empty() {
            continue;
        }
        t.voters += 1;
        for p in &picked {
            *t.counts.entry(p.clone()).or_default() += 1;
        }
        if Some(&who) == me {
            t.mine = picked;
        }
    }
    t
}

impl Core {
    async fn poll_relays(&self, poll: &Event) -> Vec<RelayUrl> {
        let mut relays: Vec<RelayUrl> = poll
            .tags
            .iter()
            .filter(|t| t.kind() == "relay")
            .filter_map(|t| t.content())
            .filter_map(|u| RelayUrl::parse(u).ok())
            .take(6)
            .collect();
        relays.extend(self.bootstrap_relays.iter().cloned());
        relays.sort();
        relays.dedup();
        relays
    }

    /// The poll's current results.
    pub async fn poll_tally(&self, poll: &Event) -> Tally {
        let filter = Filter::new().kind(Kind::Custom(1018)).event(poll.id).limit(5000);
        let mut votes: Vec<Event> =
            self.store.query(filter.clone()).await.map(|s| s.into_iter().collect()).unwrap_or_default();
        let relays = self.poll_relays(poll).await;
        for r in &relays {
            let _ = self.client.add_relay(r.clone()).capabilities(RelayCapabilities::READ).await;
            let _ = self.client.try_connect_relay(r.clone(), Duration::from_secs(3)).await;
        }
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
        if let Ok(found) = self.client.fetch_events(target).timeout(Duration::from_secs(6)).await {
            use nm_store::nostr_database::NostrDatabase;
            for v in found.iter() {
                let _ = self.store.save_event(v).await;
            }
            votes.extend(found);
        }
        let me = self.account().await;
        tally(poll, &votes, me.as_ref())
    }

    /// Vote: a kind 1018 to the poll's relays (and your own).
    pub async fn vote(self: &Arc<Self>, poll: &Event, picked: &[String]) -> Result<Published, CoreError> {
        let valid = options(poll);
        let mut picked: Vec<String> = picked.iter().filter(|p| valid.contains(p)).cloned().collect();
        picked.dedup();
        if !multi(poll) {
            picked.truncate(1);
        }
        if picked.is_empty() {
            return Err(CoreError::Publish("choose an option".into()));
        }
        if ends(poll).is_some_and(|e| e < Timestamp::now()) {
            return Err(CoreError::Publish("this poll has ended".into()));
        }
        let mut tags = vec![Tag::event(poll.id)];
        tags.extend(picked.iter().map(|p| Tag::parse(["response", p.as_str()]).expect("two strings")));
        let builder = EventBuilder::new(Kind::Custom(1018), "").tags(tags);
        let published = self.publish(builder, PowChoice::Off, MiningJob::default()).await?;
        // The poll's relays too, where counters look.
        let relays = self.poll_relays(poll).await;
        let _ = self.client.send_event(&published.event).to(relays).await;
        Ok(published)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_vote_per_person_latest_wins_within_time() {
        let author = Keys::generate();
        let poll = EventBuilder::new(Kind::Custom(1068), "Q?")
            .tags([
                Tag::parse(["option", "a", "A"]).unwrap(),
                Tag::parse(["option", "b", "B"]).unwrap(),
                Tag::parse(["endsAt", &(Timestamp::now().as_secs() + 1000).to_string()]).unwrap(),
            ])
            .custom_created_at(Timestamp::from_secs(Timestamp::now().as_secs() - 100))
            .finalize(&author)
            .unwrap();
        let vote = |k: &Keys, at: u64, picks: &[&str]| {
            let mut tags = vec![Tag::event(poll.id)];
            tags.extend(picks.iter().map(|p| Tag::parse(["response", *p]).unwrap()));
            EventBuilder::new(Kind::Custom(1018), "")
                .tags(tags)
                .custom_created_at(Timestamp::from_secs(Timestamp::now().as_secs() - 100 + at))
                .finalize(k)
                .unwrap()
        };
        let (x, y, z) = (Keys::generate(), Keys::generate(), Keys::generate());
        let votes = vec![
            vote(&x, 1, &["a"]),
            vote(&x, 5, &["b"]),      // x changed their mind
            vote(&y, 2, &["b", "a"]), // single choice: first counts
            vote(&z, 3, &["nope"]),   // not an option
            vote(&z, 5000, &["a"]),   // after the end
        ];
        let t = tally(&poll, &votes, Some(&x.public_key()));
        assert_eq!(t.voters, 2);
        assert_eq!(t.counts.get("b"), Some(&2));
        assert_eq!(t.counts.get("a"), None);
        assert_eq!(t.mine, vec!["b"]);
    }
}
