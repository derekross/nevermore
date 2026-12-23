//! Reading long-form articles, and working out what a `nostr:` link opens.

use nm_core::articles::ArticleRef;
use nm_core::nostr_sdk::prelude::*;
use nm_view::markdown;

use crate::{Mobile, MobileError};

/// A piece of an article, in reading order.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum ArticleBlock {
    /// Rich text as simple HTML: headings, paragraphs, lists, quotes, code.
    /// Links are coloured `#010203` and the hosts after them `#888888`, for
    /// the screen to swap for its skin's colours.
    Html {
        html: String,
    },
    Image {
        url: String,
        alt: String,
    },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Article {
    /// The event id (hex): what bookmarks, replies and zaps go to.
    pub id: String,
    pub title: String,
    pub summary: String,
    /// The picture at its head ("" if none).
    pub image: String,
    pub pubkey: String,
    pub author: String,
    pub picture: String,
    /// You wrote it: you can edit it.
    pub mine: bool,
    /// What `article_to_edit` takes: its address.
    pub address: String,
    /// You or someone you follow wrote it: its pictures load by themselves.
    pub trusted: bool,
    pub published: u64,
    pub minutes: u32,
    pub blocks: Vec<ArticleBlock>,
    pub hashtags: Vec<String>,
    /// `nostr:naddr1…`, for other Nostr apps.
    pub link: String,
    /// A web page showing it, for everyone else.
    pub web: String,
}

/// What a `nostr:` link, a stream's page (or a bare npub, note, nevent, naddr…) opens.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum Target {
    Profile {
        pubkey: String,
    },
    Note {
        id: String,
    },
    /// What `Mobile.article` takes.
    Article {
        at: String,
    },
    /// A live stream or audio room: what `Mobile.stream` takes.
    Stream {
        address: String,
    },
    /// Something this app has no screen for.
    Other,
}

fn web(url: Option<String>) -> String {
    url.filter(|u| u.starts_with("https://")).unwrap_or_default()
}

fn tag(e: &Event, name: &str) -> Option<String> {
    e.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content()).map(str::to_string)
}

/// A hex id, `30023:<pubkey>:<d>`, or an naddr/nevent/note link.
fn article_ref(at: &str) -> Option<ArticleRef> {
    let at = at.trim().trim_start_matches("nostr:");
    if let Some(found) = ArticleRef::parse(at) {
        return Some(found);
    }
    match Nip19::from_bech32(at).ok()? {
        Nip19::Coordinate(c) => Some(ArticleRef::Address(c.coordinate)),
        Nip19::Event(e) => Some(ArticleRef::Id(e.event_id)),
        Nip19::EventId(id) => Some(ArticleRef::Id(id)),
        _ => None,
    }
}

pub(crate) fn blocks(md: &str, name: impl Fn(&PublicKey) -> Option<String>) -> Vec<ArticleBlock> {
    markdown::render(md, name)
        .into_iter()
        .map(|b| match b {
            markdown::Block::Html { html } => ArticleBlock::Html { html },
            markdown::Block::Image { url, alt } => ArticleBlock::Image { url, alt },
        })
        .collect()
}

#[uniffi::export]
pub fn link_target(link: String) -> Target {
    let link = nm_core::nostr_code(&link).or_else(|| nm_core::stream_code(&link)).unwrap_or(link.trim());
    match Nip19::from_bech32(link) {
        Ok(Nip19::Pubkey(pk)) => Target::Profile { pubkey: pk.to_hex() },
        Ok(Nip19::Profile(p)) => Target::Profile { pubkey: p.public_key.to_hex() },
        Ok(Nip19::EventId(id)) => Target::Note { id: id.to_hex() },
        Ok(Nip19::Event(e)) if e.kind == Some(Kind::LongFormTextNote) => Target::Article { at: e.event_id.to_hex() },
        Ok(Nip19::Event(e)) => Target::Note { id: e.event_id.to_hex() },
        Ok(Nip19::Coordinate(c)) if c.coordinate.kind == Kind::LongFormTextNote => {
            Target::Article { at: ArticleRef::Address(c.coordinate).spec() }
        }
        Ok(Nip19::Coordinate(c)) if matches!(c.coordinate.kind.as_u16(), 30311 | 30312) => {
            let c = c.coordinate;
            Target::Stream { address: format!("{}:{}:{}", c.kind.as_u16(), c.public_key.to_hex(), c.identifier) }
        }
        _ => Target::Other,
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// A link was opened: also look for its note on the relays it names.
    pub async fn fetch_link(&self, link: String) {
        self.core.fetch_link(&link).await;
    }

    /// An article to read: `at` is its id, its address (`30023:<key>:<d>`)
    /// or a link to it.
    pub async fn article(&self, at: String) -> Result<Article, MobileError> {
        let no = |text: &str| MobileError::Failed(text.into());
        let at = article_ref(&at).ok_or_else(|| no("That isn't an article"))?;
        let e = self.core.article(&at).await.ok_or_else(|| no("Couldn't find that article on your relays"))?;
        if e.kind != Kind::LongFormTextNote {
            return Err(no("That isn't an article"));
        }
        // Names for the author and anyone the text mentions.
        let mut pks = vec![e.pubkey];
        pks.extend(e.tags.public_keys());
        let who = nm_view::widgets::people(&self.core, &pks).await;
        let name = |pk: &PublicKey| who.get(pk).map(|w| w.0.clone()).filter(|n| !n.is_empty());
        let blocks = blocks(&e.content, name);
        let naddr = Coordinate::new(e.kind, e.pubkey)
            .identifier(tag(&e, "d").unwrap_or_default())
            .to_bech32()
            .unwrap_or_default();
        Ok(Article {
            id: e.id.to_hex(),
            title: tag(&e, "title").filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "Untitled article".into()),
            summary: tag(&e, "summary").unwrap_or_default(),
            image: web(tag(&e, "image")),
            mine: Some(e.pubkey) == self.core.account().await,
            address: format!("30023:{}:{}", e.pubkey.to_hex(), tag(&e, "d").unwrap_or_default()),
            pubkey: e.pubkey.to_hex(),
            author: name(&e.pubkey).unwrap_or_else(|| nm_view::rows::short_npub(&e.pubkey)),
            picture: web(who.get(&e.pubkey).map(|w| w.1.clone())),
            trusted: nm_view::widgets::trusted_set(&self.core).await.contains(&e.pubkey),
            published: tag(&e, "published_at").and_then(|s| s.parse::<u64>().ok()).unwrap_or(e.created_at.as_secs()),
            minutes: markdown::reading_minutes(&e.content),
            blocks,
            hashtags: e.tags.hashtags().take(12).map(str::to_string).collect(),
            link: format!("nostr:{naddr}"),
            web: format!("https://njump.me/{naddr}"),
        })
    }
}

/// A passage someone highlighted in an article.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Passage {
    pub id: String,
    pub pubkey: String,
    pub name: String,
    pub text: String,
    pub comment: String,
    pub mine: bool,
    /// Found word for word in the text, where it's marked.
    pub inline: bool,
}

/// An article's text with its highlights marked.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Marked {
    /// As `Article.blocks`, with highlighted passages on a `#0b0c0d`
    /// background (for the screen to swap for its skin's colour).
    pub blocks: Vec<ArticleBlock>,
    pub passages: Vec<Passage>,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// What you and the people you trust highlighted in an article (asks relays).
    pub async fn article_highlights(&self, at: String) -> Result<Marked, MobileError> {
        let no = |text: &str| MobileError::Failed(text.into());
        let at = article_ref(&at).ok_or_else(|| no("That isn't an article"))?;
        let e = self.core.article(&at).await.ok_or_else(|| no("Couldn't find that article"))?;
        let found = self.core.highlights(&e).await;
        let mut pks = vec![e.pubkey];
        pks.extend(e.tags.public_keys());
        pks.extend(found.iter().filter_map(|h| PublicKey::from_hex(&h.pubkey).ok()));
        let who = nm_view::widgets::people(&self.core, &pks).await;
        let name = |pk: &PublicKey| who.get(pk).map(|w| w.0.clone()).filter(|n| !n.is_empty());
        let texts: Vec<String> = found.iter().map(|h| h.text.clone()).collect();
        let mut inline = vec![false; texts.len()];
        let blocks = markdown::render(&e.content, name)
            .into_iter()
            .map(|b| match b {
                markdown::Block::Html { mut html } => {
                    for i in nm_core::highlights::mark_passages(&mut html, &texts, "#0b0c0d") {
                        inline[i] = true;
                    }
                    ArticleBlock::Html { html }
                }
                markdown::Block::Image { url, alt } => ArticleBlock::Image { url, alt },
            })
            .collect();
        let passages = found
            .into_iter()
            .zip(inline)
            .map(|(h, inline)| Passage {
                name: PublicKey::from_hex(&h.pubkey)
                    .ok()
                    .map(|pk| name(&pk).unwrap_or_else(|| nm_view::rows::short_npub(&pk)))
                    .unwrap_or_default(),
                id: h.id,
                pubkey: h.pubkey,
                text: h.text,
                comment: h.comment,
                mine: h.mine,
                inline,
            })
            .collect();
        Ok(Marked { blocks, passages })
    }

    /// Highlight a passage of an article, with a comment if you like.
    pub async fn highlight(&self, at: String, text: String, comment: String) -> Result<crate::Sent, MobileError> {
        let no = |text: &str| MobileError::Failed(text.into());
        let at = article_ref(&at).ok_or_else(|| no("That isn't an article"))?;
        let e = self.core.article(&at).await.ok_or_else(|| no("Couldn't find that article"))?;
        self.core.highlight(&e, &text, &comment).await.map(crate::actions::sent).map_err(crate::failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_open_the_right_screen() {
        let keys = Keys::generate();
        let npub = keys.public_key().to_bech32().unwrap();
        assert!(
            matches!(link_target(format!("nostr:{npub}")), Target::Profile { pubkey } if pubkey == keys.public_key().to_hex())
        );
        let article = Coordinate::new(Kind::LongFormTextNote, keys.public_key()).identifier("post");
        let at = format!("30023:{}:post", keys.public_key().to_hex());
        assert!(matches!(link_target(article.to_bech32().unwrap()), Target::Article { at: a } if a == at));
        assert!(article_ref(&at).is_some());
        assert!(article_ref(&format!("nostr:{}", article.to_bech32().unwrap())).is_some());
        // Another kind of address has no screen here.
        let list = Coordinate::new(Kind::FollowSet, keys.public_key()).identifier("x");
        assert!(matches!(link_target(list.to_bech32().unwrap()), Target::Other));
        assert!(matches!(link_target("https://example.com".into()), Target::Other));
        assert!(matches!(link_target(format!("https://njump.to/{npub}")), Target::Profile { .. }));
        assert!(matches!(link_target(format!("https://example.com/{npub}")), Target::Other));
    }
}
