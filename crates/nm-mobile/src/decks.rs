//! Editing decks and columns from the phone. They're the account's: a
//! change here is saved and synced like one made on the desktop. Columns
//! are built by hand here (the desktop can also ask the assistant).

use nm_core::deck_icons;
use nm_core::decks::{Column as SavedColumn, Deck as SavedDeck, Decks as SavedDecks};
use nm_core::feedspec::{FeedSpec, Query, Replies, Sort};
use nm_core::nostr_sdk::prelude::*;

use crate::column::{Column, Deck, Decks};
use crate::{Mobile, MobileError, failed};

/// What to draw for a deck.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum DeckFace {
    /// A line icon: stroke paths on a 24×24 grid.
    Line {
        path: String,
    },
    Emoji {
        emoji: String,
    },
    Initials {
        letters: String,
    },
}

fn face(name: &str, icon: &str) -> DeckFace {
    match deck_icons::shown(name, icon) {
        deck_icons::Shown::Line(i) => DeckFace::Line { path: i.path.into() },
        deck_icons::Shown::Emoji(emoji) => DeckFace::Emoji { emoji },
        deck_icons::Shown::Initials(letters) => DeckFace::Initials { letters },
    }
}

/// A line icon a deck can have.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DeckIcon {
    /// What `DeckEdit::SetDeckIcon` takes.
    pub icon: String,
    pub label: String,
    pub path: String,
}

/// Line icons for decks matching `query` (all of them when it's empty).
#[uniffi::export]
pub fn deck_icons(query: String) -> Vec<DeckIcon> {
    deck_icons::search(&query)
        .into_iter()
        .map(|i| DeckIcon { icon: format!("icon:{}", i.name), label: i.label.into(), path: i.path.into() })
        .collect()
}

/// A standard emoji and its name.
#[derive(Debug, Clone, uniffi::Record)]
pub struct StandardEmoji {
    pub emoji: String,
    pub name: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EmojiGroup {
    pub title: String,
    pub emoji: Vec<StandardEmoji>,
}

/// Standard emoji matching `query`, by group (all of them when it's empty).
#[uniffi::export]
pub fn emoji_groups(query: String) -> Vec<EmojiGroup> {
    nm_view::emoji::find(&query)
        .into_iter()
        .map(|(title, found)| EmojiGroup {
            title: title.into(),
            emoji: found.into_iter().map(|(e, n)| StandardEmoji { emoji: e.into(), name: n.into() }).collect(),
        })
        .collect()
}

pub(crate) fn shown(saved: &SavedDecks) -> Decks {
    Decks {
        active: saved.active as u32,
        decks: saved
            .decks
            .iter()
            .map(|d| Deck {
                id: d.id.clone(),
                name: d.name.clone(),
                icon: d.icon.clone(),
                face: face(&d.name, &d.icon),
                columns: d
                    .columns
                    .iter()
                    .map(|c| Column {
                        id: c.id.clone(),
                        title: c.title.clone(),
                        subtitle: c.subtitle.clone(),
                        feed: c.feed_key(),
                        editable: !c.feed.starts_with("widget:") && c.as_spec().is_some(),
                        shared: c.shared.is_some(),
                        imported: c.origin.is_some(),
                        waiting: c.origin.as_ref().map(|o| o.held.clone()).unwrap_or_default(),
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
    /// `icon`: one of `deck_icons`, "emoji:<emoji>", "initials", or empty
    /// for automatic.
    SetDeckIcon {
        deck: String,
        icon: String,
    },
    DeleteDeck {
        deck: String,
    },
    /// `kind`: builtin (value: notes, conversations, notifications,
    /// articles, bookmarks), widget (value: people, live, stats, trending,
    /// readlater, searches), beyond (people TrustR trusts), hashtag, search, or person (value: their key).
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
    /// A column built by hand.
    AddCustom {
        deck: String,
        form: ColumnForm,
    },
    /// Change a column's filters (built-in ones become custom columns).
    EditCustom {
        column: String,
        form: ColumnForm,
    },
}

/// What a hand-built column shows. The desktop's builder can do more (several
/// sources, variables, a local model's rule): what this form doesn't show
/// is kept as it is when you edit.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct ColumnForm {
    pub title: String,
    /// follows, trustr, ranking, everyone or people.
    pub who: String,
    /// For `people`: npubs or hex keys.
    pub people: Vec<String>,
    /// For `ranking`: its request's id.
    pub ranking: String,
    pub kinds: Vec<u16>,
    pub hashtags: Vec<String>,
    pub search: String,
    /// all, hide or only.
    pub replies: String,
    pub media_only: bool,
    pub include_words: Vec<String>,
    pub exclude_words: Vec<String>,
    /// Least trust score (0–100) for people you don't follow.
    pub min_rank: u8,
    /// recent, top or trusted.
    pub sort: String,
    pub hide_warned: bool,
    /// More than this form shows (several sources, a rule…): editing keeps
    /// those parts and changes only the first source.
    pub more: bool,
}

fn words(list: &[String]) -> Vec<String> {
    list.iter().map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect()
}

/// The form's fields written into a spec (its first source).
fn fill(spec: &mut FeedSpec, form: &ColumnForm) -> Result<(), MobileError> {
    let title = form.title.trim();
    if title.is_empty() {
        return Err(no("Give the column a name"));
    }
    if form.kinds.is_empty() {
        return Err(no("Pick at least one kind of post"));
    }
    let authors = match form.who.as_str() {
        "follows" => vec!["$contacts".to_string()],
        "trustr" => vec![nm_core::beyond::VARIABLE.to_string()],
        "ranking" => match nm_core::nostr_sdk::prelude::EventId::from_hex(&form.ranking) {
            Ok(id) => vec![nm_core::published::variable(&id)],
            Err(_) => return Err(no("Pick a ranking")),
        },
        "everyone" => Vec::new(),
        "people" => {
            let mut keys = Vec::new();
            for p in words(&form.people) {
                let pk = PublicKey::parse(p.trim_start_matches("nostr:"))
                    .map_err(|_| no(&format!("{p} isn't a person's key")))?;
                keys.push(pk.to_hex());
            }
            if keys.is_empty() {
                return Err(no("Add at least one person"));
            }
            keys
        }
        _ => return Err(no("Choose whose posts to show")),
    };
    let hashtags: Vec<String> =
        words(&form.hashtags).iter().map(|t| t.trim_start_matches('#').to_lowercase()).collect();
    let search = form.search.trim();
    if authors.is_empty() && hashtags.is_empty() && search.is_empty() {
        return Err(no("Everyone's posts need a hashtag or search words to narrow them"));
    }
    if spec.sources.is_empty() {
        spec.sources.push(Query::default());
    }
    let q = &mut spec.sources[0];
    q.kinds = form.kinds.clone();
    q.authors = authors;
    if hashtags.is_empty() {
        q.tags.remove("t");
    } else {
        q.tags.insert("t".into(), hashtags);
    }
    q.search = (!search.is_empty()).then(|| search.to_string());
    spec.title = title.into();
    spec.filters.replies = match form.replies.as_str() {
        "hide" => Replies::Hide,
        "only" => Replies::Only,
        _ => Replies::All,
    };
    spec.filters.media_only = form.media_only;
    spec.filters.include_words = words(&form.include_words);
    spec.filters.exclude_words = words(&form.exclude_words);
    spec.filters.min_rank = form.min_rank.min(100);
    spec.filters.hide_warned = form.hide_warned;
    spec.sort = match form.sort.as_str() {
        "top" => Sort::Top,
        "trusted" => Sort::Trusted,
        _ => Sort::Recent,
    };
    Ok(())
}

fn form_of(spec: &FeedSpec) -> ColumnForm {
    let q = spec.sources.first().cloned().unwrap_or_default();
    let follows = q.authors.iter().any(|a| a == "$contacts");
    let trustr = q.authors == [nm_core::beyond::VARIABLE];
    let ranking = match q.authors.as_slice() {
        [one] => nm_core::published::of_variable(one).map(|id| id.to_hex()),
        _ => None,
    }
    .unwrap_or_default();
    ColumnForm {
        title: spec.title.clone(),
        who: if follows {
            "follows"
        } else if trustr {
            "trustr"
        } else if !ranking.is_empty() {
            "ranking"
        } else if q.authors.is_empty() {
            "everyone"
        } else {
            "people"
        }
        .into(),
        people: q
            .authors
            .iter()
            .filter(|a| !a.starts_with('$'))
            .map(|a| PublicKey::from_hex(a).ok().and_then(|pk| pk.to_bech32().ok()).unwrap_or_else(|| a.clone()))
            .collect(),
        ranking: ranking.clone(),
        kinds: q.kinds.clone(),
        hashtags: q.tags.get("t").cloned().unwrap_or_default(),
        search: q.search.clone().unwrap_or_default(),
        replies: match spec.filters.replies {
            Replies::All => "all",
            Replies::Hide => "hide",
            Replies::Only => "only",
        }
        .into(),
        media_only: spec.filters.media_only,
        include_words: spec.filters.include_words.clone(),
        exclude_words: spec.filters.exclude_words.clone(),
        min_rank: spec.filters.min_rank,
        sort: match spec.sort {
            Sort::Recent => "recent",
            Sort::Top => "top",
            Sort::Trusted => "trusted",
        }
        .into(),
        hide_warned: spec.filters.hide_warned,
        more: spec.sources.len() > 1
            || !spec.variables.is_empty()
            || spec.ai.is_some()
            || spec.rule.is_some()
            || q.dvm.is_some()
            || q.authors.iter().any(|a| a.starts_with('$') && a != "$contacts" && !trustr && ranking.is_empty())
            || q.tags.keys().any(|k| k != "t"),
    }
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
        "beyond" => Ok(SavedColumn::custom(nm_core::feedspec::presets::beyond())),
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
            decks.decks.push(SavedDeck {
                id: nm_core::decks::new_id(),
                name: name.into(),
                icon: String::new(),
                columns: Vec::new(),
            });
        }
        DeckEdit::RenameDeck { deck, name } => {
            let name = name.trim();
            if name.is_empty() {
                return Err(no("Give the deck a name"));
            }
            decks.decks.iter_mut().find(|d| d.id == deck).ok_or_else(|| no("That deck is gone"))?.name = name.into();
        }
        DeckEdit::SetDeckIcon { deck, icon } => {
            if !deck_icons::valid(&icon) {
                return Err(no("That can't be a deck's icon"));
            }
            decks.decks.iter_mut().find(|d| d.id == deck).ok_or_else(|| no("That deck is gone"))?.icon = icon;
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
        DeckEdit::AddCustom { deck, form } => {
            let mut spec = FeedSpec::default();
            fill(&mut spec, &form)?;
            let deck = decks.decks.iter_mut().find(|d| d.id == deck).ok_or_else(|| no("That deck is gone"))?;
            deck.columns.push(SavedColumn::custom(spec));
        }
        DeckEdit::EditCustom { column, form } => {
            let c = decks.column_mut(&column).ok_or_else(|| no("That column is gone"))?;
            let mut spec = c.as_spec().ok_or_else(|| no("That column can't be edited"))?;
            fill(&mut spec, &form)?;
            c.title = spec.title.clone();
            c.feed = String::new();
            c.spec = Some(spec);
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
    /// Waits until decks or settings have arrived from another device since
    /// `seen` (0 the first time), and returns the new count to pass next
    /// time. Read `decks()` again after it returns.
    pub async fn decks_synced(&self, seen: u64) -> u64 {
        let mut watch = self.synced.subscribe();
        loop {
            let now = *watch.borrow_and_update();
            if now != seen || watch.changed().await.is_err() {
                return now;
            }
        }
    }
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

    /// A column's filters, for the form (None for Bookmarks and dashboards).
    pub async fn column_form(&self, column: String) -> Option<ColumnForm> {
        let decks = self.current_decks().await;
        let c = decks.column(&column)?;
        if c.feed.starts_with("widget:") {
            return None;
        }
        c.as_spec().map(|s| form_of(&s))
    }

    /// Share a column publicly (or update what you shared); returns its link.
    pub async fn share_column(&self, column: String) -> Result<String, MobileError> {
        // The core reads the saved decks: make sure these are.
        let decks = self.current_decks().await;
        self.core.save_decks(decks).await.map_err(failed)?;
        self.core.share_column(&column).await.map_err(failed)
    }

    /// Stop sharing a column: asks relays to delete the shared copy.
    pub async fn unshare_column(&self, column: String) -> Result<Decks, MobileError> {
        let mut decks = self.current_decks().await;
        let c = decks.column_mut(&column).ok_or_else(|| no("That column is gone"))?;
        let d = c.shared.take().ok_or_else(|| no("That column isn't shared"))?;
        self.core.unshare_column(&d).await.map_err(failed)?;
        Ok(shown(&self.core.save_decks(decks).await.map_err(failed)?))
    }

    /// Look for newer versions of columns you imported. Ones that would add
    /// relays wait (`Column.waiting`) for `accept_column_update`.
    pub async fn sync_columns(&self) -> Decks {
        self.core.sync_imported_columns().await;
        shown(&self.current_decks().await)
    }

    /// Take the author's newer version of an imported column, new relays and all.
    pub async fn accept_column_update(&self, column: String) -> Decks {
        self.core.accept_column_update(&column).await;
        shown(&self.current_decks().await)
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
        decks.decks.push(SavedDeck {
            id: "second".into(),
            name: "Second".into(),
            icon: String::new(),
            columns: Vec::new(),
        });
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
    fn a_deck_takes_an_icon_and_keeps_it_when_renamed() {
        let mut decks = two_decks();
        let set = |icon: &str| DeckEdit::SetDeckIcon { deck: "second".into(), icon: icon.into() };
        apply(&mut decks, set("icon:music")).unwrap();
        apply(&mut decks, DeckEdit::RenameDeck { deck: "second".into(), name: "Tunes".into() }).unwrap();
        assert!(apply(&mut decks, set("icon:nope")).is_err());
        assert_eq!(decks.decks[1].icon, "icon:music");
        let seen = shown(&decks);
        assert!(matches!(seen.decks[0].face, DeckFace::Line { .. }), "Home gets a house");
        assert!(matches!(seen.decks[1].face, DeckFace::Line { .. }));
        apply(&mut decks, set("emoji:🎵")).unwrap();
        assert!(matches!(&shown(&decks).decks[1].face, DeckFace::Emoji { emoji } if emoji == "🎵"));
        apply(&mut decks, set("")).unwrap();
        assert!(matches!(&shown(&decks).decks[1].face, DeckFace::Initials { letters } if letters == "T"));
        assert!(deck_icons("".into()).iter().all(|i| deck_icons::valid(&i.icon)));
        assert_eq!(emoji_groups("".into()).len(), 9);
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
    #[test]
    fn a_custom_column_round_trips_through_the_form() {
        let mut decks = two_decks();
        let home = decks.decks[0].id.clone();
        let form = ColumnForm {
            title: "Bird pictures".into(),
            who: "follows".into(),
            kinds: vec![1, 20],
            hashtags: vec!["#Ravens".into(), " ".into()],
            replies: "hide".into(),
            media_only: true,
            exclude_words: vec!["crow".into()],
            sort: "top".into(),
            ..Default::default()
        };
        apply(&mut decks, DeckEdit::AddCustom { deck: home.clone(), form: form.clone() }).unwrap();
        let added = decks.decks[0].columns.last().unwrap().clone();
        let spec = added.spec.clone().unwrap();
        assert_eq!(spec.sources[0].authors, vec!["$contacts"]);
        assert_eq!(spec.sources[0].tags["t"], vec!["ravens"]);
        let back = form_of(&spec);
        assert_eq!((back.who.as_str(), back.replies.as_str(), back.sort.as_str()), ("follows", "hide", "top"));
        assert!(back.media_only && !back.more);
        // Editing changes the filters and keeps the column.
        let edit = ColumnForm { title: "Birds".into(), media_only: false, ..back };
        apply(&mut decks, DeckEdit::EditCustom { column: added.id.clone(), form: edit }).unwrap();
        let after = decks.column(&added.id).unwrap();
        assert_eq!(after.title, "Birds");
        assert!(!after.spec.as_ref().unwrap().filters.media_only);
        // Everyone, with nothing to narrow it, is refused.
        let wide = ColumnForm { title: "All".into(), who: "everyone".into(), kinds: vec![1], ..Default::default() };
        assert!(apply(&mut decks, DeckEdit::AddCustom { deck: home, form: wide }).is_err());
    }
}
