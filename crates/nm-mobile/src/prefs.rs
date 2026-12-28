//! The rest of Settings: the same preferences the desktop keeps (posting,
//! reactions, spam, wallet limits, sync), who you trust, relay sign-in, the
//! proxy, and moving on from a compromised key. All of it is the core's;
//! this only hands it to the phone as plain records.

use std::time::Duration;

use nm_core::nostr_sdk::prelude::*;

use crate::{Mobile, MobileError, away, failed};

/// Your account's preferences. They sync with your other devices.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Prefs {
    pub client_tag: bool,
    pub mention_relay_search: bool,
    /// Proof of work on your notes, in bits (0 = off).
    pub pow_bits: u8,
    /// Notes with at least this much proof of work show ⛏.
    pub pow_badge_min: u8,
    /// Strangers' replies with that much proof of work aren't collapsed.
    pub pow_passes_trust: bool,
    /// Pictures and media load from your network too, not only your follows.
    pub media_from_network: bool,
    /// Notifications only from your network.
    pub network_notifications: bool,
    pub spam_filter: bool,
    /// The spam score, in percent, at which an author counts as spam.
    pub spam_percent: u8,
    pub zap_max_sats: u64,
    pub zap_daily_sats: u64,
    pub zap_confirm_above: u64,
    pub sync_settings: bool,
    /// Up to six; the first is what a tap sends.
    pub reactions: Vec<String>,
}

/// A profile tab in your order.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TabPref {
    pub key: String,
    pub label: String,
    pub hidden: bool,
    /// Only shows when the person has that kind of content.
    pub optional: bool,
}

/// Someone (or a relay, or a service) in one of the safety lists.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Listed {
    /// Hex key; empty for a relay.
    pub pubkey: String,
    pub name: String,
    /// Why they're here, or a provider's relay.
    pub note: String,
    pub count: u32,
}

/// Something Nevermore asked your signer to sign.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Signed {
    pub at: u64,
    pub kind: u16,
    /// "signed", "declined", "failed" or "cancelled".
    pub outcome: String,
    pub summary: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Safety {
    pub not_spam: Vec<Listed>,
    pub filtered: Vec<Listed>,
    pub providers: Vec<Listed>,
    pub dropped_relays: Vec<Listed>,
    pub signatures: Vec<Signed>,
}

/// TrustR's ranking of people from your point of view.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Trustr {
    pub on: bool,
    pub people: u64,
    /// When it was made (unix seconds).
    pub at: u64,
    /// Over a week old.
    pub stale: bool,
    pub working: bool,
    pub step: String,
    pub error: String,
    /// A request already sent may still bring its ranking.
    pub waiting: bool,
    /// It refreshes by itself, this often, next at (unix seconds).
    pub auto: bool,
    pub every_days: u32,
    pub next: u64,
}

/// A trust provider people you follow use.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FriendProvider {
    pub service: String,
    pub relay: String,
    /// A few of their names.
    pub users: Vec<String>,
    pub count: u32,
}

/// A relay Nevermore is connected to, with what it says about itself.
#[derive(Debug, Clone, uniffi::Record)]
pub struct RelayRow {
    pub url: String,
    /// "connected", "connecting", "disconnected", "sleeping" or "banned".
    pub status: String,
    /// "yours", "discovery" or "outbox" (reached to read someone).
    pub role: String,
    pub name: String,
    pub description: String,
    pub software: String,
    pub contact: String,
    pub auth_required: bool,
    pub payment_required: bool,
    pub restricted_writes: bool,
    pub payments_url: String,
    pub posting_policy: String,
    /// Why its details couldn't be read, if they couldn't.
    pub error: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RelaySignIn {
    /// Relays that asked and aren't allowed.
    pub requests: Vec<String>,
    pub allowed: Vec<String>,
    /// "allowed", "mine" or "any".
    pub policy: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Proxy {
    /// "off", "all" or "onion": what's saved.
    pub mode: String,
    pub address: String,
    /// What this session started with.
    pub running: String,
    pub running_address: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct OldFriend {
    pub pubkey: String,
    pub name: String,
    pub verifies: bool,
    pub asked: bool,
}

/// What's known about your old key, for the "compromised key" steps.
#[derive(Debug, Clone, uniffi::Record)]
pub struct OldAccount {
    pub pubkey: String,
    pub name: String,
    /// Your claim is posted.
    pub claimed: bool,
    /// The old profile has something your new one lacks.
    pub profile_to_copy: bool,
    pub to_follow: u32,
    pub friends: Vec<OldFriend>,
}

fn mode_word(m: nm_core::network::ProxyMode) -> &'static str {
    match m {
        nm_core::network::ProxyMode::Off => "off",
        nm_core::network::ProxyMode::All => "all",
        nm_core::network::ProxyMode::Onion => "onion",
    }
}

fn key(s: &str) -> Result<PublicKey, MobileError> {
    PublicKey::parse(s.trim().trim_start_matches("nostr:"))
        .map_err(|_| MobileError::Failed("That isn't an npub or public key.".into()))
}

/// A row of the core's safety report, as a record.
macro_rules! listed {
    ($rows:expr) => {
        $rows.into_iter().map(|p| Listed { pubkey: p.pubkey, name: p.name, note: p.reason, count: p.count }).collect()
    };
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    pub async fn prefs(&self) -> Prefs {
        let p = self.core.prefs().await;
        Prefs {
            client_tag: p.client_tag,
            mention_relay_search: p.mention_relay_search,
            pow_bits: p.pow_bits,
            pow_badge_min: p.pow_badge_min,
            pow_passes_trust: p.pow_passes_trust,
            media_from_network: p.media_from_network,
            network_notifications: p.notifications_network_only,
            spam_filter: p.nspam_enabled,
            spam_percent: (p.nspam_threshold * 100.0).round().clamp(50.0, 99.0) as u8,
            zap_max_sats: p.zap_max_sats,
            zap_daily_sats: p.zap_daily_sats,
            zap_confirm_above: p.zap_confirm_above,
            sync_settings: p.sync_settings,
            reactions: p.reactions,
        }
    }

    /// Save preferences (everything this record doesn't hold stays as it is).
    pub async fn set_prefs(&self, to: Prefs) -> Result<Prefs, MobileError> {
        let mut p = self.core.prefs().await;
        p.client_tag = to.client_tag;
        p.mention_relay_search = to.mention_relay_search;
        p.pow_bits = to.pow_bits.min(32);
        p.pow_badge_min = to.pow_badge_min.min(64);
        p.pow_passes_trust = to.pow_passes_trust;
        p.media_from_network = to.media_from_network;
        p.notifications_network_only = to.network_notifications;
        p.nspam_enabled = to.spam_filter;
        p.nspam_threshold = f32::from(to.spam_percent.clamp(50, 99)) / 100.0;
        p.zap_max_sats = to.zap_max_sats.max(1);
        p.zap_daily_sats = to.zap_daily_sats.max(1);
        p.zap_confirm_above = to.zap_confirm_above;
        p.sync_settings = to.sync_settings;
        p.reactions = to.reactions;
        self.core.set_prefs(p).await.map_err(failed)?;
        Ok(self.prefs().await)
    }

    /// "about 2 s": how long `bits` of proof of work takes on this phone.
    pub async fn pow_estimate(&self, bits: u8) -> String {
        if bits == 0 {
            return String::new();
        }
        static RATE: tokio::sync::OnceCell<f64> = tokio::sync::OnceCell::const_new();
        let rate = *RATE
            .get_or_init(|| async {
                tokio::task::spawn_blocking(|| nm_core::pow::measure_rate(150)).await.unwrap_or(0.0)
            })
            .await;
        if rate <= 0.0 {
            return String::new();
        }
        match nm_core::pow::estimate_seconds(bits, rate) {
            s if s < 1.0 => "under a second".into(),
            s if s < 90.0 => format!("about {s:.0} s"),
            s if s < 5400.0 => format!("about {:.0} min", s / 60.0),
            s => format!("about {:.1} h", s / 3600.0),
        }
    }

    /// Every profile tab in your order, with whether you hid it.
    pub async fn profile_tab_prefs(&self) -> Vec<TabPref> {
        use nm_core::profile_tabs::{TABS, arrange, label};
        let prefs = self.core.prefs().await;
        let all: Vec<String> = TABS.iter().map(|(k, _, _)| k.to_string()).collect();
        arrange(&all, &prefs.profile_tab_order, &[])
            .into_iter()
            .map(|k| TabPref {
                label: label(&k).into(),
                hidden: prefs.profile_tabs_hidden.contains(&k),
                optional: TABS.iter().any(|(t, _, o)| *t == k && *o),
                key: k,
            })
            .collect()
    }

    pub async fn set_profile_tab_prefs(&self, order: Vec<String>, hidden: Vec<String>) -> Result<(), MobileError> {
        let known = |t: &String| nm_core::profile_tabs::TABS.iter().any(|(k, _, _)| k == t);
        let mut prefs = self.core.prefs().await;
        prefs.profile_tab_order = order.into_iter().filter(known).collect();
        prefs.profile_tabs_hidden = hidden.into_iter().filter(|t| known(t) && t != "about").collect();
        self.core.set_prefs(prefs).await.map_err(failed)
    }

    /// The safety lists: who you marked "not spam", who was collapsed this
    /// session, your trust providers, dropped relays and what was signed.
    pub async fn safety(&self) -> Safety {
        let r = self.core.safety_report().await;
        Safety {
            not_spam: listed!(r.safelist),
            filtered: listed!(r.filtered),
            providers: listed!(r.providers),
            dropped_relays: listed!(r.noisy_relays),
            signatures: r
                .signatures
                .into_iter()
                .map(|s| Signed { at: s.at, kind: s.kind, outcome: s.outcome, summary: s.summary })
                .collect(),
        }
    }

    /// Mark someone "not spam" (filters never collapse them), or take it back.
    pub async fn set_not_spam(&self, pubkey: String, on: bool) -> Result<(), MobileError> {
        let pk = key(&pubkey)?;
        if on {
            self.core.safelist(pk).await
        } else {
            self.core.unsafelist(pk).await
        }
        Ok(())
    }

    /// Use a relay again that was dropped for sending duplicates.
    /// The app is back on screen after a while away: its relay connections
    /// are made afresh, so what's shown catches up at once.
    pub async fn wake(&self) {
        self.core.wake().await;
    }

    /// The app has left the screen: disconnect from the relays until
    /// `wake`, so nothing is fetched for a screen nobody is looking at.
    pub async fn rest(&self) {
        self.core.rest().await;
    }

    /// The app left the screen (true) or is back on it (false): while
    /// away, connections that die are not remade until something asks.
    pub fn set_away(&self, away: bool) {
        self.core.set_away(away);
    }

    pub fn resting(&self) -> bool {
        self.core.resting()
    }

    /// Someone asked for what's new: any relay that isn't connected is
    /// tried again now. The connected ones are left alone.
    pub async fn nudge(&self) {
        self.core.nudge().await;
    }

    pub async fn forgive_relay(&self, url: String) {
        self.core.forgive_relay(&url).await;
    }

    pub async fn trustr(&self) -> Trustr {
        let s = self.core.trustr_status().await;
        Trustr {
            on: s.on,
            people: s.people as u64,
            at: s.at,
            stale: s.stale,
            working: s.working,
            step: s.step,
            error: s.error,
            waiting: s.waiting,
            auto: s.auto,
            every_days: s.every_days,
            next: s.next,
        }
    }

    /// Ask TrustR for a ranking (or a newer one). The app asks you before
    /// calling this: it signs a public request.
    pub async fn ask_trustr(&self) -> Result<(), MobileError> {
        self.core.ask_trustr().await.map_err(failed)
    }

    /// Refresh the ranking by itself every so many days (0: don't).
    pub async fn set_trustr_auto(&self, every_days: u32) -> Result<(), MobileError> {
        self.core.set_trustr_auto((every_days > 0).then_some(every_days)).await.map_err(failed)
    }

    /// Look again for the ranking of a request already sent.
    pub async fn check_trustr(&self) {
        self.core.check_trustr().await;
    }

    /// Call off the request under way; the ranking you have stays.
    pub async fn cancel_trustr(&self) -> Result<(), MobileError> {
        self.core.cancel_trustr().await.map_err(failed)
    }

    /// Turn TrustR off and forget its ranking here.
    pub async fn stop_trustr(&self) -> Result<(), MobileError> {
        self.core.stop_trustr().await.map_err(failed)
    }

    pub async fn set_trust_provider(&self, service: String, relay: String, add: bool) -> Result<(), MobileError> {
        self.core.set_trust_provider(&service, &relay, add).await.map(|_| ()).map_err(failed)
    }

    /// Trust providers the people you follow use.
    pub async fn friends_trust_providers(&self) -> Vec<FriendProvider> {
        let found = self.core.friends_trust_providers().await;
        let people: Vec<PublicKey> = found.iter().flat_map(|(_, u)| u.iter().copied()).collect();
        let who = nm_view::widgets::people(&self.core, &people).await;
        found
            .into_iter()
            .map(|(p, users)| FriendProvider {
                service: p.service,
                relay: p.relay,
                count: users.len() as u32,
                users: users
                    .iter()
                    .take(3)
                    .map(|u| match who.get(u) {
                        Some((name, _, _)) if !name.is_empty() => name.clone(),
                        _ => nm_view::rows::short_npub(u),
                    })
                    .collect(),
            })
            .collect()
    }

    /// Everything Nevermore is connected to, with what each relay says about
    /// itself (read once a day; `refresh` asks again).
    pub async fn connected_relays(&self, refresh: bool) -> Vec<RelayRow> {
        let core = self.core.clone();
        away(async move {
            let relays = core.relay_list().await;
            let urls: Vec<String> = relays.iter().map(|r| r.url.clone()).collect();
            let details = core.relay_info(&urls, refresh).await;
            Ok(relays
                .into_iter()
                .map(|r| {
                    let d = details.get(&r.url).cloned().unwrap_or_default();
                    RelayRow {
                        url: r.url,
                        status: r.status,
                        role: r.role.into(),
                        name: d.name,
                        description: d.description,
                        software: [d.software, d.version]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" "),
                        contact: d.contact,
                        auth_required: d.auth_required,
                        payment_required: d.payment_required,
                        restricted_writes: d.restricted_writes,
                        payments_url: d.payments_url,
                        posting_policy: d.posting_policy,
                        error: d.error,
                    }
                })
                .collect())
        })
        .await
        .unwrap_or_default()
    }

    pub async fn relay_sign_in(&self) -> RelaySignIn {
        let prefs = self.core.prefs().await;
        RelaySignIn { requests: self.core.relay_auth_requests(), allowed: prefs.auth_relays, policy: prefs.auth_policy }
    }

    /// Let a relay know who you are when it asks, or stop.
    pub async fn allow_relay_sign_in(&self, url: String, allow: bool) -> Result<(), MobileError> {
        self.core.set_relay_auth(&url, allow).await.map_err(failed)
    }

    /// "allowed" (only relays you allow), "mine" (also your own) or "any".
    pub async fn set_relay_sign_in_policy(&self, policy: String) -> Result<(), MobileError> {
        let mut prefs = self.core.prefs().await;
        prefs.auth_policy = nm_core::relay_auth::Policy::parse(&policy).as_str().to_string();
        self.core.set_prefs(prefs).await.map_err(failed)
    }

    pub fn proxy(&self) -> Proxy {
        let saved = self.core.network_settings();
        let running = self.core.network_running();
        Proxy {
            mode: mode_word(saved.mode).into(),
            address: saved.proxy,
            running: mode_word(running.mode).into(),
            running_address: running.proxy.clone(),
        }
    }

    /// Save the proxy; it's used the next time the app starts.
    pub async fn set_proxy(&self, mode: String, address: String) -> Result<Proxy, MobileError> {
        use nm_core::network::{NetworkSettings, ProxyMode};
        let mode = match mode.as_str() {
            "all" => ProxyMode::All,
            "onion" => ProxyMode::Onion,
            _ => ProxyMode::Off,
        };
        self.core
            .set_network_settings(NetworkSettings { mode, proxy: address.trim().to_string() })
            .await
            .map_err(failed)?;
        Ok(self.proxy())
    }

    /// Whether you say (on your profile) that you check key migrations.
    pub async fn verifies_migrations(&self) -> bool {
        self.core.verifies_migrations().await
    }

    pub async fn set_verifies_migrations(&self, on: bool) -> Result<(), MobileError> {
        self.core.set_verifies_migrations(on).await.map_err(failed)
    }

    /// Look up your old (compromised) key: what can be brought over, who to ask.
    pub async fn old_account(&self, old: String) -> Result<OldAccount, MobileError> {
        let old = key(&old)?;
        let a = self.core.old_account(&old).await.map_err(failed)?;
        Ok(OldAccount {
            pubkey: a.pubkey,
            name: a.name,
            claimed: a.claim.is_some(),
            profile_to_copy: !a.profile.is_empty(),
            to_follow: a.to_follow as u32,
            friends: a
                .friends
                .into_iter()
                .map(|f| OldFriend {
                    asked: a.asked.contains(&f.pubkey),
                    pubkey: f.pubkey,
                    name: f.name,
                    verifies: f.verifies,
                })
                .collect(),
        })
    }

    /// Post your claim: a note from this key saying the old one isn't you now.
    pub async fn claim_migration(&self, old: String, text: String) -> Result<(), MobileError> {
        let old = key(&old)?;
        if text.trim().is_empty() {
            return Err(MobileError::Failed("Write what happened first.".into()));
        }
        self.core.claim_migration(&old, &text, None).await.map(|_| ()).map_err(failed)
    }

    /// Ask people who know you to vouch for your claim.
    pub async fn ask_to_vouch(&self, old: String, friends: Vec<String>) -> Result<(), MobileError> {
        let old = key(&old)?;
        let friends: Vec<PublicKey> = friends.iter().filter_map(|k| PublicKey::from_hex(k).ok()).collect();
        self.core.request_vouches(&old, &friends).await.map(|_| ()).map_err(failed)
    }

    /// Fill in the profile fields your new key doesn't have from the old one.
    pub async fn copy_old_profile(&self, old: String) -> Result<(), MobileError> {
        let old = key(&old)?;
        self.core.copy_old_profile(&old).await.map(|_| ()).map_err(failed)
    }

    /// Follow everyone your old key followed. Returns how many were added.
    pub async fn adopt_follows(&self, old: String) -> Result<u32, MobileError> {
        let old = key(&old)?;
        let mut total = 0;
        let mut before = usize::MAX;
        loop {
            let (added, left) = self.core.adopt_follows(&old).await.map_err(failed)?;
            total += added;
            // Done, or no progress (never loop on a list that won't grow).
            if added == 0 || left == 0 || left >= before {
                break;
            }
            before = left;
            // Gently: relays reject bursts of big contact lists.
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
        Ok(total as u32)
    }
}
