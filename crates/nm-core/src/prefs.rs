//! Posting preferences, saved in the encrypted database (see `saved`).
//! (M3 syncs these between machines via NIP-78.)

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::CoreError;

const NAME: &str = "prefs";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Add `["client", "Nevermore"]` to public posts.
    pub client_tag: bool,
    /// While typing `@name`, also ask search relays when nothing you have
    /// stored matches (sends what you typed to them).
    pub mention_relay_search: bool,
    /// Proof of work for my posts, in leading zero bits. 0 = off.
    pub pow_bits: u8,
    /// Which kinds get proof of work by default (notes and comments).
    pub pow_kinds: Vec<u16>,
    /// Notifications: only from people in your network (collapse others).
    pub notifications_network_only: bool,
    /// Show a ⛏ badge on notes with at least this much proof of work.
    pub pow_badge_min: u8,
    /// Strangers' replies with at least `pow_badge_min` bits skip the
    /// out-of-network trust rule (still checked for spam). Off by default.
    pub pow_passes_trust: bool,
    /// Pictures and media load by themselves from your network too (people
    /// followed by people you follow), not only from people you follow.
    pub media_from_network: bool,
    /// Collapse strangers' replies when nspam scores the author as spam.
    pub nspam_enabled: bool,
    /// Raw nspam score at or above which an author counts as spam.
    pub nspam_threshold: f32,
    /// Wallet: never zap more than this at once (hard limit).
    pub zap_max_sats: u64,
    /// Wallet: never spend more than this per day through Nevermore.
    pub zap_daily_sats: u64,
    /// Ask before zapping more than this.
    pub zap_confirm_above: u64,
    /// Amounts offered in the zap menu.
    pub zap_amounts: Vec<u64>,
    /// Every post is also sent to these relays.
    pub broadcast_relays: Vec<String>,
    /// Where profiles and relay lists are looked up (empty = defaults).
    pub indexer_relays: Vec<String>,
    /// Profile tabs in your preferred order (empty = default order).
    pub profile_tab_order: Vec<String>,
    /// Profile tabs you hid.
    pub profile_tabs_hidden: Vec<String>,
    /// Sync decks and settings between your devices (encrypted, NIP-78).
    pub sync_settings: bool,
    /// Which assistant builds columns: "claude", "opencode", "off", or ""
    /// (whichever is installed).
    pub ai_backend: String,
    /// Model for the assistant ("" = its default).
    pub ai_model: String,
    /// Authors you marked "not spam" (hex): spam filters never apply to them.
    pub safelist: Vec<String>,
    /// People you closed in "People to follow" (hex): never suggested again.
    pub hidden_suggestions: Vec<String>,
    /// Your reactions, in order (up to six). The first is what a click or
    /// `f` sends; the rest are a press-and-hold away.
    pub reactions: Vec<String>,
    /// Relays you allow to know who you are (NIP-42 sign-in).
    pub auth_relays: Vec<String>,
    /// Where else to sign in when asked: "allowed" (only `auth_relays`),
    /// "mine" (also your own relays) or "any".
    pub auth_policy: String,
    /// Spell check language ("en_US", …): "" = the system's, "off" = none.
    pub spell_language: String,
    /// Words you added to your dictionary.
    pub spell_words: Vec<String>,
    /// A local LLM for column rules: an OpenAI-compatible address on this
    /// computer or your network (Ollama: http://127.0.0.1:11434/v1).
    pub classifier_url: String,
    /// Its model name ("" = column rules are off).
    pub classifier_model: String,
}

/// The reactions you start with.
pub const DEFAULT_REACTIONS: [&str; 6] = ["❤️", "🤙", "🔥", "😂", "🫂", "👀"];

/// A reaction someone could pick: an emoji (or "+"), not text.
pub fn valid_reaction(r: &str) -> bool {
    let r = r.trim();
    r == "+"
        || (!r.is_empty()
            && r.len() <= 32
            && r.chars().count() <= 10
            && !r.chars().any(|c| c.is_whitespace() || c.is_control() || c.is_ascii_alphanumeric()))
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            client_tag: true,
            mention_relay_search: true,
            pow_bits: 0,
            pow_kinds: vec![1, 1111],
            notifications_network_only: false,
            pow_badge_min: 16,
            pow_passes_trust: false,
            media_from_network: false,
            nspam_enabled: true,
            nspam_threshold: nm_trust::nspam::SPAM_THRESHOLD,
            zap_max_sats: 10_000,
            zap_daily_sats: 50_000,
            zap_confirm_above: 1_000,
            zap_amounts: vec![21, 100, 500, 1_000, 5_000],
            broadcast_relays: Vec::new(),
            indexer_relays: Vec::new(),
            profile_tab_order: Vec::new(),
            profile_tabs_hidden: Vec::new(),
            sync_settings: true,
            ai_backend: String::new(),
            ai_model: String::new(),
            safelist: Vec::new(),
            hidden_suggestions: Vec::new(),
            reactions: DEFAULT_REACTIONS.iter().map(|r| r.to_string()).collect(),
            auth_relays: Vec::new(),
            auth_policy: "allowed".into(),
            spell_language: String::new(),
            spell_words: Vec::new(),
            classifier_url: "http://127.0.0.1:11434/v1".into(),
            classifier_model: String::new(),
        }
    }
}

impl Prefs {
    pub async fn load(store: &nm_store::Store, dir: &Path) -> Self {
        crate::saved::read(store, dir, NAME).await.unwrap_or_default()
    }

    pub async fn save(&self, store: &nm_store::Store) -> Result<(), CoreError> {
        crate::saved::write(store, NAME, self).await
    }

    /// Clamp values from the UI to something sane.
    pub fn sanitized(mut self) -> Self {
        self.pow_bits = self.pow_bits.min(32);
        self.auth_relays = self
            .auth_relays
            .iter()
            .map(|u| crate::relay_auth::key(u))
            .filter(|u| u.starts_with("wss://") || u.starts_with("ws://"))
            .collect();
        self.auth_policy = crate::relay_auth::Policy::parse(&self.auth_policy).as_str().to_string();
        self.spell_words.retain(|w| {
            let w = w.trim();
            !w.is_empty() && w.chars().count() <= 64 && !w.chars().any(char::is_whitespace)
        });
        self.spell_words.sort();
        self.spell_words.dedup();
        self.spell_words.truncate(10_000);
        if self.spell_language.chars().count() > 32 || self.spell_language.contains(['/', '\\', '.']) {
            self.spell_language.clear();
        }
        self.auth_relays.sort();
        self.auth_relays.dedup();
        self.safelist.retain(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()));
        self.safelist.sort();
        self.safelist.dedup();
        self.safelist.truncate(2000);
        self.hidden_suggestions.retain(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()));
        self.hidden_suggestions.sort();
        self.hidden_suggestions.dedup();
        self.hidden_suggestions.truncate(5000);
        let mut reactions: Vec<String> = Vec::new();
        for r in self.reactions.iter().map(|r| r.trim().to_string()) {
            if valid_reaction(&r) && !reactions.contains(&r) && reactions.len() < 6 {
                reactions.push(r);
            }
        }
        if reactions.is_empty() {
            reactions = DEFAULT_REACTIONS.iter().map(|r| r.to_string()).collect();
        }
        self.reactions = reactions;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn defaults_and_round_trip() {
        let dir = std::env::temp_dir().join(format!("nm-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = nm_store::Store::open_in_memory(&[2; 32]).unwrap();
        let p = Prefs::load(&store, &dir).await;
        assert!(p.client_tag);
        assert_eq!(p.pow_bits, 0);
        assert_eq!(p.reactions.len(), 6);
        let changed = Prefs { pow_bits: 20, ..p };
        changed.save(&store).await.unwrap();
        assert_eq!(Prefs::load(&store, &dir).await.pow_bits, 20);
        assert_eq!(Prefs { pow_bits: 99, ..Prefs::default() }.sanitized().pow_bits, 32);
        let r = |v: &[&str]| {
            Prefs { reactions: v.iter().map(|s| s.to_string()).collect(), ..Prefs::default() }.sanitized().reactions
        };
        assert_eq!(r(&["🔥", " 🔥 ", "hello", "<b>", "+", "👨‍👩‍👧"]), vec!["🔥", "+", "👨‍👩‍👧"], "emoji only, no repeats");
        assert_eq!(r(&[]).len(), 6, "never empty");
        assert_eq!(r(&["1", "2", "3", "4", "5", "6", "7"]).len(), 6);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn safelist_is_cleaned() {
        let k = "a".repeat(64);
        let p = Prefs { safelist: vec![k.clone(), "junk".into(), k.clone()], ..Prefs::default() }.sanitized();
        assert_eq!(p.safelist, vec![k]);
    }
}
