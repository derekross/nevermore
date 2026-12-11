//! Badges (NIP-58): someone's chosen badges (kind 10008, or the older 30008
//! `d=profile_badges`), each an `a` (badge definition 30009) followed by an
//! `e` (the award, kind 8). A badge is shown only if the award exists, was
//! issued by the definition's author, and names this person.

use std::sync::Arc;
use std::time::Duration;

use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::Core;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Badge {
    pub name: String,
    pub description: String,
    /// https image (thumbnail when available).
    pub image: String,
    pub issuer: String,
}

/// (definition coordinate, award id) pairs in order.
pub fn badge_pairs(list: &Event) -> Vec<(Coordinate, EventId)> {
    let tags: Vec<&Tag> = list.tags.iter().collect();
    let mut out = Vec::new();
    for w in tags.windows(2) {
        if w[0].kind() == "a"
            && w[1].kind() == "e"
            && let (Some(a), Some(e)) = (w[0].content(), w[1].content())
            && let (Ok(c), Ok(id)) = (Coordinate::parse(a), EventId::from_hex(e))
            && c.kind == Kind::BadgeDefinition
        {
            out.push((c, id));
        }
    }
    out
}

fn tag_value(e: &Event, name: &str) -> Option<String> {
    e.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content()).map(str::to_string)
}

/// The badge if the award is genuine for `owner`.
pub fn verify_badge(owner: &PublicKey, def: &Event, award: &Event) -> Option<Badge> {
    let d = tag_value(def, "d")?;
    let coord = format!("30009:{}:{}", def.pubkey.to_hex(), d);
    let ok = award.kind == Kind::BadgeAward
        && award.pubkey == def.pubkey
        && award.tags.iter().any(|t| t.kind() == "a" && t.content() == Some(coord.as_str()))
        && award.tags.public_keys().any(|p| p == *owner);
    if !ok {
        return None;
    }
    let image = tag_value(def, "thumb").or_else(|| tag_value(def, "image")).filter(|u| u.starts_with("https://"));
    Some(Badge {
        name: tag_value(def, "name").unwrap_or(d).chars().take(60).collect(),
        description: tag_value(def, "description").unwrap_or_default().chars().take(300).collect(),
        image: image.unwrap_or_default(),
        issuer: def.pubkey.to_hex(),
    })
}

impl Core {
    /// Someone's displayed badges (fetches what's missing, up to ~8 s).
    pub async fn profile_badges(self: &Arc<Self>, owner: &PublicKey) -> Vec<Badge> {
        let lists = Filter::new().author(*owner).kinds([Kind::ProfileBadges, Kind::Custom(30008)]);
        if let Ok(events) = self.client.fetch_events(lists.clone()).timeout(Duration::from_secs(6)).await {
            self.announce(events.into_iter().collect());
        }
        let Ok(found) = self.store.query(lists).await else { return Vec::new() };
        let list = found
            .into_iter()
            .filter(|e| e.kind == Kind::ProfileBadges || tag_value(e, "d").as_deref() == Some("profile_badges"))
            .max_by_key(|e| e.created_at);
        let Some(list) = list else { return Vec::new() };
        let pairs: Vec<(Coordinate, EventId)> = badge_pairs(&list).into_iter().take(24).collect();
        if pairs.is_empty() {
            return Vec::new();
        }
        let awards = self.fetch_by_ids(&pairs.iter().map(|(_, e)| *e).collect::<Vec<_>>(), &[]).await;
        let defs_filter = Filter::new()
            .kind(Kind::BadgeDefinition)
            .authors(pairs.iter().map(|(c, _)| c.public_key))
            .identifiers(pairs.iter().map(|(c, _)| c.identifier.clone()));
        if let Ok(events) = self.client.fetch_events(defs_filter.clone()).timeout(Duration::from_secs(6)).await {
            self.announce(events.into_iter().collect());
        }
        let defs: Vec<Event> = self.store.query(defs_filter).await.map(|s| s.into_iter().collect()).unwrap_or_default();
        pairs
            .iter()
            .filter_map(|(c, id)| {
                let def = defs
                    .iter()
                    .find(|d| d.pubkey == c.public_key && tag_value(d, "d").as_deref() == Some(&c.identifier))?;
                let award = awards.iter().find(|a| a.id == *id)?;
                verify_badge(owner, def, award)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_genuine_awards_count() {
        let (issuer, owner, faker) = (Keys::generate(), Keys::generate(), Keys::generate());
        let def = EventBuilder::new(Kind::BadgeDefinition, "")
            .tags([
                Tag::identifier("bitfest-2026"),
                Tag::parse(["name", "BitFest 2026 speaker"]).unwrap(),
                Tag::parse(["image", "https://example.com/badge.png"]).unwrap(),
            ])
            .finalize(&issuer)
            .unwrap();
        let coord = format!("30009:{}:bitfest-2026", issuer.public_key().to_hex());
        let award = |by: &Keys| {
            EventBuilder::new(Kind::BadgeAward, "")
                .tags([Tag::parse(["a", &coord]).unwrap(), Tag::public_key(owner.public_key())])
                .finalize(by)
                .unwrap()
        };
        let b = verify_badge(&owner.public_key(), &def, &award(&issuer)).expect("real award");
        assert_eq!(b.name, "BitFest 2026 speaker");
        assert!(verify_badge(&owner.public_key(), &def, &award(&faker)).is_none(), "self-made award");
        assert!(verify_badge(&faker.public_key(), &def, &award(&issuer)).is_none(), "someone else's award");

        let list = EventBuilder::new(Kind::ProfileBadges, "")
            .tags([Tag::parse(["a", &coord]).unwrap(), Tag::event(award(&issuer).id)])
            .finalize(&owner)
            .unwrap();
        assert_eq!(badge_pairs(&list).len(), 1);
    }
}
