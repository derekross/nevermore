//! What the phone's settings show and change: your relay lists, your media
//! servers and who you've muted. These are your account's (they sync with
//! the desktop); how the app looks is kept per device, in the app itself.

use nm_core::nostr_sdk::prelude::*;

use crate::messages::Who;
use crate::{Mobile, MobileError, failed};

#[derive(Debug, Clone, uniffi::Record)]
pub struct RelayLists {
    /// Where you post (public outbox).
    pub outbox: Vec<String>,
    /// Where others reach you (public inbox).
    pub inbox: Vec<String>,
    /// Where private messages for you go.
    pub dm: Vec<String>,
    pub search: Vec<String>,
    /// Every post also goes here.
    pub broadcast: Vec<String>,
    /// Profile and relay-list lookups.
    pub indexer: Vec<String>,
    /// Never connected to.
    pub blocked: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Muted {
    pub people: Vec<Who>,
    pub words: Vec<String>,
    pub hashtags: Vec<String>,
    /// Muted threads (their note ids).
    pub threads: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct MediaServers {
    pub servers: Vec<String>,
    /// False: these are Nevermore's defaults, you haven't chosen any yet.
    pub yours: bool,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    pub async fn relay_lists(&self) -> RelayLists {
        let c = self.core.relay_config().await;
        RelayLists {
            outbox: c.outbox,
            inbox: c.inbox,
            dm: c.dm,
            search: c.search,
            broadcast: c.broadcast,
            indexer: c.indexer,
            blocked: c.blocked,
        }
    }

    /// Add a relay to one of your lists, or take it out. `list`: outbox,
    /// inbox, dm, search, broadcast, indexer or blocked.
    pub async fn edit_relay_list(&self, list: String, url: String, add: bool) -> Result<(), MobileError> {
        let list = nm_core::RelayList::parse(&list).ok_or_else(|| MobileError::Failed("No such list".into()))?;
        self.core.edit_relay_list(list, &url, add).await.map(|_| ()).map_err(failed)
    }

    /// Everything you've muted.
    pub async fn muted(&self) -> Muted {
        let m = self.core.mutes().await;
        let pks: Vec<PublicKey> = m.people.iter().copied().collect();
        let who = nm_view::widgets::people(&self.core, &pks).await;
        let trusted = self.core.media_trusted().await;
        let mut people: Vec<Who> = pks
            .iter()
            .map(|pk| {
                let (name, picture, _) = who.get(pk).cloned().unwrap_or_default();
                Who {
                    pubkey: pk.to_hex(),
                    name: if name.is_empty() { nm_view::rows::short_npub(pk) } else { name },
                    picture,
                    media: trusted.contains(pk),
                }
            })
            .collect();
        people.sort_by_key(|p| p.name.to_lowercase());
        let mut hashtags: Vec<String> = m.hashtags.into_iter().collect();
        hashtags.sort();
        Muted { people, words: m.words, hashtags, threads: m.threads.iter().map(|id| id.to_hex()).collect() }
    }

    /// Where your photos and videos are uploaded.
    pub async fn media_servers(&self) -> MediaServers {
        let (servers, yours) = self.core.blossom_servers().await;
        MediaServers { servers, yours }
    }

    pub async fn edit_media_server(&self, server: String, add: bool) -> Result<(), MobileError> {
        self.core.edit_blossom_servers(&server, add).await.map(|_| ()).map_err(failed)
    }
}
