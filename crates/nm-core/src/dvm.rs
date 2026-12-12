//! NIP-90 content discovery: a data vending machine (DVM) answers a kind
//! 5300 request with a kind 6300 list of notes, which a column then shows.
//!
//! Privacy: each request is signed with a throwaway key made for it, never
//! your key, so a DVM doesn't learn who's asking (and your signer isn't
//! asked to sign anything).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::{Core, CoreError};

pub const KIND_REQUEST: u16 = 5300;
pub const KIND_RESULT: u16 = 6300;
pub const KIND_FEEDBACK: u16 = 7000;
pub const KIND_HANDLER: u16 = 31990;
/// Answers are reused this long (a column reloading doesn't ask again).
const FRESH: Duration = Duration::from_secs(10 * 60);
const MAX_RESULTS: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct Dvm {
    pub pubkey: String,
    pub npub: String,
    pub name: String,
    pub about: String,
    pub picture: String,
    /// How many people you follow follow it (or its author).
    pub followed_by: u32,
}

/// Each DVM's last answer and when it came.
type Answers = Mutex<HashMap<PublicKey, (Instant, Vec<EventId>)>>;

fn cache() -> &'static Answers {
    static C: OnceLock<Answers> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Note ids in a 6300 result: its content is a JSON list of tags
/// (`[["e", id], …]`); some DVMs also put `e` tags on the event itself.
pub fn result_ids(result: &Event) -> Vec<EventId> {
    let mut out: Vec<EventId> = Vec::new();
    if let Ok(tags) = serde_json::from_str::<Vec<Vec<String>>>(&result.content) {
        out.extend(
            tags.iter()
                .filter(|t| t.first().map(String::as_str) == Some("e"))
                .filter_map(|t| EventId::from_hex(t.get(1)?).ok()),
        );
    }
    if out.is_empty() {
        out.extend(result.tags.iter().filter(|t| t.kind() == "e").filter_map(|t| EventId::from_hex(t.content()?).ok()));
        // The request's own `e` (for some DVMs) isn't a result.
        out.retain(|id| {
            !result.tags.iter().any(|t| t.kind() == "request" && t.content().is_some_and(|c| c.contains(&id.to_hex())))
        });
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|id| seen.insert(*id));
    out.truncate(MAX_RESULTS);
    out
}

impl Core {
    fn dvm_relays(&self) -> Vec<RelayUrl> {
        let mut relays = self.bootstrap_relays.clone();
        relays.extend(self.discovery_relays.iter().cloned());
        relays.sort();
        relays.dedup();
        relays
    }

    /// Content discovery DVMs (31990 handlers for kind 5300), the ones
    /// people you follow know first.
    pub async fn discovery_dvms(&self, limit: usize) -> Vec<Dvm> {
        use nm_store::nostr_database::NostrDatabase;
        let f = Filter::new()
            .kind(Kind::from(KIND_HANDLER))
            .custom_tag(SingleLetterTag::from_char('k').expect("k is a letter"), "5300")
            .limit(200);
        let relays = self.dvm_relays();
        if let Ok(found) = self
            .client
            .fetch_events(ReqTarget::manual(relays.into_iter().map(|r| (r, vec![f.clone()]))))
            .timeout(Duration::from_secs(6))
            .await
        {
            for e in found {
                let _ = self.store.save_event(&e).await;
            }
        }
        let handlers: Vec<Event> = self.store.query(f).await.map(|e| e.into_iter().collect()).unwrap_or_default();
        let mut out: Vec<Dvm> = Vec::new();
        for h in handlers {
            if out.iter().any(|d| d.pubkey == h.pubkey.to_hex()) {
                continue;
            }
            let meta = Metadata::from_json(&h.content).unwrap_or_default();
            let score = self.score(&h.pubkey).await;
            if score.flagged_by > 0 {
                continue;
            }
            let name = meta.display_name.clone().or(meta.name.clone()).unwrap_or_default();
            if name.trim().is_empty() {
                continue;
            }
            out.push(Dvm {
                pubkey: h.pubkey.to_hex(),
                npub: h.pubkey.to_bech32().unwrap_or_default(),
                name: name.chars().take(60).collect(),
                about: meta.about.unwrap_or_default().chars().take(240).collect(),
                picture: meta.picture.filter(|p| p.starts_with("https://")).unwrap_or_default(),
                followed_by: score.followed_by,
            });
        }
        out.sort_by(|a, b| b.followed_by.cmp(&a.followed_by).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        out.truncate(limit);
        out
    }

    /// Ask a discovery DVM for notes (cached for a while). The notes
    /// themselves are fetched so a column can show them.
    pub async fn dvm_ids(self: &Arc<Self>, dvm: &PublicKey) -> Result<Vec<EventId>, CoreError> {
        if let Some((at, ids)) = cache().lock().unwrap().get(dvm)
            && at.elapsed() < FRESH
        {
            return Ok(ids.clone());
        }
        let relays = self.dvm_relays();
        if relays.is_empty() {
            return Err(CoreError::Publish("no relays to reach the DVM on".into()));
        }
        let throwaway = Keys::generate();
        let mut relay_tag = vec!["relays".to_string()];
        relay_tag.extend(relays.iter().map(|r| r.to_string()));
        let request = EventBuilder::new(Kind::from(KIND_REQUEST), "")
            .tags([Tag::public_key(*dvm), Tag::parse(relay_tag).map_err(|e| CoreError::Publish(e.to_string()))?])
            .finalize(&throwaway)
            .map_err(|e| CoreError::Publish(e.to_string()))?;
        for r in &relays {
            let _ =
                self.client.add_relay(r.clone()).capabilities(RelayCapabilities::READ | RelayCapabilities::WRITE).await;
            let _ = self.client.try_connect_relay(r.clone(), Duration::from_secs(3)).await;
        }
        self.client
            .send_event(&request)
            .to(relays.clone())
            .await
            .map_err(|e| CoreError::Publish(format!("couldn't reach the DVM: {e}")))?;
        let answers =
            Filter::new().kinds([Kind::from(KIND_RESULT), Kind::from(KIND_FEEDBACK)]).author(*dvm).event(request.id);
        let deadline = Instant::now() + Duration::from_secs(25);
        while Instant::now() < deadline {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![answers.clone()])));
            let Ok(found) = self.client.fetch_events(target).timeout(Duration::from_secs(4)).await else { continue };
            if let Some(result) = found.iter().filter(|e| e.kind.as_u16() == KIND_RESULT).max_by_key(|e| e.created_at) {
                let ids = result_ids(result);
                if !ids.is_empty() {
                    self.fetch_by_ids(&ids, &relays).await;
                }
                cache().lock().unwrap().insert(*dvm, (Instant::now(), ids.clone()));
                return Ok(ids);
            }
            let status = found
                .iter()
                .filter(|e| e.kind.as_u16() == KIND_FEEDBACK)
                .filter_map(|e| {
                    e.tags.iter().find(|t| t.kind() == "status").and_then(|t| t.content()).map(str::to_string)
                })
                .next();
            match status.as_deref() {
                Some("payment-required") => {
                    return Err(CoreError::Publish("this DVM asks to be paid first; pick another one".into()));
                }
                Some("error") => return Err(CoreError::Publish("the DVM said it couldn't do it".into())),
                _ => {}
            }
        }
        Err(CoreError::Publish("the DVM didn't answer in time".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_come_from_content_or_tags() {
        let k = Keys::generate();
        let (a, b) = (EventId::from_byte_array([1; 32]), EventId::from_byte_array([2; 32]));
        let content = serde_json::to_string(&vec![
            vec!["e".to_string(), a.to_hex()],
            vec!["e".into(), b.to_hex()],
            vec!["e".into(), a.to_hex()],
        ])
        .unwrap();
        let r = EventBuilder::new(Kind::from(KIND_RESULT), content).finalize(&k).unwrap();
        assert_eq!(result_ids(&r), vec![a, b]);
        let tagged = EventBuilder::new(Kind::from(KIND_RESULT), "not json").tag(Tag::event(b)).finalize(&k).unwrap();
        assert_eq!(result_ids(&tagged), vec![b]);
    }
}
