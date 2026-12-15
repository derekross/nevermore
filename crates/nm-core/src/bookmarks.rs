//! Bookmarks (NIP-51 kind 10003): notes (`e`) and articles (`a`). New
//! bookmarks are private (encrypted to yourself) unless you choose public.
//! Edits change one entry and keep everything else, public and private.

use std::collections::HashSet;
use std::sync::Arc;

use nostr_sdk::prelude::*;

use crate::{Core, CoreError, Published};

fn bookmarked_ids(tags: &[Tag]) -> impl Iterator<Item = EventId> + '_ {
    tags.iter().filter(|t| t.kind() == "e").filter_map(|t| t.content().and_then(|c| EventId::from_hex(c).ok()))
}

fn is_entry(t: &Tag, id: &EventId) -> bool {
    t.kind() == "e" && t.content() == Some(id.to_hex().as_str())
}

/// Add or remove one bookmark in public and private tag lists.
pub(crate) fn edit_bookmarks(
    public: &[Tag],
    private: &[Tag],
    id: &EventId,
    add: bool,
    want_private: bool,
) -> (Vec<Tag>, Vec<Tag>) {
    let mut p: Vec<Tag> = public.iter().filter(|t| !is_entry(t, id)).cloned().collect();
    let mut s: Vec<Tag> = private.iter().filter(|t| !is_entry(t, id)).cloned().collect();
    if add {
        let tag = Tag::event(*id);
        if want_private { s.push(tag) } else { p.push(tag) }
    }
    (p, s)
}

/// The bookmark list as last read: (that version's event id, the ids in it).
static READ: std::sync::Mutex<Option<(EventId, HashSet<EventId>)>> = std::sync::Mutex::new(None);

impl Core {
    /// Ids of everything you bookmarked, public and private.
    pub async fn bookmarks(&self) -> Result<HashSet<EventId>, CoreError> {
        // The same version of the list as last time: no need to have the
        // signer decrypt it again (menus ask each time one opens).
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let newest = self
            .store
            .query(Filter::new().author(me).kind(Kind::Bookmarks).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next())
            .map(|e| e.id);
        if let Some(newest) = newest
            && let Some((version, ids)) = READ.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
            && *version == newest
        {
            return Ok(ids.clone());
        }
        let (list, private) = self.read_private_list(Kind::Bookmarks, "bookmark list").await?;
        let version = list.as_ref().map(|l| l.id);
        let public: Vec<Tag> = list.map(|l| l.tags.iter().cloned().collect()).unwrap_or_default();
        let private = private.unwrap_or_default();
        let ids: HashSet<EventId> = bookmarked_ids(&public).chain(bookmarked_ids(&private)).collect();
        if let Some(version) = version {
            *READ.lock().unwrap_or_else(|e| e.into_inner()) = Some((version, ids.clone()));
        }
        Ok(ids)
    }

    /// Bookmark or un-bookmark a note.
    pub async fn set_bookmarked(
        self: &Arc<Self>,
        id: EventId,
        add: bool,
        private: bool,
    ) -> Result<Published, CoreError> {
        if !self.lists_ready().await {
            return Err(CoreError::Publish(
                "your lists haven't loaded from your relays yet, so changing bookmarks now could erase them. Try again in a moment."
                    .into(),
            ));
        }
        let (list, private_tags) = self.read_private_list(Kind::Bookmarks, "bookmark list").await?;
        let public: Vec<Tag> = list.as_ref().map(|l| l.tags.iter().cloned().collect()).unwrap_or_default();
        let private_tags = private_tags.unwrap_or_default();
        let (new_public, new_private) = edit_bookmarks(&public, &private_tags, &id, add, private);
        let keep = (new_private == private_tags).then(|| list.as_ref().map(|l| l.content.clone()).unwrap_or_default());
        self.publish_private_list(Kind::Bookmarks, new_public, &new_private, keep).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_keep_other_bookmarks() {
        let a = EventId::from_hex(&"0".repeat(64)).unwrap();
        let b = EventId::from_hex(&"1".repeat(64)).unwrap();
        let c = EventId::from_hex(&"2".repeat(64)).unwrap();
        let article = Tag::parse(["a", "30023:abc:post"]).unwrap();
        let public = vec![Tag::event(a), article.clone()];
        let private = vec![Tag::event(b)];
        let (p, s) = edit_bookmarks(&public, &private, &c, true, true);
        assert_eq!(p, public, "public untouched");
        assert_eq!(s.len(), 2);
        let (p, s) = edit_bookmarks(&public, &private, &a, false, true);
        assert_eq!(p, vec![article], "only the removed note goes");
        assert_eq!(s, private);
        let (_, s) = edit_bookmarks(&public, &private, &b, false, true);
        assert!(s.is_empty());
    }
}
