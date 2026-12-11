//! Calendar RSVPs (NIP-52 kind 31925): answer an event, and count answers
//! (each person's latest).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::pow::MiningJob;
use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

pub const STATUSES: [&str; 3] = ["accepted", "tentative", "declined"];

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Rsvps {
    pub accepted: u32,
    pub tentative: u32,
    pub declined: u32,
    /// Your answer, if you gave one.
    pub mine: Option<String>,
}

fn is_calendar_event(e: &Event) -> bool {
    matches!(e.kind.as_u16(), 31922 | 31923)
}

fn address(e: &Event) -> String {
    format!("{}:{}:{}", e.kind.as_u16(), e.pubkey.to_hex(), e.tags.identifier().unwrap_or_default())
}

/// Count answers: each person's latest RSVP that names this event.
pub fn count(event: &Event, answers: &[Event], me: Option<PublicKey>) -> Rsvps {
    let a = address(event);
    let mut latest: HashMap<PublicKey, &Event> = HashMap::new();
    for r in answers.iter().filter(|r| r.kind.as_u16() == 31925) {
        if !r.tags.iter().any(|t| t.kind() == "a" && t.content() == Some(a.as_str())) {
            continue;
        }
        let slot = latest.entry(r.pubkey).or_insert(r);
        if r.created_at > slot.created_at {
            *slot = r;
        }
    }
    let mut out = Rsvps::default();
    for (who, r) in latest {
        let status = r.tags.iter().find(|t| t.kind() == "status").and_then(|t| t.content()).unwrap_or("");
        match status {
            "accepted" => out.accepted += 1,
            "tentative" => out.tentative += 1,
            "declined" => out.declined += 1,
            _ => continue,
        }
        if Some(who) == me {
            out.mine = Some(status.to_string());
        }
    }
    out
}

impl Core {
    async fn rsvp_events(&self, event: &Event) -> Vec<Event> {
        let filter = Filter::new()
            .kind(Kind::from(31925))
            .custom_tag(SingleLetterTag::from_char('a').expect("a"), address(event))
            .limit(500);
        let mut all: Vec<Event> =
            self.store.query(filter.clone()).await.map(|s| s.into_iter().collect()).unwrap_or_default();
        let mut relays = self.bootstrap_relays.clone();
        relays.extend(self.own_relays(&event.pubkey).await);
        relays.sort();
        relays.dedup();
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
        if let Ok(more) = self.client.fetch_events(target).timeout(Duration::from_secs(6)).await {
            for e in more {
                if !all.iter().any(|a| a.id == e.id) {
                    all.push(e);
                }
            }
        }
        all
    }

    pub async fn rsvps(&self, event: &Event) -> Rsvps {
        if !is_calendar_event(event) {
            return Rsvps::default();
        }
        let answers = self.rsvp_events(event).await;
        count(event, &answers, self.account().await)
    }

    /// Answer an event: "accepted", "tentative" or "declined". Replaces your
    /// earlier answer (same `d`).
    pub async fn rsvp(self: &Arc<Self>, event: &Event, status: &str) -> Result<Published, CoreError> {
        if !is_calendar_event(event) {
            return Err(CoreError::Publish("that isn't a calendar event".into()));
        }
        if !STATUSES.contains(&status) {
            return Err(CoreError::Publish("unknown answer".into()));
        }
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let a = address(event);
        let earlier = self
            .rsvp_events(event)
            .await
            .into_iter()
            .filter(|r| r.pubkey == me)
            .max_by_key(|r| r.created_at)
            .and_then(|r| r.tags.identifier().map(String::from));
        let d = earlier.unwrap_or_else(|| {
            let n: u64 = rand::random();
            format!("{n:016x}")
        });
        let tag = |v: &[&str]| Tag::parse(v.iter().copied()).map_err(|e| CoreError::Publish(e.to_string()));
        let builder = EventBuilder::new(Kind::from(31925), "").tags([
            Tag::identifier(d),
            tag(&["a", &a])?,
            Tag::event(event.id),
            tag(&["status", status])?,
            Tag::public_key(event.pubkey),
        ]);
        let published = self.publish(builder, PowChoice::Off, MiningJob::default()).await?;
        // The organizer's relays too, where others count.
        let theirs = self.own_relays(&event.pubkey).await;
        if !theirs.is_empty() {
            let _ = self.client.send_event(&published.event).to(theirs).await;
        }
        Ok(published)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_answer_per_person_counts() {
        let host = Keys::generate();
        let (a, b) = (Keys::generate(), Keys::generate());
        let ev = EventBuilder::new(Kind::from(31923), "meetup").tag(Tag::identifier("m1")).finalize(&host).unwrap();
        let at = address(&ev);
        let rsvp = |k: &Keys, s: &str, t: u64, addr: &str| {
            EventBuilder::new(Kind::from(31925), "")
                .tags([Tag::identifier("x"), Tag::parse(["a", addr]).unwrap(), Tag::parse(["status", s]).unwrap()])
                .custom_created_at(Timestamp::from_secs(t))
                .finalize(k)
                .unwrap()
        };
        let answers = vec![
            rsvp(&a, "tentative", 100, &at),
            rsvp(&a, "accepted", 200, &at), // changed their mind
            rsvp(&b, "declined", 150, &at),
            rsvp(&b, "accepted", 160, "31923:00:other"), // another event
        ];
        let r = count(&ev, &answers, Some(a.public_key()));
        assert_eq!(r, Rsvps { accepted: 1, tentative: 0, declined: 1, mine: Some("accepted".into()) });
    }
}
