//! A column's rows as plain data: what [`crate::column::feed`] reports,
//! applied in order. The Android app shows this directly; the desktop keeps
//! its own copy inside its Qt list model (which also has to tell Qt exactly
//! which rows moved).

use std::collections::{HashMap, HashSet};

use nm_core::nostr_sdk::prelude::*;

use crate::column::{Update, Who};
use crate::rows::{self, Row};

/// Past this many rows the far end goes (it's still in the store:
/// scrolling back brings it again).
const MOST_ROWS: usize = 3000;
const KEEP_ROWS: usize = 2500;

#[derive(Debug, Default)]
pub struct Rows {
    pub loading: bool,
    pub status: String,
    rows: Vec<Row>,
    ids: HashSet<EventId>,
    names: HashMap<PublicKey, String>,
    pictures: HashMap<PublicKey, String>,
    shapes: HashMap<PublicKey, String>,
    trusted: HashSet<PublicKey>,
    stats: HashMap<EventId, nm_core::Engagement>,
    /// Threads read oldest first.
    ascending: bool,
    /// A page from scrolling back is on its way.
    pub older_busy: bool,
    /// Nothing older was found last time: stop asking.
    pub older_done: bool,
}

impl Rows {
    pub fn new(ascending: bool) -> Self {
        Self { loading: true, ascending, ..Self::default() }
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// A person's display name, or their short npub until it's known.
    pub fn name(&self, pk: &PublicKey) -> String {
        self.names.get(pk).cloned().unwrap_or_else(|| rows::short_npub(pk))
    }

    pub fn known_name(&self, pk: &PublicKey) -> Option<String> {
        self.names.get(pk).cloned()
    }

    pub fn picture(&self, pk: &PublicKey) -> Option<&str> {
        self.pictures.get(pk).map(String::as_str)
    }

    pub fn shape(&self, pk: &PublicKey) -> Option<&str> {
        self.shapes.get(pk).map(String::as_str)
    }

    /// Whether this author's media loads without asking.
    pub fn trusts(&self, pk: &PublicKey) -> bool {
        self.trusted.contains(pk)
    }

    pub fn stats(&self, id: &EventId) -> Option<&nm_core::Engagement> {
        self.stats.get(id)
    }

    /// The time to ask for the page before, when scrolling back.
    pub fn oldest(&self) -> Option<Timestamp> {
        self.rows.iter().map(|r| r.created_at).min()
    }

    pub fn apply(&mut self, update: Update) {
        match update {
            Update::Status { loading, text } => {
                self.loading = loading;
                self.status = text;
            }
            Update::Trusted(trusted) => self.trusted = trusted,
            Update::Names(who) => self.names(who),
            Update::Rows(rows) => {
                self.merge(rows);
            }
            Update::Older(rows) => {
                let added = self.merge(rows);
                self.older_busy = false;
                self.older_done = added == 0;
            }
            Update::Remove(ids) => self.remove(&ids),
            Update::Rejudge(verdicts) => {
                for row in &mut self.rows {
                    if let Some(v) = verdicts.get(&row.id) {
                        row.hidden = v.clone();
                    }
                }
            }
            Update::Deleted { gone, keep_through } => self.deleted(&gone, keep_through),
            Update::Quotes(found) => self.quotes(&found),
            Update::Reposts(originals) => self.reposts(&originals),
            Update::Stats(counts) => self.stats.extend(counts),
        }
    }

    /// Insert rows not yet shown, newest first (threads: oldest first;
    /// ranked columns: by rank). Returns how many were new.
    fn merge(&mut self, incoming: Vec<Row>) -> usize {
        let before = self.ids.len();
        for row in incoming {
            if self.ids.insert(row.id) {
                self.rows.push(row);
            }
        }
        let added = self.ids.len() - before;
        if added > 0 {
            let key = |r: &Row| (r.rank, r.created_at, std::cmp::Reverse(r.id));
            if self.ascending {
                self.rows.sort_by_key(key);
            } else {
                self.rows.sort_by_key(|r| std::cmp::Reverse(key(r)));
            }
            if self.rows.len() > MOST_ROWS && !self.ascending && !self.older_busy {
                for row in self.rows.drain(KEEP_ROWS..) {
                    self.ids.remove(&row.id);
                    self.stats.remove(&row.target());
                }
                self.older_done = false;
            }
        }
        added
    }

    fn remove(&mut self, ids: &HashSet<EventId>) {
        if ids.is_empty() {
            return;
        }
        self.rows.retain(|r| !ids.contains(&r.id));
        self.ids.retain(|id| !ids.contains(id));
    }

    /// Notes their authors deleted: drop them, and rows about them (reposts,
    /// likes, zaps). In a thread, ones up to `keep_through` (the opened note
    /// and what it answers) stay as a placeholder so the replies make sense.
    fn deleted(&mut self, gone: &HashSet<EventId>, keep_through: Option<Timestamp>) {
        let mut remove: HashSet<EventId> = HashSet::new();
        for r in &mut self.rows {
            let about = r.subject.is_some_and(|s| gone.contains(&s))
                || r.context.as_ref().is_some_and(|c| gone.contains(&c.id));
            if gone.contains(&r.id) && keep_through.is_some_and(|t| r.created_at <= t) {
                if r.action != rows::DELETED {
                    *r = rows::deleted_placeholder(r.id, r.author, r.created_at);
                }
            } else if gone.contains(&r.id) || about {
                remove.insert(r.id);
            }
        }
        self.remove(&remove);
    }

    fn names(&mut self, who: HashMap<PublicKey, Who>) {
        for (pk, (name, picture, shape)) in who {
            if let Some(name) = name {
                self.names.insert(pk, name);
            }
            if let Some(picture) = picture {
                self.pictures.insert(pk, picture);
            }
            if let Some(shape) = shape {
                self.shapes.insert(pk, shape);
            }
        }
    }

    /// Quoted notes arrived: fill them into the rows that quote them.
    fn quotes(&mut self, found: &HashMap<EventId, (PublicKey, String)>) {
        for row in &mut self.rows {
            for (id, q) in row.quoted.iter_mut() {
                if q.is_none() {
                    *q = found.get(id).cloned();
                }
            }
            if let Some(c) = row.context.as_mut()
                && c.found.is_none()
            {
                c.found = found.get(&c.id).cloned();
            }
        }
    }

    /// Originals of reposts arrived: show them in place of "Loading…".
    fn reposts(&mut self, originals: &HashMap<EventId, Event>) {
        for row in &mut self.rows {
            if row.reposted_by.is_some()
                && row.content.is_none()
                && let Some(o) = row.subject.and_then(|s| originals.get(&s))
            {
                let mut filled = rows::row(o);
                filled.id = row.id;
                filled.created_at = row.created_at;
                filled.reposted_by = row.reposted_by;
                filled.subject = Some(o.id);
                filled.hidden = row.hidden.clone();
                *row = filled;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(keys: &Keys, text: &str, at: u64) -> Event {
        EventBuilder::new(Kind::TextNote, text).custom_created_at(Timestamp::from_secs(at)).finalize(keys).unwrap()
    }

    #[test]
    fn rows_merge_newest_first_and_once() {
        let keys = Keys::generate();
        let (old, new) = (note(&keys, "old", 100), note(&keys, "new", 200));
        let mut state = Rows::new(false);
        state.apply(Update::Rows(vec![rows::row(&old)]));
        state.apply(Update::Rows(vec![rows::row(&new), rows::row(&old)]));
        let shown: Vec<&str> = state.rows().iter().map(|r| r.text.as_str()).collect();
        assert_eq!(shown, ["new", "old"]);
    }

    #[test]
    fn a_thread_reads_oldest_first() {
        let keys = Keys::generate();
        let mut state = Rows::new(true);
        state.apply(Update::Rows(vec![rows::row(&note(&keys, "second", 200)), rows::row(&note(&keys, "first", 100))]));
        assert_eq!(state.rows()[0].text, "first");
    }

    #[test]
    fn an_empty_older_page_stops_the_asking() {
        let keys = Keys::generate();
        let mut state = Rows::new(false);
        state.older_busy = true;
        state.apply(Update::Older(vec![rows::row(&note(&keys, "older", 50))]));
        assert!(!state.older_busy && !state.older_done);
        state.apply(Update::Older(Vec::new()));
        assert!(state.older_done);
    }

    #[test]
    fn a_deleted_note_goes_and_names_fill_in() {
        let keys = Keys::generate();
        let e = note(&keys, "soon gone", 100);
        let mut state = Rows::new(false);
        state.apply(Update::Rows(vec![rows::row(&e)]));
        state.apply(Update::Names(HashMap::from([(keys.public_key(), (Some("Edgar".to_string()), None, None))])));
        assert_eq!(state.name(&keys.public_key()), "Edgar");
        state.apply(Update::Deleted { gone: HashSet::from([e.id]), keep_through: None });
        assert!(state.rows().is_empty());
    }
}
