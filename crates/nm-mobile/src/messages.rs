//! Private messages (NIP-17) on the phone: the conversations the desktop
//! shows, from the same encrypted store. Opening messages asks your signer
//! to decrypt each new one.

use nm_core::nostr_sdk::prelude::*;

use crate::{Mobile, MobileError, away, failed};

/// Someone in a conversation.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Who {
    pub pubkey: String,
    pub name: String,
    pub picture: String,
    /// Their picture loads by itself: you, someone you follow, or your
    /// network if you chose that. A stranger's picture is fetched from a
    /// server of their choosing, which tells them where you are and when
    /// you looked.
    pub media: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Chat {
    /// The conversation's key: everyone in it but you.
    pub id: String,
    pub people: Vec<Who>,
    pub last_text: String,
    pub last_at: u64,
    pub last_mine: bool,
    /// From someone outside your network whom you haven't answered.
    pub request: bool,
    pub unread: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ChatMessage {
    pub id: String,
    pub sender: String,
    pub mine: bool,
    pub text: String,
    pub at: u64,
    /// A file message: its type ("image/jpeg", "audio/mp4"…), else "".
    pub file_type: String,
}

fn people_of(conversation: &str) -> Result<Vec<PublicKey>, MobileError> {
    // A conversation key, or one person's key (hex or npub) to start one.
    let people = match PublicKey::parse(conversation.trim().trim_start_matches("nostr:")) {
        Ok(pk) => vec![pk],
        Err(_) => nm_core::dms::conversation_people(conversation),
    };
    if people.is_empty() { Err(MobileError::Failed("Nobody to write to".into())) } else { Ok(people) }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Fetch your messages and open the new ones (your signer decrypts
    /// each). Returns how many were new.
    pub async fn sync_messages(&self) -> u32 {
        self.core.sync_messages().await as u32
    }

    /// Your conversations, most recent first. Reads the phone's store only.
    pub async fn conversations(&self) -> Vec<Chat> {
        let list = self.core.conversations().await;
        let pks: Vec<PublicKey> =
            list.iter().flat_map(|c| c.people.iter()).filter_map(|h| PublicKey::from_hex(h).ok()).collect();
        let who = nm_view::widgets::people(&self.core, &pks).await;
        let trusted = self.core.media_trusted().await;
        let person = |hex: &String| {
            let found = PublicKey::from_hex(hex).ok().and_then(|pk| who.get(&pk).cloned().map(|w| (pk, w)));
            match found {
                Some((pk, (name, picture, _))) => Who {
                    pubkey: hex.clone(),
                    name: if name.is_empty() { nm_view::rows::short_npub(&pk) } else { name },
                    picture,
                    media: trusted.contains(&pk),
                },
                None => Who {
                    pubkey: hex.clone(),
                    name: hex.chars().take(8).collect(),
                    picture: String::new(),
                    media: false,
                },
            }
        };
        list.into_iter()
            .map(|c| Chat {
                people: c.people.iter().map(person).collect(),
                id: c.id,
                last_text: c.last_text,
                last_at: c.last_at,
                last_mine: c.last_mine,
                request: c.request,
                unread: c.unread,
            })
            .collect()
    }

    /// The last `limit` messages of a conversation, oldest first.
    pub async fn messages(&self, conversation: String, limit: u32) -> Vec<ChatMessage> {
        self.core
            .messages(&conversation, limit as usize)
            .await
            .into_iter()
            .map(|m| ChatMessage {
                id: m.id,
                sender: m.sender,
                mine: m.mine,
                text: m.text,
                at: m.at,
                file_type: if m.file_url.is_empty() { String::new() } else { m.file_type },
            })
            .collect()
    }

    /// You've read a conversation up to `at`.
    pub async fn mark_conversation_read(&self, conversation: String, at: u64) {
        self.core.mark_conversation_read(&conversation, at).await
    }

    /// Send a message to the people in a conversation.
    pub async fn send_message(&self, conversation: String, text: String) -> Result<(), MobileError> {
        let to = people_of(&conversation)?;
        self.core.send_message(&to, &text).await.map(|_| ()).map_err(failed)
    }

    /// Send a picture, a video or a voice message: encrypted on the phone,
    /// the key travels inside the private message.
    pub async fn send_message_file(
        &self,
        conversation: String,
        bytes: Vec<u8>,
        name: String,
    ) -> Result<(), MobileError> {
        let to = people_of(&conversation)?;
        let core = self.core.clone();
        away(async move { core.send_file(&to, bytes, &name).await.map(|_| ()).map_err(failed) }).await
    }

    /// Fetch and decrypt a file message. Returns where the file now is on
    /// the phone (the app's private folder).
    pub async fn open_message_file(&self, conversation: String, id: String) -> Result<String, MobileError> {
        let core = self.core.clone();
        away(async move {
            core.open_dm_file(&conversation, &id).await.map(|p| p.to_string_lossy().to_string()).map_err(failed)
        })
        .await
    }

    /// The conversation key for writing to one person (their key, hex or npub).
    pub fn conversation_with(&self, pubkey: String) -> Result<String, MobileError> {
        Ok(people_of(&pubkey)?[0].to_hex())
    }
}
