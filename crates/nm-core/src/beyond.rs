//! People TrustR trusts whom you don't follow: `$trustr` in a column, and
//! the order of "People to follow". Never anyone you follow, muted, or that
//! someone you follow muted or reported.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nm_trust::wot::Graph;
use nostr_sdk::prelude::*;

use crate::Core;

/// The variable a column uses for them.
pub const VARIABLE: &str = "$trustr";
/// How many are asked for by name. (With a hashtag or search words, everyone
/// is asked, and only ranked people are kept.)
pub const TOP: usize = 500;

/// Ranked people beyond your follows.
#[derive(Debug, Clone, Default)]
pub(crate) struct Beyond {
    /// The highest ranked, best first.
    pub top: Vec<PublicKey>,
    /// All of them.
    pub all: Arc<HashSet<PublicKey>>,
}

/// Ranked people who may be shown, best first: by score, then by how many of
/// your follows follow them (thousands share the top scores).
pub(crate) fn order(
    ranks: &HashMap<PublicKey, u8>,
    graph: &Graph,
    leave_out: impl Fn(&PublicKey) -> bool,
) -> Vec<PublicKey> {
    let mut out: Vec<(u8, u32, PublicKey)> = ranks
        .iter()
        .filter(|(pk, _)| !graph.follows().contains(*pk) && graph.score(pk).flagged_by == 0 && !leave_out(pk))
        .map(|(pk, rank)| (*rank, graph.followed_by(pk), *pk))
        .collect();
    out.sort_unstable_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then(a.2.cmp(&b.2)));
    out.into_iter().map(|(_, _, pk)| pk).collect()
}

impl Core {
    /// Which ranking an account's `$trustr` stands for now (when it was
    /// made), or None: TrustR is off for it.
    pub async fn trustr_ranking_at(&self, me: &PublicKey) -> Option<u64> {
        if let Some(r) = self.trust.read().await.trustr.as_ref().filter(|r| r.owner == *me) {
            return Some(r.at);
        }
        self.ranking_of(me).await.map(|r| r.at)
    }

    /// `$trustr` for an account. None: it has no ranking.
    pub(crate) async fn beyond(&self, me: &PublicKey) -> Option<Beyond> {
        let ranking = self.ranking_of(me).await?;
        let active = self.account().await == Some(*me);
        // Right after start the web of trust is still being read; the order
        // leans on it. (Another account's column does without.)
        if active {
            for _ in 0..24 {
                if self.trust.read().await.ready {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
        let muted = self.mutes().await.people;
        let own = {
            let t = self.trust.read().await;
            (active && t.ready).then(|| t.graph.clone())
        };
        let graph = match own {
            Some(g) => g,
            None => {
                let follows = self.follows(me).await;
                self.build_graph(me, &follows).await
            }
        };
        let me = *me;
        let ordered =
            tokio::task::spawn_blocking(move || order(&ranking.ranks, &graph, |pk| *pk == me || muted.contains(pk)))
                .await
                .ok()?;
        Some(Beyond { top: ordered.iter().take(TOP).copied().collect(), all: Arc::new(ordered.into_iter().collect()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_then_familiarity_and_nobody_you_know_or_your_network_flagged() {
        let [me, a, b, c, d, e, f, g] = std::array::from_fn(|_| Keys::generate());
        let list = |k: &Keys, kind: Kind, who: &[&Keys]| {
            EventBuilder::new(kind, "").tags(who.iter().map(|p| Tag::public_key(p.public_key()))).finalize(k).unwrap()
        };
        let mut graph = Graph::build(
            me.public_key(),
            Some(&list(&me, Kind::ContactList, &[&a, &b])),
            &[list(&a, Kind::ContactList, &[&c, &d]), list(&b, Kind::ContactList, &[&d])],
        );
        graph.add_flags(&[list(&a, Kind::MuteList, &[&e])]);
        let ranks: HashMap<PublicKey, u8> = [(&a, 100), (&c, 90), (&d, 90), (&e, 99), (&f, 95), (&g, 98), (&me, 100)]
            .into_iter()
            .map(|(k, r)| (k.public_key(), r))
            .collect();
        let out = order(&ranks, &graph, |pk| *pk == g.public_key() || *pk == me.public_key());
        assert_eq!(out, [f.public_key(), d.public_key(), c.public_key()]);
    }
}
