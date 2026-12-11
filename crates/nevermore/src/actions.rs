//! `Actions`: posting, replying, reacting and reposting from QML, plus the
//! posting preferences. Progress (mining) and results come back as
//! properties and a `notice` the UI shows briefly.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        /// True while a post is being mined, signed or sent.
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        /// "Mining proof of work… 1.2M hashes", "Waiting for your signer…"
        #[qproperty(QString, progress, READ, NOTIFY = changed)]
        /// The last result, e.g. "Posted to 4 relays". Cleared by the UI.
        #[qproperty(QString, notice, READ, NOTIFY = changed)]
        #[qproperty(bool, client_tag, cxx_name = "clientTag", READ, NOTIFY = prefs_changed)]
        #[qproperty(i32, pow_bits, cxx_name = "powBits", READ, NOTIFY = prefs_changed)]
        /// Notifications only from people in your network.
        #[qproperty(bool, network_notifications, cxx_name = "networkNotifications", READ, NOTIFY = prefs_changed)]
        /// Measured hashes per second on this machine (0 until measured).
        #[qproperty(f64, hash_rate, cxx_name = "hashRate", READ, NOTIFY = prefs_changed)]
        /// People matching the last searchPeople(): [{pubkey, name, nip05}].
        #[qproperty(QString, people_json, cxx_name = "peopleJson", READ, NOTIFY = prefs_changed)]
        /// Your mutes as JSON: [{kind, value, label, private}] (refreshMutes()).
        #[qproperty(QString, mutes_json, cxx_name = "mutesJson", READ, NOTIFY = prefs_changed)]
        type Actions = super::ActionsRust;

        #[qsignal]
        fn changed(self: Pin<&mut Actions>);
        #[qsignal]
        #[cxx_name = "prefsChanged"]
        fn prefs_changed(self: Pin<&mut Actions>);
        /// A post finished (successfully or not); `ok` says which.
        #[qsignal]
        fn finished(self: Pin<&mut Actions>, ok: bool);

        /// Post a note. `pow`: -1 = my default, 0 = off, n = n bits.
        #[qinvokable]
        fn post(self: Pin<&mut Actions>, text: &QString, pow: i32);
        /// Reply to the event with this hex id.
        #[qinvokable]
        fn reply(self: Pin<&mut Actions>, parent_id: &QString, text: &QString, pow: i32);
        #[qinvokable]
        fn like(self: Pin<&mut Actions>, event_id: &QString);
        #[qinvokable]
        fn repost(self: Pin<&mut Actions>, event_id: &QString);
        /// Stop mining the current post.
        #[qinvokable]
        fn cancel(self: Pin<&mut Actions>);
        /// Mute: kind "person" (hex), "thread" (event hex), "word", "hashtag".
        /// `secret` keeps it in the encrypted part so only you can see it.
        #[qinvokable]
        fn mute(self: Pin<&mut Actions>, kind: &QString, value: &QString, secret: bool);
        #[qinvokable]
        fn unmute(self: Pin<&mut Actions>, kind: &QString, value: &QString);
        #[qinvokable]
        #[cxx_name = "searchPeople"]
        fn search_people(self: Pin<&mut Actions>, text: &QString);
        #[qinvokable]
        #[cxx_name = "refreshMutes"]
        fn refresh_mutes(self: Pin<&mut Actions>);
        /// Report a person (and optionally a note): kind is a NIP-56 type.
        #[qinvokable]
        fn report(self: Pin<&mut Actions>, pubkey_hex: &QString, event_hex: &QString, kind: &QString, reason: &QString);
        /// From your new key: post a claim that `old` (npub or hex) was your
        /// compromised key. Friends can then vouch for it.
        #[qinvokable]
        #[cxx_name = "claimMigration"]
        fn claim_migration(self: Pin<&mut Actions>, old: &QString, text: &QString);
        /// Mark an author as not spam: their notes stop being collapsed.
        #[qinvokable]
        #[cxx_name = "notSpam"]
        fn not_spam(self: Pin<&mut Actions>, pubkey_hex: &QString);
        /// Show a notice (used by the UI for warnings).
        #[qinvokable]
        fn notify(self: Pin<&mut Actions>, text: &QString);
        #[qinvokable]
        #[cxx_name = "clearNotice"]
        fn clear_notice(self: Pin<&mut Actions>);
        #[qinvokable]
        #[cxx_name = "setClientTag"]
        fn set_client_tag_pref(self: Pin<&mut Actions>, on: bool);
        #[qinvokable]
        #[cxx_name = "setNetworkNotifications"]
        fn set_network_notifications(self: Pin<&mut Actions>, on: bool);
        #[qinvokable]
        #[cxx_name = "setPowBits"]
        fn set_pow_bits_pref(self: Pin<&mut Actions>, bits: i32);
        /// "about 2 s" for `bits` at the measured rate.
        #[qinvokable]
        #[cxx_name = "powEstimate"]
        fn pow_estimate(self: &Actions, bits: i32) -> QString;
    }

    impl cxx_qt::Threading for Actions {}
    impl cxx_qt::Initialize for Actions {}
}

use core::pin::Pin;
use std::future::Future;
use std::sync::Arc;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::nostr_sdk::prelude::EventId;
use nm_core::pow::{self, MiningJob};
use nm_core::{Core, CoreError, PowChoice, Published};

use crate::app;

#[derive(Default)]
pub struct ActionsRust {
    busy: bool,
    progress: QString,
    notice: QString,
    client_tag: bool,
    pow_bits: i32,
    network_notifications: bool,
    hash_rate: f64,
    mutes_json: QString,
    people_json: QString,
    job: Option<MiningJob>,
}

fn pow_choice(pow: i32) -> PowChoice {
    match pow {
        p if p < 0 => PowChoice::Default,
        0 => PowChoice::Off,
        p => PowChoice::Bits(p.min(32) as u8),
    }
}

fn result_text(r: &Result<Published, CoreError>, verb: &str) -> String {
    match r {
        Ok(p) if p.accepted_by == 0 => format!("{verb}, but no relay accepted it yet. It's saved and will be retried."),
        Ok(p) if p.accepted_by == 1 => format!("{verb} to 1 relay"),
        Ok(p) => format!("{verb} to {} relays", p.accepted_by),
        Err(CoreError::Cancelled) => "Cancelled".into(),
        Err(e) => e.to_string(),
    }
}

fn human_hashes(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{:.0}k", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

impl qobject::Actions {
    fn set_state(mut self: Pin<&mut Self>, busy: bool, progress: &str, notice: Option<&str>) {
        {
            let mut r = self.as_mut().rust_mut();
            r.busy = busy;
            r.progress = QString::from(progress);
            if let Some(n) = notice {
                r.notice = QString::from(n);
            }
        }
        self.changed();
    }

    /// Run a publishing task with progress updates while it mines and signs.
    fn run<F, Fut>(mut self: Pin<&mut Self>, verb: &'static str, mining: bool, task: F)
    where
        F: FnOnce(Arc<Core>, MiningJob) -> Fut + Send + 'static,
        Fut: Future<Output = Result<Published, CoreError>> + Send + 'static,
    {
        if self.busy {
            return;
        }
        let Some(core) = app::core() else { return };
        let job = MiningJob::new();
        self.as_mut().rust_mut().job = Some(job.clone());
        let first = if mining { "Preparing…" } else { "Waiting for your signer…" };
        self.as_mut().set_state(true, first, None);

        // Mining progress ticker.
        let qt = self.qt_thread();
        let ticker_job = job.clone();
        let ticker = app::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                let n = ticker_job.hashes();
                if n == 0 {
                    continue;
                }
                let text = format!("Mining proof of work… {} hashes", human_hashes(n));
                if qt.queue(move |this| this.set_state(true, &text, None)).is_err() {
                    break;
                }
            }
        });

        let qt = self.qt_thread();
        app::spawn(async move {
            let result = task(core, job).await;
            ticker.abort();
            let ok = result.is_ok();
            let text = result_text(&result, verb);
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().job = None;
                this.as_mut().set_state(false, "", Some(&text));
                this.finished(ok);
            });
        });
    }

    pub fn post(self: Pin<&mut Self>, text: &QString, pow: i32) {
        let text = text.to_string();
        if text.trim().is_empty() {
            return;
        }
        let choice = pow_choice(pow);
        self.run("Posted", pow != 0, move |core, job| async move { core.post_note(&text, choice, job).await });
    }

    pub fn reply(self: Pin<&mut Self>, parent_id: &QString, text: &QString, pow: i32) {
        let text = text.to_string();
        let Ok(parent) = EventId::from_hex(&parent_id.to_string()) else { return };
        if text.trim().is_empty() {
            return;
        }
        let choice = pow_choice(pow);
        self.run("Replied", pow != 0, move |core, job| async move { core.reply(&parent, &text, choice, job).await });
    }

    pub fn like(self: Pin<&mut Self>, event_id: &QString) {
        let Ok(id) = EventId::from_hex(&event_id.to_string()) else { return };
        self.run("Liked", false, move |core, _| async move { core.react(&id, "+").await });
    }

    pub fn repost(self: Pin<&mut Self>, event_id: &QString) {
        let Ok(id) = EventId::from_hex(&event_id.to_string()) else { return };
        self.run("Reposted", false, move |core, _| async move { core.repost(&id).await });
    }

    pub fn cancel(self: Pin<&mut Self>) {
        if let Some(job) = &self.job {
            job.cancel();
        }
    }

    pub fn mute(self: Pin<&mut Self>, kind: &QString, value: &QString, secret: bool) {
        self.change_mute(kind.to_string(), value.to_string(), true, secret);
    }

    pub fn unmute(self: Pin<&mut Self>, kind: &QString, value: &QString) {
        self.change_mute(kind.to_string(), value.to_string(), false, false);
    }

    fn change_mute(mut self: Pin<&mut Self>, kind: String, value: String, mute: bool, private: bool) {
        use nm_core::MuteItem;
        use nm_core::nostr_sdk::prelude::{EventId, PublicKey};
        let item = match kind.as_str() {
            "person" => PublicKey::from_hex(&value).ok().map(MuteItem::Person),
            "thread" => EventId::from_hex(&value).ok().map(MuteItem::Thread),
            "word" if !value.trim().is_empty() => Some(MuteItem::Word(value.trim().to_lowercase())),
            "hashtag" if !value.trim().is_empty() => {
                Some(MuteItem::Hashtag(value.trim().trim_start_matches('#').to_lowercase()))
            }
            _ => None,
        };
        let Some(item) = item else {
            self.as_mut().rust_mut().notice = QString::from("Nothing to mute there.");
            return self.changed();
        };
        let verb = if mute { "Muted" } else { "Unmuted" };
        self.as_mut().run(verb, false, move |core, _| async move { core.set_muted(item, mute, private).await });
    }

    pub fn search_people(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let found = if text.trim().len() < 2 { Vec::new() } else { core.search_people(&text, 8).await };
            let list: Vec<serde_json::Value> = found
                .iter()
                .map(|e| {
                    let meta = nm_core::nostr_sdk::prelude::Metadata::from_json(&e.content).unwrap_or_default();
                    serde_json::json!({
                        "pubkey": e.pubkey.to_hex(),
                        "name": nm_core::display_name(e).unwrap_or_else(|| crate::rows::short_npub(&e.pubkey)),
                        "nip05": meta.nip05.unwrap_or_default(),
                    })
                })
                .collect();
            let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().people_json = QString::from(json.as_str());
                this.prefs_changed();
            });
        });
    }

    pub fn refresh_mutes(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            use nm_core::MuteItem;
            let mutes = core.mutes().await;
            let people: Vec<_> = mutes.people.iter().copied().collect();
            let profiles = core.profiles(&people).await;
            let mut items: Vec<serde_json::Value> = mutes
                .all()
                .into_iter()
                .map(|(item, private)| {
                    let (kind, value, label) = match &item {
                        MuteItem::Person(pk) => (
                            "person",
                            pk.to_hex(),
                            profiles
                                .iter()
                                .find(|p| p.pubkey == *pk)
                                .and_then(nm_core::display_name)
                                .unwrap_or_else(|| crate::rows::short_npub(pk)),
                        ),
                        MuteItem::Thread(id) => ("thread", id.to_hex(), format!("Thread {}…", &id.to_hex()[..10])),
                        MuteItem::Word(w) => ("word", w.clone(), format!("\"{w}\"")),
                        MuteItem::Hashtag(h) => ("hashtag", h.clone(), format!("#{h}")),
                    };
                    serde_json::json!({ "kind": kind, "value": value, "label": label, "private": private })
                })
                .collect();
            items.sort_by(|a, b| {
                a["kind"].as_str().cmp(&b["kind"].as_str()).then(a["label"].as_str().cmp(&b["label"].as_str()))
            });
            let json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().mutes_json = QString::from(json.as_str());
                this.prefs_changed();
            });
        });
    }

    pub fn report(self: Pin<&mut Self>, pubkey_hex: &QString, event_hex: &QString, kind: &QString, reason: &QString) {
        use nm_core::ReportKind;
        use nm_core::nostr_sdk::prelude::{EventId, PublicKey};
        let Ok(who) = PublicKey::from_hex(&pubkey_hex.to_string()) else { return };
        let event = EventId::from_hex(&event_hex.to_string()).ok();
        let Some(kind) = ReportKind::parse(&kind.to_string()) else { return };
        let reason = reason.to_string();
        self.run("Reported", false, move |core, _| async move { core.report(&who, event, kind, &reason).await });
    }

    pub fn claim_migration(mut self: Pin<&mut Self>, old: &QString, text: &QString) {
        use nm_core::nostr_sdk::prelude::{FromBech32, PublicKey};
        let raw = old.to_string();
        let raw = raw.trim().trim_start_matches("nostr:");
        let Ok(old) = PublicKey::from_bech32(raw).or_else(|_| PublicKey::from_hex(raw)) else {
            self.as_mut().rust_mut().notice = QString::from("That isn't an npub or public key.");
            return self.changed();
        };
        let text = text.to_string();
        self.run(
            "Posted your claim",
            false,
            move |core, _| async move { core.claim_migration(&old, &text, None).await },
        );
    }

    pub fn not_spam(self: Pin<&mut Self>, pubkey_hex: &QString) {
        let Ok(pk) = nm_core::nostr_sdk::prelude::PublicKey::from_hex(&pubkey_hex.to_string()) else { return };
        let Some(core) = app::core() else { return };
        app::spawn(async move { core.safelist(pk).await });
    }

    pub fn notify(mut self: Pin<&mut Self>, text: &QString) {
        self.as_mut().rust_mut().notice = text.clone();
        self.changed();
    }

    pub fn clear_notice(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().notice = QString::default();
        self.changed();
    }

    fn save_prefs(self: Pin<&mut Self>, client_tag: bool, pow_bits: i32) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.client_tag = client_tag;
            prefs.pow_bits = pow_bits.clamp(0, 32) as u8;
            let result = core.set_prefs(prefs.clone()).await;
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.client_tag = prefs.client_tag;
                    r.pow_bits = prefs.pow_bits as i32;
                    if let Err(e) = result {
                        r.notice = QString::from(e.to_string().as_str());
                    }
                }
                this.as_mut().prefs_changed();
                this.changed();
            });
        });
    }

    pub fn set_network_notifications(self: Pin<&mut Self>, on: bool) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.notifications_network_only = on;
            let result = core.set_prefs(prefs).await;
            let _ = qt.queue(move |mut this| {
                if result.is_ok() {
                    this.as_mut().rust_mut().network_notifications = on;
                }
                this.prefs_changed();
            });
        });
    }

    pub fn set_client_tag_pref(self: Pin<&mut Self>, on: bool) {
        let bits = self.pow_bits;
        self.save_prefs(on, bits);
    }

    pub fn set_pow_bits_pref(self: Pin<&mut Self>, bits: i32) {
        let tag = self.client_tag;
        self.save_prefs(tag, bits);
    }

    pub fn pow_estimate(&self, bits: i32) -> QString {
        if bits <= 0 {
            return QString::from("off");
        }
        if self.hash_rate <= 0.0 {
            return QString::from("measuring…");
        }
        let s = pow::estimate_seconds(bits.min(32) as u8, self.hash_rate);
        let text = match s {
            s if s < 1.0 => "under a second".to_string(),
            s if s < 90.0 => format!("about {:.0} s", s),
            s if s < 5400.0 => format!("about {:.0} min", s / 60.0),
            s => format!("about {:.1} h", s / 3600.0),
        };
        QString::from(text.as_str())
    }
}

impl cxx_qt::Initialize for qobject::Actions {
    fn initialize(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let prefs = core.prefs().await;
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.client_tag = prefs.client_tag;
                    r.pow_bits = prefs.pow_bits as i32;
                    r.network_notifications = prefs.notifications_network_only;
                }
                this.prefs_changed();
            });
            // Measure mining speed once, in the background, for time estimates.
            let rate = tokio::task::spawn_blocking(|| pow::measure_rate(400)).await.unwrap_or(0.0);
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().hash_rate = rate;
                this.prefs_changed();
            });
        });
    }
}
