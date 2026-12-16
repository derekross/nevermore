//! Editing decks and columns from the phone. They're the account's: a
//! change here is saved and synced like one made on the desktop. Columns
//! are built by hand here (the desktop can also ask the assistant).

use nm_core::decks::{Column as SavedColumn, Deck as SavedDeck, Decks as SavedDecks};
use nm_core::nostr_sdk::prelude::*;

use crate::column::{Column, Deck, Decks};
use crate::{Mobile, MobileError, failed};

pub(crate) fn shown(saved: &SavedDecks) -> Decks {
    Decks {
        active: saved.active as u32,
        decks: saved
            .decks
            .iter()
            .map(|d| Deck {
                id: d.id.clone(),
                name: d.name.clone(),
                columns: d
                    .columns
                    .iter()
                    .map(|c| Column {
                        id: c.id.clone(),
                        title: c.title.clone(),
                        subtitle: c.subtitle.clone(),
                        feed: c.feed_key(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

impl Mobile {
    /// Your decks as they stand. An account that has never saved any gets
    /// the starting deck, and the core makes that anew (new ids) each time
    /// it's asked: kept here, so the deck the phone shows is the one an
    /// edit then finds.
    pub(crate) async fn current_decks(&self) -> SavedDecks {
        let me = self.core.account().await.map(|pk| pk.to_hex()).unwrap_or_default();
        let saved = matches!(self.core.store().get_value(&format!("account:{me}"), "decks").await, Ok(Some(_)));
        let mut starting = self.starting_decks.lock().await;
        if saved {
            *starting = None;
            return self.core.decks().await;
        }
        match &*starting {
            Some((whose, decks)) if *whose == me => decks.clone(),
            _ => {
                let decks = self.core.decks().await;
                *starting = Some((me, decks.clone()));
                decks
            }
        }
    }
}

/// A change to your decks.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum DeckEdit {
    AddDeck {
        name: String,
    },
    RenameDeck {
        deck: String,
        name: String,
    },
    DeleteDeck {
        deck: String,
    },
    /// `kind`: builtin (value: notes, conversations, notifications,
    /// articles, bookmarks), widget (value: people, live, stats, trending,
    /// readlater, searches), hashtag, search, or person (value: their key).
    AddColumn {
        deck: String,
        kind: String,
        value: String,
    },
    RemoveColumn {
        column: String,
    },
    /// Move a column left (negative) or right within its deck.
    MoveColumn {
        column: String,
        by: i32,
    },
    RenameColumn {
        column: String,
        title: String,
    },
}

const BUILTIN: &[(&str, &str, &str)] = &[
    ("notes", "Notes", "New posts from people you follow"),
    ("conversations", "Conversations", "Replies from people you follow"),
    ("notifications", "Notifications", "Replies, zaps and follows"),
    ("articles", "Articles", "Long-form from people you follow"),
    ("bookmarks", "Bookmarks", "Notes you saved"),
];

const WIDGETS: &[(&str, &str, &str)] = &[
    ("people", "People to follow", "Followed by people you follow"),
    ("live", "Live now", "Streams and rooms in your network"),
    ("stats", "Your week", "What your posts got this week"),
    ("trending", "Trending", "What your network is talking about"),
    ("readlater", "Read later", "Articles you bookmarked"),
    ("searches", "Saved searches", "Your search columns, counted"),
];

fn no(text: &str) -> MobileError {
    MobileError::Failed(text.into())
}

fn new_column(kind: &str, value: &str) -> Result<SavedColumn, MobileError> {
    let value = value.trim();
    let named = |list: &[(&str, &str, &str)], prefix: &str| {
        list.iter()
            .find(|(key, _, _)| *key == value)
            .map(|(key, title, subtitle)| SavedColumn::builtin(&format!("{prefix}{key}"), title, subtitle))
            .ok_or_else(|| no("No such column"))
    };
    match kind {
        "builtin" => named(BUILTIN, ""),
        "widget" => named(WIDGETS, "widget:"),
        "hashtag" => {
            let tag = value.trim_start_matches('#').to_lowercase();
            if tag.is_empty() || tag.contains(char::is_whitespace) {
                return Err(no("A hashtag is one word"));
            }
            Ok(SavedColumn::builtin(&format!("hashtag:{tag}"), &format!("#{tag}"), "Posts with this hashtag"))
        }
        "search" => {
            if value.is_empty() {
                return Err(no("Type what to search for"));
            }
            Ok(SavedColumn::builtin(&format!("search:{value}"), value, "Search"))
        }
        "person" => {
            let pk =
                PublicKey::parse(value.trim_start_matches("nostr:")).map_err(|_| no("That isn't a person's key"))?;
            Ok(SavedColumn::builtin(&format!("profile:{}", pk.to_hex()), "", "Their posts"))
        }
        _ => Err(no("No such column")),
    }
}

fn apply(decks: &mut SavedDecks, edit: DeckEdit) -> Result<(), MobileError> {
    // The deck holding a column, and where the column is in it.
    let place = |decks: &SavedDecks, column: &str| {
        decks
            .decks
            .iter()
            .enumerate()
            .find_map(|(d, deck)| Some((d, deck.columns.iter().position(|c| c.id == column)?)))
    };
    match edit {
        DeckEdit::AddDeck { name } => {
            let name = name.trim();
            if name.is_empty() {
                return Err(no("Give the deck a name"));
            }
            decks.decks.push(SavedDeck { id: nm_core::decks::new_id(), name: name.into(), columns: Vec::new() });
        }
        DeckEdit::RenameDeck { deck, name } => {
            let name = name.trim();
            if name.is_empty() {
                return Err(no("Give the deck a name"));
            }
            decks.decks.iter_mut().find(|d| d.id == deck).ok_or_else(|| no("That deck is gone"))?.name = name.into();
        }
        DeckEdit::DeleteDeck { deck } => {
            if decks.decks.len() <= 1 {
                return Err(no("Your last deck stays"));
            }
            decks.decks.retain(|d| d.id != deck);
            decks.active = decks.active.min(decks.decks.len() - 1);
        }
        DeckEdit::AddColumn { deck, kind, value } => {
            let column = new_column(&kind, &value)?;
            let deck = decks.decks.iter_mut().find(|d| d.id == deck).ok_or_else(|| no("That deck is gone"))?;
            if deck.columns.iter().any(|c| c.spec.is_none() && c.feed == column.feed) {
                return Err(no("That column is already in this deck"));
            }
            deck.columns.push(column);
        }
        DeckEdit::RemoveColumn { column } => {
            let (d, i) = place(decks, &column).ok_or_else(|| no("That column is gone"))?;
            decks.decks[d].columns.remove(i);
        }
        DeckEdit::MoveColumn { column, by } => {
            let (d, i) = place(decks, &column).ok_or_else(|| no("That column is gone"))?;
            let columns = &mut decks.decks[d].columns;
            let to = (i as i64 + by as i64).clamp(0, columns.len() as i64 - 1) as usize;
            let moved = columns.remove(i);
            columns.insert(to, moved);
        }
        DeckEdit::RenameColumn { column, title } => {
            let title = title.trim();
            if title.is_empty() {
                return Err(no("Give the column a name"));
            }
            decks.column_mut(&column).ok_or_else(|| no("That column is gone"))?.title = title.into();
        }
    }
    Ok(())
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Change your decks, save them, and sync them to your other devices.
    pub async fn edit_decks(&self, edit: DeckEdit) -> Result<Decks, MobileError> {
        let mut decks = self.current_decks().await;
        // A person's column is named for them.
        let person = match &edit {
            DeckEdit::AddColumn { kind, value, .. } if kind == "person" => {
                PublicKey::parse(value.trim().trim_start_matches("nostr:")).ok()
            }
            _ => None,
        };
        let before = decks.decks.iter().map(|d| d.columns.len()).sum::<usize>();
        apply(&mut decks, edit)?;
        if let Some(pk) = person
            && decks.decks.iter().map(|d| d.columns.len()).sum::<usize>() > before
        {
            let who = nm_view::widgets::people(&self.core, &[pk]).await;
            let name = who.get(&pk).map(|w| w.0.clone()).filter(|n| !n.is_empty());
            let feed = format!("profile:{}", pk.to_hex());
            if let Some(c) = decks.decks.iter_mut().flat_map(|d| d.columns.iter_mut()).find(|c| c.feed == feed) {
                c.title = name.unwrap_or_else(|| nm_view::rows::short_npub(&pk));
            }
        }
        let saved = self.core.save_decks(decks).await.map_err(failed)?;
        Ok(shown(&saved))
    }

    /// Add a column someone shared, from its link (naddr or nevent).
    pub async fn import_column(&self, deck: String, link: String) -> Result<Decks, MobileError> {
        let imported = self.core.import_column(&link).await.map_err(failed)?;
        let mut decks = self.current_decks().await;
        let mut column = SavedColumn::custom(imported.spec);
        column.origin = Some(imported.origin);
        decks.decks.iter_mut().find(|d| d.id == deck).ok_or_else(|| no("That deck is gone"))?.columns.push(column);
        let saved = self.core.save_decks(decks).await.map_err(failed)?;
        Ok(shown(&saved))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_decks() -> SavedDecks {
        let mut decks = SavedDecks::default();
        decks.decks.push(SavedDeck { id: "second".into(), name: "Second".into(), columns: Vec::new() });
        decks
    }

    #[test]
    fn adds_removes_and_moves_columns() {
        let mut decks = two_decks();
        let home = decks.decks[0].id.clone();
        apply(&mut decks, DeckEdit::AddColumn { deck: home.clone(), kind: "hashtag".into(), value: "#Ravens".into() })
            .unwrap();
        let added = decks.decks[0].columns.last().unwrap().clone();
        assert_eq!((added.feed.as_str(), added.title.as_str()), ("hashtag:ravens", "#ravens"));
        // The same column twice in a deck is refused.
        let again = DeckEdit::AddColumn { deck: home.clone(), kind: "hashtag".into(), value: "ravens".into() };
        assert!(apply(&mut decks, again).is_err());
        // To the front, and no further than that.
        apply(&mut decks, DeckEdit::MoveColumn { column: added.id.clone(), by: -99 }).unwrap();
        assert_eq!(decks.decks[0].columns[0].id, added.id);
        apply(&mut decks, DeckEdit::RemoveColumn { column: added.id }).unwrap();
        assert_eq!(decks.decks[0].columns.len(), 4);
        let widget = DeckEdit::AddColumn { deck: home, kind: "widget".into(), value: "trending".into() };
        apply(&mut decks, widget).unwrap();
        assert_eq!(decks.decks[0].columns.last().unwrap().feed, "widget:trending");
    }

    #[test]
    fn the_last_deck_cannot_be_deleted() {
        let mut decks = two_decks();
        let home = decks.decks[0].id.clone();
        apply(&mut decks, DeckEdit::DeleteDeck { deck: "second".into() }).unwrap();
        assert!(apply(&mut decks, DeckEdit::DeleteDeck { deck: home }).is_err());
        assert_eq!(decks.decks.len(), 1);
    }

    #[test]
    fn refuses_nonsense() {
        let mut decks = two_decks();
        let home = decks.decks[0].id.clone();
        for (kind, value) in [("hashtag", "two words"), ("search", " "), ("person", "nobody"), ("builtin", "nope")] {
            let edit = DeckEdit::AddColumn { deck: home.clone(), kind: kind.into(), value: value.into() };
            assert!(apply(&mut decks, edit).is_err(), "{kind} {value}");
        }
        assert!(apply(&mut decks, DeckEdit::AddDeck { name: "  ".into() }).is_err());
    }
}
