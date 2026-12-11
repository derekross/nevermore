//! Highlights (NIP-84 kind 9802) on articles: read the ones from you and
//! your network, and highlight a passage yourself.

use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::pow::MiningJob;
use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

#[derive(Debug, Clone, Serialize)]
pub struct Highlight {
    pub id: String,
    pub pubkey: String,
    pub text: String,
    pub comment: String,
    pub at: u64,
    pub mine: bool,
}

/// Longest passage kept (a highlight is a quote, not a copy).
const MAX_TEXT: usize = 2000;

fn coordinate(article: &Event) -> Coordinate {
    Coordinate::new(article.kind, article.pubkey).identifier(article.tags.identifier().unwrap_or_default())
}

impl Core {
    /// Highlights on an article from you and people in your network (two
    /// hops), newest first. Spam and mutes are left out.
    pub async fn highlights(&self, article: &Event) -> Vec<Highlight> {
        let a = coordinate(article).to_string();
        let by_a =
            Filter::new().kind(Kind::Highlight).custom_tag(SingleLetterTag::from_char('a').expect("a"), a).limit(300);
        let by_e = Filter::new().kind(Kind::Highlight).event(article.id).limit(300);
        let mut found: Vec<Event> = Vec::new();
        for f in [&by_a, &by_e] {
            if let Ok(s) = self.store.query(f.clone()).await {
                found.extend(s);
            }
        }
        let mut relays = self.bootstrap_relays.clone();
        relays.extend(self.own_relays(&article.pubkey).await);
        relays.sort();
        relays.dedup();
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![by_a.clone(), by_e.clone()])));
        if let Ok(more) = self.client.fetch_events(target).timeout(Duration::from_secs(6)).await {
            found.extend(more);
        }
        let mut seen = std::collections::HashSet::new();
        found.retain(|e| seen.insert(e.id));
        found.sort_by_key(|e| std::cmp::Reverse(e.created_at));
        let me = self.account().await;
        let mut out = Vec::new();
        for e in found {
            let hop = self.trust.read().await.graph.score(&e.pubkey).hop;
            let near =
                matches!(hop, nm_trust::wot::Hop::Me | nm_trust::wot::Hop::Follow | nm_trust::wot::Hop::FollowOfFollow);
            if !near && Some(e.pubkey) != me {
                continue;
            }
            if !matches!(self.judge(&e, Default::default(), None).await, nm_trust::verdict::Verdict::Show) {
                continue;
            }
            let text = e.content.trim();
            if text.is_empty() {
                continue;
            }
            out.push(Highlight {
                id: e.id.to_hex(),
                pubkey: e.pubkey.to_hex(),
                text: text.chars().take(MAX_TEXT).collect(),
                comment: e
                    .tags
                    .iter()
                    .find(|t| t.kind() == "comment")
                    .and_then(|t| t.content())
                    .unwrap_or("")
                    .chars()
                    .take(500)
                    .collect(),
                at: e.created_at.as_secs(),
                mine: Some(e.pubkey) == me,
            });
        }
        out
    }

    /// Highlight a passage of an article, optionally with a comment.
    pub async fn highlight(
        self: &Arc<Self>,
        article: &Event,
        text: &str,
        comment: &str,
    ) -> Result<Published, CoreError> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return Err(CoreError::Publish("select some text to highlight".into()));
        }
        if text.chars().count() > MAX_TEXT {
            return Err(CoreError::Publish("that's too long for a highlight".into()));
        }
        let a = coordinate(article).to_string();
        let tag = |v: &[&str]| Tag::parse(v.iter().copied()).map_err(|e| CoreError::Publish(e.to_string()));
        let mut tags = vec![
            tag(&["a", &a])?,
            Tag::event(article.id),
            tag(&["p", &article.pubkey.to_hex(), "", "author"])?,
            tag(&["alt", "A highlight from an article"])?,
        ];
        let comment = comment.trim();
        if !comment.is_empty() {
            tags.push(tag(&["comment", &comment.chars().take(500).collect::<String>()])?);
        }
        let builder = EventBuilder::new(Kind::Highlight, text).tags(tags);
        let published = self.publish(builder, PowChoice::Off, MiningJob::default()).await?;
        let theirs = self.own_relays(&article.pubkey).await;
        if !theirs.is_empty() {
            let _ = self.client.send_event(&published.event).to(theirs).await;
        }
        Ok(published)
    }
}

/// Mark highlighted passages in a block of rendered (escaped) HTML: each
/// passage found verbatim gets a background. `mark` is the colour
/// placeholder the view swaps for the skin's. Returns how many matched.
pub fn mark_passages(html: &mut String, passages: &[String], mark: &str) -> Vec<usize> {
    let mut hits = Vec::new();
    for (i, p) in passages.iter().enumerate() {
        let needle = escape(p);
        if needle.len() < 3 {
            continue;
        }
        if let Some(at) = html.find(&needle) {
            // Don't wrap inside a tag or an attribute.
            let before = &html[..at];
            if before.rfind('<') > before.rfind('>') {
                continue;
            }
            let wrapped = format!("<span style=\"background-color:{mark}\">{needle}</span>");
            html.replace_range(at..at + needle.len(), &wrapped);
            hits.push(i);
        }
    }
    hits
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passages_are_marked_outside_tags() {
        let mut html = "<p>Relays are <a href=\"x\">dumb pipes</a> and that is fine &amp; good.</p>".to_string();
        let hits = mark_passages(
            &mut html,
            &["that is fine & good".into(), "href".into(), "not here".into(), "Relays are".into()],
            "#0b0c0d",
        );
        assert_eq!(hits, vec![0, 3]);
        assert!(html.contains("<span style=\"background-color:#0b0c0d\">that is fine &amp; good</span>"));
        assert!(html.contains("<a href=\"x\">"), "attributes untouched");
    }
}
