//! Taking part: voting in polls, answering events, editing your profile,
//! who follows whom, publishing an article, and your other accounts.

use nm_core::nostr_sdk::prelude::*;
use nm_core::writing::ArticleDraft;

use crate::actions::{Sent, event_id, sent};
use crate::{Mobile, MobileError, failed};

fn no(text: &str) -> MobileError {
    MobileError::Failed(text.into())
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PollCount {
    /// The option's id.
    pub option: String,
    pub votes: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PollState {
    pub counts: Vec<PollCount>,
    pub voters: u32,
    /// The options you picked (ids).
    pub mine: Vec<String>,
    pub ended: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Answers {
    pub going: u32,
    pub maybe: u32,
    pub declined: u32,
    /// Yours: accepted, tentative, declined, or "".
    pub mine: String,
}

/// The parts of your profile you can edit here.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct ProfileFields {
    pub name: String,
    pub about: String,
    pub picture: String,
    pub banner: String,
    pub website: String,
    /// Your verified name (NIP-05), like you@example.com.
    pub nip05: String,
    /// Your lightning address, where zaps to you go.
    pub lud16: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Follower {
    pub pubkey: String,
    pub name: String,
    pub picture: String,
    pub you_follow: bool,
    pub follows_you: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Account {
    pub pubkey: String,
    pub npub: String,
    pub name: String,
    pub active: bool,
}

impl Mobile {
    async fn known(&self, id: &str) -> Result<Event, MobileError> {
        self.core.event(&event_id(id)?).await.ok_or_else(|| no("That isn't loaded any more"))
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// A poll's votes so far (asks the poll's relays).
    pub async fn poll(&self, id: String) -> Result<PollState, MobileError> {
        let poll = self.known(&id).await?;
        let t = self.core.poll_tally(&poll).await;
        Ok(PollState {
            counts: t.counts.into_iter().map(|(option, votes)| PollCount { option, votes }).collect(),
            voters: t.voters,
            mine: t.mine,
            ended: t.ended,
        })
    }

    /// Vote (again to change your vote): `picked` holds option ids.
    pub async fn vote(&self, id: String, picked: Vec<String>) -> Result<Sent, MobileError> {
        let poll = self.known(&id).await?;
        self.core.vote(&poll, &picked).await.map(sent).map_err(failed)
    }

    /// Who's coming to a calendar event.
    pub async fn answers(&self, id: String) -> Result<Answers, MobileError> {
        let event = self.known(&id).await?;
        let r = self.core.rsvps(&event).await;
        Ok(Answers { going: r.accepted, maybe: r.tentative, declined: r.declined, mine: r.mine.unwrap_or_default() })
    }

    /// Answer a calendar event: accepted, tentative or declined.
    pub async fn answer(&self, id: String, status: String) -> Result<Sent, MobileError> {
        let event = self.known(&id).await?;
        self.core.rsvp(&event, &status).await.map(sent).map_err(failed)
    }

    /// Your profile as it stands.
    pub async fn my_profile(&self) -> Result<ProfileFields, MobileError> {
        let me = self.core.account().await.ok_or_else(|| no("You're signed out"))?;
        let Some(e) = self.core.profiles(&[me]).await.into_iter().next() else {
            return Ok(ProfileFields::default());
        };
        let v: serde_json::Value = serde_json::from_str(&e.content).unwrap_or_default();
        let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        Ok(ProfileFields {
            name: Some(get("display_name")).filter(|n| !n.is_empty()).unwrap_or_else(|| get("name")),
            about: get("about"),
            picture: get("picture"),
            banner: get("banner"),
            website: get("website"),
            nip05: get("nip05"),
            lud16: get("lud16"),
        })
    }

    /// Save your profile. What other apps keep in it that isn't shown here
    /// stays as it was.
    pub async fn save_profile(&self, fields: ProfileFields) -> Result<Sent, MobileError> {
        let mut edits = serde_json::Map::new();
        // Both names: apps differ on which they show.
        for (key, value) in [
            ("name", &fields.name),
            ("display_name", &fields.name),
            ("about", &fields.about),
            ("picture", &fields.picture),
            ("banner", &fields.banner),
            ("website", &fields.website),
            ("nip05", &fields.nip05),
            ("lud16", &fields.lud16),
        ] {
            let value = value.trim();
            if matches!(key, "picture" | "banner") && !value.is_empty() && !value.starts_with("https://") {
                return Err(no("Pictures need an https:// address"));
            }
            edits.insert(key.into(), serde_json::Value::String(value.into()));
        }
        self.core.update_profile(edits).await.map(sent).map_err(failed)
    }

    /// Who someone follows (`followers` false) or who follows them.
    pub async fn follow_list(&self, pubkey: String, followers: bool) -> Result<Vec<Follower>, MobileError> {
        let pk = PublicKey::parse(&pubkey).map_err(|_| no("That isn't a person"))?;
        let rows =
            if followers { self.core.profile_followers(&pk).await.0 } else { self.core.profile_following(&pk).await };
        Ok(rows
            .into_iter()
            .map(|r| Follower {
                pubkey: r.pubkey,
                name: r.name,
                picture: if r.picture.starts_with("https://") { r.picture } else { String::new() },
                you_follow: r.you_follow,
                follows_you: r.follows_you,
            })
            .collect())
    }

    /// Publish an article (markdown). Returns its address for `article`.
    pub async fn publish_article(
        &self,
        title: String,
        summary: String,
        image: String,
        hashtags: Vec<String>,
        body: String,
    ) -> Result<String, MobileError> {
        let title = title.trim();
        if title.is_empty() || body.trim().is_empty() {
            return Err(no("An article needs a title and some text"));
        }
        let image = image.trim();
        if !image.is_empty() && !image.starts_with("https://") {
            return Err(no("The picture needs an https:// address"));
        }
        let me = self.core.account().await.ok_or_else(|| no("You're signed out"))?;
        let draft = ArticleDraft {
            d: nm_core::writing::slug(title),
            title: title.into(),
            summary: summary.trim().into(),
            image: image.into(),
            hashtags: hashtags
                .iter()
                .map(|t| t.trim().trim_start_matches('#').to_lowercase())
                .filter(|t| !t.is_empty())
                .collect(),
            body,
            published_at: None,
            saved_at: Timestamp::now().as_secs(),
        };
        self.core.publish_article(&draft).await.map_err(failed)?;
        Ok(format!("30023:{}:{}", me.to_hex(), draft.d))
    }

    /// The accounts signed in on this phone.
    pub async fn accounts(&self) -> Vec<Account> {
        self.core
            .account_list()
            .await
            .into_iter()
            .map(|a| Account { name: a.name.unwrap_or_default(), pubkey: a.pubkey, npub: a.npub, active: a.active })
            .collect()
    }

    /// Switch to another account signed in on this phone.
    pub async fn switch_account(&self, pubkey: String) -> Result<String, MobileError> {
        let pk = PublicKey::parse(&pubkey).map_err(|_| no("That isn't an account"))?;
        *self.starting_decks.lock().await = None;
        self.core.switch_account(&pk).await.map_err(failed)?;
        Ok(pk.to_hex())
    }
}
