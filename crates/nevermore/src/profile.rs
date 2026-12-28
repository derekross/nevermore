//! `Nav` resolves links to columns; `Profile` backs a profile header.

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
        type Nav = super::NavRust;

        /// `nostr:`, njump, bech32 or `hashtag:` link → a column spec:
        /// "profile:<hex>", "thread:<hex>", "hashtag:<tag>", "secret" (a
        /// secret key was shared; never used), or "" if not understood.
        #[qinvokable]
        fn resolve(self: &Nav, link: &QString) -> QString;

        /// A link is being opened: look for its note on the relays it names too.
        #[qinvokable]
        fn fetch(self: &Nav, link: &QString);

        /// `nostr:` link for a hex id: kind "npub" (person).
        #[qinvokable]
        fn link(self: &Nav, kind: &QString, hex: &QString) -> QString;
        /// `nostr:nevent…` for quoting or copying a note (with its author, so
        /// clients can find it and tag them).
        #[qinvokable]
        #[cxx_name = "quoteLink"]
        fn quote_link(self: &Nav, id: &QString, author: &QString) -> QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, pubkey, READ, NOTIFY = changed)]
        #[qproperty(QString, npub, READ, NOTIFY = changed)]
        #[qproperty(QString, name, READ, NOTIFY = changed)]
        #[qproperty(QString, about, READ, NOTIFY = changed)]
        #[qproperty(QString, picture, READ, NOTIFY = changed)]
        /// Banner image (kind 0 `banner`), or empty.
        #[qproperty(QString, banner, READ, NOTIFY = changed)]
        /// Ditto avatar shape (an emoji), or empty for the default.
        #[qproperty(QString, shape, READ, NOTIFY = changed)]
        /// Their Ditto profile theme (kind 16767) as JSON, or empty.
        #[qproperty(QString, theme_json, cxx_name = "themeJson", READ, NOTIFY = changed)]
        /// Their verified badges (NIP-58) as JSON: [{name, description, image}].
        #[qproperty(QString, badges_json, cxx_name = "badgesJson", READ, NOTIFY = changed)]
        #[qproperty(QString, nip05, READ, NOTIFY = changed)]
        #[qproperty(QString, website, READ, NOTIFY = changed)]
        #[qproperty(bool, followed, READ, NOTIFY = changed)]
        /// Their picture and banner load without asking (you follow them, or
        /// they're in your network and you chose to load from it).
        #[qproperty(bool, loads_media, cxx_name = "loadsMedia", READ, NOTIFY = changed)]
        #[qproperty(bool, is_me, cxx_name = "isMe", READ, NOTIFY = changed)]
        /// Editable fields as JSON (your own profile), for the editor.
        #[qproperty(QString, fields_json, cxx_name = "fieldsJson", READ, NOTIFY = changed)]
        /// You muted this person.
        #[qproperty(bool, muted, READ, NOTIFY = changed)]
        /// Where they sit in your web of trust, in a few words ("" for you).
        #[qproperty(QString, trust_chip, cxx_name = "trustChip", READ, NOTIFY = changed)]
        /// The chip is a warning (people you follow muted or reported them).
        #[qproperty(bool, trust_warn, cxx_name = "trustWarn", READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        /// Attestation status: "", "migrated", "compromised", "migratedFrom", "disputed".
        #[qproperty(QString, attest, READ, NOTIFY = changed)]
        /// People in your network who vouched.
        #[qproperty(i32, attest_count, cxx_name = "attestCount", READ, NOTIFY = changed)]
        /// The other key (new key for "migrated", old key for "migratedFrom"), hex.
        #[qproperty(QString, attest_other, cxx_name = "attestOther", READ, NOTIFY = changed)]
        #[qproperty(QString, attest_other_name, cxx_name = "attestOtherName", READ, NOTIFY = changed)]
        /// Names of in-network vouchers, comma separated (first few).
        #[qproperty(QString, attest_names, cxx_name = "attestNames", READ, NOTIFY = changed)]
        #[qproperty(QString, attest_since, cxx_name = "attestSince", READ, NOTIFY = changed)]
        /// The migration claim note (hex id), when this computer has it.
        #[qproperty(QString, attest_claim, cxx_name = "attestClaim", READ, NOTIFY = changed)]
        /// My own attestation on this migration: "", "valid", "revoked",
        /// "invalid", or "self" (it's my own key change).
        #[qproperty(QString, my_vouch, cxx_name = "myVouch", READ, NOTIFY = changed)]
        /// Tabs to show: [{key, label}] (optional ones only if they have content).
        #[qproperty(QString, tabs_json, cxx_name = "tabsJson", READ, NOTIFY = changed)]
        /// Following/Followers rows: [{pubkey, name, picture, nip05, you_follow, follows_you, rank}].
        #[qproperty(QString, people_json, cxx_name = "peopleJson", READ, NOTIFY = people_changed)]
        /// Followers were capped (there are more).
        #[qproperty(bool, people_capped, cxx_name = "peopleCapped", READ, NOTIFY = people_changed)]
        #[qproperty(bool, people_loading, cxx_name = "peopleLoading", READ, NOTIFY = people_changed)]
        /// The About tab as JSON (see nm_core::profile_tabs::About), empty until loaded.
        #[qproperty(QString, about_json, cxx_name = "aboutJson", READ, NOTIFY = people_changed)]
        type Profile = super::ProfileRust;

        #[qsignal]
        fn changed(self: Pin<&mut Profile>);
        #[qsignal]
        #[cxx_name = "peopleChanged"]
        fn people_changed(self: Pin<&mut Profile>);

        /// Load "following" or "followers" into peopleJson.
        #[qinvokable]
        #[cxx_name = "loadPeople"]
        fn load_people(self: Pin<&mut Profile>, which: &QString);
        /// Load the About tab into aboutJson.
        #[qinvokable]
        #[cxx_name = "loadAbout"]
        fn load_about(self: Pin<&mut Profile>);

        /// Load a profile by hex pubkey and keep it up to date.
        #[qinvokable]
        fn load(self: Pin<&mut Profile>, pubkey_hex: &QString);

        /// Save edits to your own profile: JSON object of fields.
        #[qinvokable]
        fn save(self: Pin<&mut Profile>, fields_json: &QString);

        #[qinvokable]
        #[cxx_name = "toggleFollow"]
        fn toggle_follow(self: Pin<&mut Profile>);
        /// For a key vouched as moved: follow the new key and unfollow this
        /// one, in one change to your follow list.
        #[qinvokable]
        #[cxx_name = "switchFollow"]
        fn switch_follow(self: Pin<&mut Profile>);

        /// Attest to this migration: "valid" (vouch), "revoked", or "invalid"
        /// (the claim is false). `note` says how you checked.
        #[qinvokable]
        #[cxx_name = "attestMigration"]
        fn attest_migration(self: Pin<&mut Profile>, state: &QString, note: &QString);
    }

    impl cxx_qt::Threading for Profile {}
}

use core::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::nostr_sdk::prelude::*;
use nm_core::{CoreEvent, LinkTarget, resolve_link};
use tokio::sync::broadcast::error::RecvError;

use crate::app;

#[derive(Default)]
pub struct NavRust;

impl qobject::Nav {
    pub fn resolve(&self, link: &QString) -> QString {
        let link = link.to_string();
        if link.starts_with("search:") {
            return QString::from(link.as_str());
        }
        if let Some(tag) = link.strip_prefix("hashtag:") {
            return QString::from(format!("hashtag:{}", tag.to_lowercase()).as_str());
        }
        let spec = match resolve_link(&link) {
            Some(LinkTarget::Profile { pubkey, .. }) => format!("profile:{}", pubkey.to_hex()),
            Some(LinkTarget::Event { id, .. }) => format!("thread:{}", id.to_hex()),
            Some(LinkTarget::SecretKey) => "secret".into(),
            Some(LinkTarget::Address(c)) if c.kind == Kind::LongFormTextNote => {
                format!("article:{}", nm_core::articles::ArticleRef::Address(c).spec())
            }
            // Live streams and audio rooms open in the live view.
            Some(LinkTarget::Address(c)) if matches!(c.kind.as_u16(), 30311 | 30312) => format!("live:{c}"),
            // Nothing in the app shows these yet; the caller says so.
            Some(LinkTarget::Address(_)) => "unsupported".into(),
            None => String::new(),
        };
        QString::from(spec.as_str())
    }
}

impl qobject::Nav {
    pub fn fetch(&self, link: &QString) {
        let Some(core) = app::core() else { return };
        let link = link.to_string();
        app::spawn(async move { core.fetch_link(&link).await });
    }

    pub fn quote_link(&self, id: &QString, author: &QString) -> QString {
        let Ok(id) = EventId::from_hex(&id.to_string()) else { return QString::default() };
        let mut ev = Nip19Event::new(id);
        if let Ok(pk) = PublicKey::from_hex(&author.to_string()) {
            ev = ev.author(pk);
        }
        QString::from(ev.to_bech32().map(|b| format!("nostr:{b}")).unwrap_or_default().as_str())
    }

    pub fn link(&self, kind: &QString, hex: &QString) -> QString {
        let hex = hex.to_string();
        let bech = match kind.to_string().as_str() {
            "npub" => PublicKey::from_hex(&hex).ok().and_then(|pk| pk.to_bech32().ok()),
            _ => None,
        };
        QString::from(bech.map(|b| format!("nostr:{b}")).unwrap_or_default().as_str())
    }
}

#[derive(Default)]
pub struct ProfileRust {
    pubkey: QString,
    npub: QString,
    name: QString,
    about: QString,
    picture: QString,
    banner: QString,
    shape: QString,
    theme_json: QString,
    badges_json: QString,
    nip05: QString,
    website: QString,
    followed: bool,
    loads_media: bool,
    is_me: bool,
    muted: bool,
    fields_json: QString,
    trust_chip: QString,
    trust_warn: bool,
    busy: bool,
    attest: QString,
    attest_count: i32,
    attest_other: QString,
    attest_other_name: QString,
    attest_names: QString,
    attest_since: QString,
    attest_claim: QString,
    my_vouch: QString,
    tabs_json: QString,
    people_json: QString,
    people_capped: bool,
    people_loading: bool,
    about_json: QString,
    task: Option<tokio::task::AbortHandle>,
}

fn tabs_json(tabs: &[String]) -> String {
    let v: Vec<serde_json::Value> =
        tabs.iter().map(|t| serde_json::json!({ "key": t, "label": nm_core::profile_tabs::label(t) })).collect();
    serde_json::to_string(&v).unwrap_or_default()
}

/// Only http(s) URLs reach QML image sources and links.
fn web_url(s: Option<String>) -> String {
    s.filter(|u| u.starts_with("https://") || u.starts_with("http://")).unwrap_or_default()
}

impl qobject::Profile {
    pub fn load_people(mut self: Pin<&mut Self>, which: &QString) {
        let Ok(pk) = PublicKey::from_hex(&self.pubkey.to_string()) else { return };
        let Some(core) = app::core() else { return };
        let followers = which.to_string() == "followers";
        {
            let mut r = self.as_mut().rust_mut();
            r.people_loading = true;
            r.people_json = QString::default();
            r.people_capped = false;
        }
        self.as_mut().people_changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            // Twice: names of people whose profiles were just fetched fill in.
            for pass in 0..2 {
                if pass == 1 {
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                }
                let (rows, capped) = if followers {
                    core.profile_followers(&pk).await
                } else {
                    (core.profile_following(&pk).await, false)
                };
                let json = serde_json::to_string(&rows).unwrap_or_default();
                let alive = qt.queue(move |mut this| {
                    if this.pubkey.to_string() != pk.to_hex() || (pass == 1 && this.people_json.to_string() == json) {
                        return;
                    }
                    {
                        let mut r = this.as_mut().rust_mut();
                        r.people_loading = false;
                        r.people_json = QString::from(&json);
                        r.people_capped = capped;
                    }
                    this.people_changed();
                });
                if alive.is_err() {
                    break;
                }
            }
        });
    }

    pub fn load_about(self: Pin<&mut Self>) {
        let Ok(pk) = PublicKey::from_hex(&self.pubkey.to_string()) else { return };
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let send = |about: nm_core::profile_tabs::About, badges: Option<serde_json::Value>, loading: bool| {
                let mut v = serde_json::to_value(&about).unwrap_or_default();
                if let Some(b) = badges {
                    v["badges"] = b;
                }
                v["loading"] = serde_json::Value::Bool(loading);
                let json = v.to_string();
                let _ = qt.queue(move |mut this| {
                    if this.pubkey.to_string() == pk.to_hex() {
                        this.as_mut().rust_mut().about_json = QString::from(&json);
                        this.people_changed();
                    }
                });
            };
            // What's stored, right away; then relays and badges, together.
            send(core.profile_about(&pk, false).await, None, true);
            let (about, badges) = tokio::join!(core.profile_about(&pk, true), core.profile_badges(&pk));
            send(about, Some(serde_json::to_value(&badges).unwrap_or_default()), false);
        });
    }

    fn apply(mut self: Pin<&mut Self>, profile: Option<Event>, followed: Option<bool>, is_me: bool) {
        {
            let mut r = self.as_mut().rust_mut();
            if let Some(p) = profile {
                let raw: serde_json::Value = serde_json::from_str(&p.content).unwrap_or_default();
                let fields: serde_json::Map<String, serde_json::Value> = nm_core::PROFILE_FIELDS
                    .iter()
                    .map(|k| (k.to_string(), raw.get(*k).cloned().unwrap_or(serde_json::Value::String(String::new()))))
                    .collect();
                r.fields_json = QString::from(serde_json::Value::Object(fields).to_string().as_str());
                let meta = Metadata::from_json(&p.content).unwrap_or_default();
                let name = nm_core::display_name(&p).unwrap_or_default();
                r.name = QString::from(name.as_str());
                let about: String = meta.about.unwrap_or_default().chars().take(2000).collect();
                r.about = QString::from(about.as_str());
                r.picture = QString::from(web_url(meta.picture).as_str());
                r.banner = QString::from(web_url(meta.banner).as_str());
                r.shape = QString::from(nm_core::avatar_shape(&p).unwrap_or_default().as_str());
                r.website = QString::from(web_url(meta.website).as_str());
                r.nip05 = QString::from(meta.nip05.unwrap_or_default().chars().take(100).collect::<String>().as_str());
            }
            if let Some(f) = followed {
                r.followed = f;
            }
            r.is_me = is_me;
        }
        self.changed();
    }

    fn apply_attestation(mut self: Pin<&mut Self>, a: AttestView) {
        {
            let mut r = self.as_mut().rust_mut();
            r.attest = QString::from(a.kind);
            r.attest_count = a.count;
            r.attest_other = QString::from(a.other.as_str());
            r.attest_other_name = QString::from(a.other_name.as_str());
            r.attest_names = QString::from(a.names.as_str());
            r.attest_since = QString::from(a.since.as_str());
            r.attest_claim = QString::from(a.claim.as_str());
            r.my_vouch = QString::from(a.mine);
        }
        self.changed();
    }

    pub fn load(mut self: Pin<&mut Self>, pubkey_hex: &QString) {
        let Ok(pk) = PublicKey::from_hex(&pubkey_hex.to_string()) else { return };
        let Some(core) = app::core() else { return };
        if let Some(old) = self.as_mut().rust_mut().task.take() {
            old.abort();
        }
        {
            let mut r = self.as_mut().rust_mut();
            r.pubkey = QString::from(pk.to_hex().as_str());
            r.npub = QString::from(pk.to_bech32().unwrap_or_default().as_str());
            r.name = QString::default();
            r.about = QString::default();
            r.picture = QString::default();
            r.banner = QString::default();
            r.shape = QString::default();
            r.theme_json = QString::default();
            r.badges_json = QString::default();
            r.people_json = QString::default();
            r.about_json = QString::default();
            // The always-on tabs straight away; optional ones once looked up.
            let basic: Vec<String> = nm_core::profile_tabs::TABS
                .iter()
                .filter(|(_, _, optional)| !optional)
                .map(|(k, _, _)| k.to_string())
                .collect();
            r.tabs_json = QString::from(&tabs_json(&basic));
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        {
            let (core, qt) = (core.clone(), qt.clone());
            app::spawn(async move {
                core.prefetch_profile(pk);
                let tabs = core.profile_tabs(&pk).await;
                let _ = qt.queue(move |mut this| {
                    if this.pubkey.to_string() == pk.to_hex() {
                        this.as_mut().rust_mut().tabs_json = QString::from(&tabs_json(&tabs));
                        this.changed();
                    }
                });
            });
        }
        let handle = app::spawn(async move {
            let mut events = core.subscribe();
            let me = core.account().await;
            let followed = match me {
                Some(me) => core.follows(&me).await.contains(&pk),
                None => false,
            };
            let profile = core.profiles(&[pk]).await.into_iter().next();
            let is_me = me == Some(pk);
            let muted = core.mutes().await.people.contains(&pk);
            let theme = theme_json(core.profile_theme(&pk).await);
            let (chip, warn) = trust_chip(core.trust_card(&pk).await);
            let loads_media = core.loads_media(&pk).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().loads_media = loads_media;
                this.as_mut().rust_mut().muted = muted;
                this.as_mut().rust_mut().trust_chip = QString::from(&chip);
                this.as_mut().rust_mut().trust_warn = warn;
                this.as_mut().rust_mut().theme_json = QString::from(theme.as_str());
            });
            if qt.queue(move |this| this.apply(profile, Some(followed), is_me)).is_err() {
                return;
            }
            // Badges load in the background (they need several fetches).
            {
                let (core, qt) = (core.clone(), qt.clone());
                tokio::spawn(async move {
                    let badges = core.profile_badges(&pk).await;
                    let json = serde_json::to_string(&badges).unwrap_or_default();
                    let _ = qt.queue(move |mut this| {
                        if this.pubkey.to_string() == pk.to_hex() {
                            this.as_mut().rust_mut().badges_json = QString::from(json.as_str());
                            this.changed();
                        }
                    });
                });
            }
            // Compromised / migrated? Fetches claims and vouches; can take a moment.
            let view = attest_view(&core, &pk).await;
            if qt.queue(move |this| this.apply_attestation(view)).is_err() {
                return;
            }
            loop {
                match events.recv().await {
                    Ok(CoreEvent::Stored(batch)) => {
                        if batch.iter().any(|e| e.pubkey == pk && e.kind.as_u16() == nm_core::KIND_ACTIVE_THEME) {
                            let theme = theme_json(core.profile_theme(&pk).await);
                            let _ = qt.queue(move |mut this| {
                                this.as_mut().rust_mut().theme_json = QString::from(theme.as_str());
                                this.changed();
                            });
                        }
                        let newest = batch
                            .into_iter()
                            .filter(|e| e.kind == Kind::Metadata && e.pubkey == pk)
                            .max_by_key(|e| e.created_at);
                        let mine = me.is_some();
                        if let Some(p) = newest
                            && qt.queue(move |this| this.apply(Some(p), None, is_me && mine)).is_err()
                        {
                            break;
                        }
                    }
                    Ok(CoreEvent::TrustUpdated) => {
                        let muted = core.mutes().await.people.contains(&pk);
                        if qt
                            .queue(move |mut this| {
                                this.as_mut().rust_mut().muted = muted;
                                this.changed();
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                }
            }
        });
        self.as_mut().rust_mut().task = Some(handle);
    }

    pub fn attest_migration(mut self: Pin<&mut Self>, state: &QString, note: &QString) {
        use nm_core::nm_trust::attest::State;
        let state = match state.to_string().as_str() {
            "valid" => State::Valid,
            "revoked" => State::Revoked,
            "invalid" => State::Invalid,
            _ => return,
        };
        let Ok(subject) = PublicKey::from_hex(&self.pubkey.to_string()) else { return };
        let Ok(other) = PublicKey::from_hex(&self.attest_other.to_string()) else { return };
        let (old, new) = if self.attest.to_string() == "migratedFrom" { (other, subject) } else { (subject, other) };
        let note = note.to_string();
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.attest_migration(&old, &new, state, &note).await;
            if let Err(e) = &result {
                tracing::warn!("attestation failed: {e}");
            }
            let view = attest_view(&core, &subject).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().busy = false;
                this.apply_attestation(view);
            });
        });
    }

    pub fn save(mut self: Pin<&mut Self>, fields_json: &QString) {
        let Ok(serde_json::Value::Object(edits)) = serde_json::from_str::<serde_json::Value>(&fields_json.to_string())
        else {
            return;
        };
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.update_profile(edits).await;
            let saved = result.as_ref().ok().map(|p| p.event.clone());
            if let Err(e) = &result {
                tracing::warn!("profile save failed: {e}");
            }
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().busy = false;
                let is_me = this.is_me;
                this.apply(saved, None, is_me);
            });
        });
    }

    pub fn switch_follow(mut self: Pin<&mut Self>) {
        if self.busy || self.attest.to_string() != "migrated" {
            return;
        }
        let Ok(old) = PublicKey::from_hex(&self.pubkey.to_string()) else { return };
        let Ok(new) = PublicKey::from_hex(&self.attest_other.to_string()) else { return };
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.switch_follow(&old, &new).await;
            if let Err(e) = &result {
                tracing::warn!("switching follows failed: {e}");
            }
            let ok = result.is_ok();
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.busy = false;
                    if ok {
                        r.followed = false;
                    }
                }
                this.as_mut().changed();
            });
        });
    }

    pub fn toggle_follow(mut self: Pin<&mut Self>) {
        if self.busy {
            return;
        }
        let Ok(pk) = PublicKey::from_hex(&self.pubkey.to_string()) else { return };
        let Some(core) = app::core() else { return };
        let follow = !self.followed;
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.set_following(&pk, follow).await;
            if let Err(e) = &result {
                tracing::warn!("follow change failed: {e}");
            }
            let ok = result.is_ok();
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.busy = false;
                    if ok {
                        r.followed = follow;
                    }
                }
                this.as_mut().changed();
            });
        });
    }
}

/// What the profile banner needs from an attestation status.
#[derive(Default)]
struct AttestView {
    kind: &'static str,
    count: i32,
    other: String,
    other_name: String,
    names: String,
    since: String,
    claim: String,
    /// My own attestation on it.
    mine: &'static str,
}

async fn attest_view(core: &std::sync::Arc<nm_core::Core>, pk: &PublicKey) -> AttestView {
    use nm_core::nm_trust::attest::{Status, Voucher};
    let status = core.attestation_status(pk).await;
    if !status.is_confident() {
        return AttestView::default();
    }
    async fn names(core: &std::sync::Arc<nm_core::Core>, vouchers: &[Voucher]) -> (i32, String) {
        let inside: Vec<PublicKey> = vouchers.iter().filter(|v| v.in_network).map(|v| v.pubkey).collect();
        let profiles = core.ensure_profiles(&inside).await;
        let shown: Vec<String> = inside
            .iter()
            .take(3)
            .map(|p| {
                profiles
                    .iter()
                    .find(|e| e.pubkey == *p)
                    .and_then(nm_core::display_name)
                    .unwrap_or_else(|| crate::rows::short_npub(p))
            })
            .collect();
        (inside.len() as i32, shown.join(", "))
    }
    let other_name = |other: PublicKey| async move {
        core.ensure_profiles(&[other])
            .await
            .first()
            .and_then(nm_core::display_name)
            .unwrap_or_else(|| crate::rows::short_npub(&other))
    };
    let date = |t: Option<Timestamp>| {
        t.map(|t| {
            let days = (Timestamp::now().as_secs().saturating_sub(t.as_secs())) / 86_400;
            match days {
                0 => "today".to_string(),
                1 => "yesterday".to_string(),
                d => format!("{d} days ago"),
            }
        })
        .unwrap_or_default()
    };
    use nm_core::nm_trust::attest::State;
    let word = |s: Option<State>| match s {
        Some(State::Valid) => "valid",
        Some(State::Revoked) => "revoked",
        Some(State::Invalid) => "invalid",
        _ => "",
    };
    let mut view = match status {
        Status::Migrated { to, since, vouchers, .. } => {
            let (count, names) = names(core, &vouchers).await;
            AttestView {
                kind: "migrated",
                count,
                other: to.to_hex(),
                other_name: other_name(to).await,
                names,
                since: date(since),
                ..Default::default()
            }
        }
        Status::Compromised { since, vouchers, .. } => {
            let (count, names) = names(core, &vouchers).await;
            AttestView { kind: "compromised", count, names, since: date(since), ..Default::default() }
        }
        Status::MigratedFrom { from, vouchers, .. } => {
            let (count, names) = names(core, &vouchers).await;
            AttestView {
                kind: "migratedFrom",
                count,
                other: from.to_hex(),
                other_name: other_name(from).await,
                names,
                ..Default::default()
            }
        }
        Status::Disputed { other, .. } => AttestView {
            kind: "disputed",
            other: other.to_hex(),
            other_name: other_name(other).await,
            ..Default::default()
        },
        Status::None => AttestView::default(),
    };
    let (old, new) = match view.kind {
        "migrated" => (Some(*pk), PublicKey::from_hex(&view.other).ok()),
        "migratedFrom" => (PublicKey::from_hex(&view.other).ok(), Some(*pk)),
        _ => (None, None),
    };
    if let (Some(old), Some(new)) = (old, new) {
        view.claim = core.migration_claim(&old, &new).await.map(|id| id.to_hex()).unwrap_or_default();
        let me = core.account().await;
        // You can't vouch for your own key change.
        view.mine =
            if me == Some(old) || me == Some(new) { "self" } else { word(core.my_attestation(&old, &new).await) };
    }
    view
}

fn theme_json(theme: Option<nm_core::ProfileTheme>) -> String {
    theme.and_then(|t| serde_json::to_string(&t).ok()).unwrap_or_default()
}

/// The profile header's trust chip: where someone sits in your web of trust.
fn trust_chip(card: nm_core::nm_trust::provider::TrustCard) -> (String, bool) {
    use nm_core::nm_trust::provider::LOCAL;
    use nm_core::nm_trust::wot::Hop;
    let people = |n: u32| if n == 1 { "1 person you follow".to_string() } else { format!("{n} people you follow") };
    let hop = card.hop.unwrap_or(Hop::Unknown);
    if card.flagged_by > 0 && hop != Hop::Me {
        return (format!("Muted or reported by {}", people(card.flagged_by)), true);
    }
    let from = if card.source == LOCAL { String::new() } else { format!(", from {}", card.source) };
    let text = match hop {
        Hop::Me => String::new(),
        Hop::Follow => "You follow them".into(),
        Hop::FollowOfFollow => {
            format!("In your network: followed by {} (trust {}{from})", people(card.followed_by), card.rank)
        }
        Hop::Unknown if card.rank > 0 => format!("Outside your network (trust {}{from})", card.rank),
        Hop::Unknown => "Outside your network".into(),
    };
    (text, false)
}

#[cfg(test)]
mod chip_tests {
    use super::trust_chip;
    use nm_core::nm_trust::provider::{LOCAL, NIP85, TRUSTR, TrustCard};
    use nm_core::nm_trust::wot::Hop;

    #[test]
    fn chips_say_where_someone_sits() {
        let s = |hop, rank, followed_by, flagged_by| TrustCard {
            hop: Some(hop),
            rank,
            followed_by,
            flagged_by,
            source: LOCAL,
        };
        assert_eq!(trust_chip(s(Hop::Me, 100, 0, 0)).0, "");
        assert_eq!(trust_chip(s(Hop::Follow, 100, 0, 0)).0, "You follow them");
        assert_eq!(
            trust_chip(s(Hop::FollowOfFollow, 42, 7, 0)).0,
            "In your network: followed by 7 people you follow (trust 42)"
        );
        assert_eq!(trust_chip(s(Hop::Unknown, 0, 0, 0)).0, "Outside your network");
        let (text, warn) = trust_chip(s(Hop::FollowOfFollow, 10, 3, 1));
        assert!(warn);
        assert_eq!(text, "Muted or reported by 1 person you follow");
        let ranked = TrustCard { source: TRUSTR, ..s(Hop::Unknown, 64, 0, 0) };
        assert_eq!(trust_chip(ranked).0, "Outside your network (trust 64, from TrustR)");
        let provided = TrustCard { source: NIP85, ..s(Hop::Unknown, 70, 0, 0) };
        assert_eq!(trust_chip(provided).0, "Outside your network (trust 70, from a trust provider)");
    }
}
