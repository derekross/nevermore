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

/// An article being written: a draft, or a published one being edited.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct ArticleText {
    /// Its address; "" until first saved.
    pub d: String,
    pub title: String,
    pub summary: String,
    pub image: String,
    pub hashtags: Vec<String>,
    pub body: String,
    /// When it was first published (0: never).
    pub published_at: u64,
    pub saved_at: u64,
}

impl From<ArticleDraft> for ArticleText {
    fn from(d: ArticleDraft) -> Self {
        Self {
            d: d.d,
            title: d.title,
            summary: d.summary,
            image: d.image,
            hashtags: d.hashtags,
            body: d.body,
            published_at: d.published_at.unwrap_or(0),
            saved_at: d.saved_at,
        }
    }
}

/// `finished`: about to be published, so it needs a title and text.
fn checked(a: ArticleText, finished: bool) -> Result<ArticleDraft, MobileError> {
    if finished && (a.title.trim().is_empty() || a.body.trim().is_empty()) {
        return Err(no("An article needs a title and some text"));
    }
    let image = a.image.trim();
    if !image.is_empty() && !image.starts_with("https://") {
        return Err(no("The picture needs an https:// address"));
    }
    Ok(ArticleDraft {
        d: a.d.trim().into(),
        title: a.title.trim().into(),
        summary: a.summary.trim().into(),
        image: image.into(),
        hashtags: a
            .hashtags
            .iter()
            .map(|t| t.trim().trim_start_matches('#').to_lowercase())
            .filter(|t| !t.is_empty())
            .collect(),
        body: a.body,
        published_at: (a.published_at > 0).then_some(a.published_at),
        saved_at: a.saved_at,
    })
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

    /// Your article drafts on this phone, most recently saved first.
    pub async fn article_drafts(&self) -> Vec<ArticleText> {
        self.core.drafts().await.into_iter().map(ArticleText::from).collect()
    }

    /// Keep a draft on this phone; with `relays`, also an encrypted copy on
    /// your relays, to pick up on another device. Returns it with its address.
    pub async fn save_article_draft(&self, draft: ArticleText, relays: bool) -> Result<ArticleText, MobileError> {
        let saved = self.core.save_draft(checked(draft, false)?).await.map_err(failed)?;
        if relays {
            self.core.sync_draft(&saved).await.map_err(failed)?;
        }
        Ok(saved.into())
    }

    /// Drafts saved on your relays from other devices; how many were new.
    pub async fn fetch_article_drafts(&self) -> u32 {
        self.core.fetch_relay_drafts().await as u32
    }

    pub async fn delete_article_draft(&self, d: String) -> Result<(), MobileError> {
        self.core.delete_draft(&d).await.map_err(failed)
    }

    /// A published article of yours, to edit: publishing it again replaces it.
    pub async fn article_to_edit(&self, at: String) -> Result<ArticleText, MobileError> {
        let at = nm_core::articles::ArticleRef::parse(&at).ok_or_else(|| no("That isn't an article"))?;
        let e = self.core.article(&at).await.ok_or_else(|| no("Couldn't find that article"))?;
        if Some(e.pubkey) != self.core.account().await {
            return Err(no("You can only edit your own articles"));
        }
        Ok(ArticleDraft::from_event(&e).into())
    }

    /// Publish an article (markdown), or publish an edited one again.
    /// Returns its address for `article`.
    pub async fn publish_article(&self, draft: ArticleText) -> Result<String, MobileError> {
        let me = self.core.account().await.ok_or_else(|| no("You're signed out"))?;
        let mut draft = checked(draft, true)?;
        if draft.d.trim().is_empty() {
            draft.d = nm_core::writing::slug(&draft.title);
        }
        self.core.publish_article(&draft).await.map_err(failed)?;
        Ok(format!("30023:{}:{}", me.to_hex(), draft.d))
    }

    /// How an article's markdown will look.
    pub fn preview_article(&self, markdown: String) -> Vec<crate::ArticleBlock> {
        crate::article::blocks(&markdown, |_| None)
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

/// A tab on someone's profile.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ProfileTab {
    pub key: String,
    pub label: String,
    /// What `open_column` takes; "" for following, followers and about,
    /// which have their own screens.
    pub feed: String,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// The tabs every profile has, at once (before `profile_tabs` answers).
    pub fn usual_profile_tabs(&self, pubkey: String) -> Vec<ProfileTab> {
        let Ok(pk) = PublicKey::parse(&pubkey) else { return Vec::new() };
        let keys =
            nm_core::profile_tabs::TABS.iter().filter(|(_, _, optional)| !optional).map(|(k, _, _)| k.to_string());
        tabs(&pk, keys)
    }

    /// The tabs this person has content for, in your order (asks their relays).
    pub async fn profile_tabs(&self, pubkey: String) -> Result<Vec<ProfileTab>, MobileError> {
        let pk = PublicKey::parse(&pubkey).map_err(|_| no("That isn't a person"))?;
        Ok(tabs(&pk, self.core.profile_tabs(&pk).await.into_iter()))
    }

    /// The About tab, as JSON: rank, relation, followed_by, flagged_by,
    /// follows_you, following_count, write_relays, read_relays,
    /// zaps_received, sats_received, vouches_received, vouches_given,
    /// first_seen, verifies, verifies_note.
    pub async fn profile_about(&self, pubkey: String) -> Result<String, MobileError> {
        let pk = PublicKey::parse(&pubkey).map_err(|_| no("That isn't a person"))?;
        let about = self.core.profile_about(&pk, true).await;
        serde_json::to_string(&about).map_err(|e| no(&e.to_string()))
    }
}

fn tabs(pk: &PublicKey, keys: impl Iterator<Item = String>) -> Vec<ProfileTab> {
    keys.map(|key| ProfileTab {
        label: nm_core::profile_tabs::label(&key).into(),
        feed: nm_core::profile_tabs::tab_spec(pk, &key).map(|s| format!("spec:{}", s.to_json())).unwrap_or_default(),
        key,
    })
    .collect()
}
