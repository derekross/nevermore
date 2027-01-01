//! Nevermore's core: one relay pool (rust-nostr) writing into the encrypted
//! store, outbox routing from NIP-65 relay lists, accounts, and the first
//! feeds. The UI talks to this through the bridge; nothing here knows Qt.

mod accounts;
pub mod ai;
pub mod articles;
pub mod assistant;
mod badges;
mod batch;
pub mod beyond;
mod blossom;
mod bookmarks;
pub mod calendar;
pub mod changes;
pub mod classify;
pub mod client_tag;
pub mod colform;
pub mod compose;
pub mod constellation;
pub mod conversation;
mod crowd;
pub mod deck_icons;
pub mod decks;
mod deletions;
pub mod describe;
pub mod dms;
pub mod dvm;
pub mod engagement;
mod feeds;
pub mod feedspec;
mod gate;
pub mod gifs;
pub mod highlights;
pub mod inbox;
pub mod invoice;
pub mod links;
mod lists;
pub mod live;
pub mod mcp;
pub mod mentions;
pub mod migration;
pub mod nests;
pub mod network;
pub mod nip85;
pub mod note_drafts;
pub mod notices;
pub mod polls;
pub mod pow;
mod prefs;
pub mod profile_tabs;
mod publish;
pub mod published;
pub mod relay_auth;
pub mod relay_info;
mod relays;
mod saved;
pub mod semantic;
mod settings;
pub mod spell;
pub mod sync;
mod themes;
mod trust;
pub mod trustr;
mod visits;
pub mod waveform;
pub mod widgets;
pub mod writing;
pub mod zaps;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use nm_keyring::{Keyring, KeyringError};
use nm_signer::{PendingConnection, RemoteSigner, SignerError};
use nm_store::{OpenError, Store};
use nostr_gossip_memory::prelude::NostrGossipMemory;
use nostr_sdk::prelude::*;
use tokio::sync::{RwLock, broadcast};

pub use accounts::Accounts;
pub use badges::Badge;
pub use blossom::{DEFAULT_BLOSSOM_SERVERS, UploadProgress, UploadStage, Uploaded, note_with_media};
pub use client_tag::{CLIENT_NAME, add_client_tag};
pub use compose::{EventDraft, PollDraft, PostExtras};
pub use engagement::Engagement;
pub use feeds::{
    Feed, FeedKind, LinkTarget, ParentRef, avatar_shape, display_name, is_reply, nostr_code, reply_parent,
    reply_parents, resolve_link, stream_code,
};
pub use feedspec::FeedSpec;
pub use lists::{MuteItem, Mutes, ReportKind};
pub use mentions::{MentionCandidate, add_mention_tags};
pub use nm_trust;
pub use nostr_sdk;
pub use prefs::{DEFAULT_REACTIONS, Prefs, valid_reaction};
pub use publish::{PROFILE_FIELDS, PowChoice, Published};
pub use relays::{RelayConfig, RelayList};
pub use settings::{AccountInfo, RelayInfo};
pub use themes::{KIND_ACTIVE_THEME, ProfileTheme};
pub use zaps::{WalletInfo, ZapTarget};

/// Relays used before we know anything about the user, and to find people's
/// relay lists. Users can change these in settings.
pub const DEFAULT_RELAYS: &[&str] =
    &["wss://relay.damus.io", "wss://nos.lol", "wss://relay.primal.net", "wss://relay.ditto.pub"];
/// The most a relay may send in one event. The SDK already caps a message
/// at 5 MB and an event at 2,000 tags (10,000 for a follow list); without
/// a size cap on events, a relay could still fill the disk five megabytes
/// at a time. Half a megabyte is far above any note or article; the lists
/// that grow with the people in them get more.
fn relay_limits() -> RelayLimits {
    let mut limits = RelayLimits::default();
    limits.events.max_size = Some(512 * 1024);
    for (kind, most) in [(3u16, 2 * 1024 * 1024), (10000, 1024 * 1024), (30000, 1024 * 1024), (39089, 1024 * 1024)] {
        limits.events.max_size_per_kind.insert(Kind::from(kind), Some(most));
    }
    limits
}

/// Your own replaceable lists, loaded at sign-in and watched for changes
/// (profile, follows, NIP-65 relays, and the NIP-51 lists Nevermore reads or
/// edits; every list it edits must be loaded first).
pub const ACCOUNT_LISTS: &[u16] = &[
    0,     // profile
    3,     // follows
    10000, // mutes
    10001, // pinned notes
    10002, // outbox / inbox relays (NIP-65)
    10003, // bookmarks
    10006, // blocked relays
    10007, // search relays
    10008, // profile badges
    10012, // relay feeds
    10015, // interests
    10017, // git authors
    10018, // git repositories
    10020, // media follows
    10030, // emoji
    10040, // trust providers (NIP-85)
    10050, // DM relays
    10063, // Blossom servers
    16767, // profile theme
];

pub const DISCOVERY_RELAYS: &[&str] = &["wss://purplepag.es", "wss://user.kindpag.es"];
/// NIP-50 search relays used when you haven't chosen any (kind 10007).
pub const DEFAULT_SEARCH_RELAYS: &[&str] = &["wss://relay.nostr.band", "wss://search.nos.today"];

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error(transparent)]
    Keyring(#[from] KeyringError),
    #[error(transparent)]
    Store(#[from] OpenError),
    #[error(transparent)]
    Signer(#[from] SignerError),
    #[error("relay pool: {0}")]
    Relays(String),
    #[error("couldn't read or write {path}: {source}")]
    Files { path: PathBuf, source: std::io::Error },
    #[error("not signed in")]
    SignedOut,
    #[error("couldn't publish: {0}")]
    Publish(String),
    #[error("cancelled")]
    Cancelled,
    #[error("that event isn't available yet")]
    NotFound,
    /// A column of people TrustR trusts, without a ranking to go by.
    #[error("TrustR is off. This column needs its ranking.")]
    NoRanking,
    /// A column's published ranking can't be read, or not all of it.
    #[error("This ranking can't be loaded right now.")]
    RankingGone,
}

/// Something the UI should react to.
#[derive(Debug, Clone)]
pub enum CoreEvent {
    /// New events were stored (already deduplicated and validated).
    Stored(Vec<Event>),
    SignedIn(PublicKey),
    SignedOut,
    /// The web of trust was rebuilt; verdicts may change.
    TrustUpdated,
    /// TrustR's progress or its ranking changed (see `trustr_status`).
    TrustrChanged,
    /// The semantic model is ready: columns with a semantic filter apply it.
    SemanticReady,
    /// Decks or preferences arrived from another device.
    Synced,
    /// Private messages changed (new ones opened, or one sent). While
    /// opening a backlog: how many of how many are done.
    Messages {
        opened: usize,
        total: usize,
    },
    /// The assistant's approval queue changed.
    Proposals,
    /// Decks changed here outside the decks screen (e.g. the assistant
    /// added an approved column).
    DecksChanged,
}

/// Where Nevermore keeps its files.
#[derive(Debug, Clone)]
pub struct Paths {
    pub data: PathBuf,
}

impl Paths {
    pub fn default_for_user() -> Option<Self> {
        Some(Self { data: dirs::data_dir()?.join("nevermore") })
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub paths: Paths,
    pub relays: Vec<String>,
    pub discovery_relays: Vec<String>,
}

impl Config {
    pub fn new(paths: Paths) -> Self {
        Self {
            paths,
            relays: DEFAULT_RELAYS.iter().map(|s| s.to_string()).collect(),
            discovery_relays: DISCOVERY_RELAYS.iter().map(|s| s.to_string()).collect(),
        }
    }
}

pub struct Core {
    client: Client,
    /// The relays you write to, as handles of their own: a post goes
    /// straight to these, without asking the pool for them (see
    /// `send_until_accepted`).
    write_relays: std::sync::Mutex<Vec<Relay>>,
    /// When the relay connections were last all made afresh (see `wake`).
    /// Relays being brought back right now, so a second wake leaves them be.
    waking: std::sync::Mutex<std::collections::HashSet<RelayUrl>>,
    /// The relays `rest` disconnected, for `wake` to bring back. Not empty:
    /// the app is resting (off screen), and nothing reconnects by itself.
    rested: std::sync::Mutex<std::collections::HashSet<RelayUrl>>,
    /// The phone's app is off the screen: dead connections are left dead
    /// until it comes back or something asks for the relays.
    away: std::sync::atomic::AtomicBool,
    /// On a phone: feeds ask relays for fewer notes at a time.
    lean: std::sync::atomic::AtomicBool,
    blocked_relays: relays::BlockedRelays,
    store: Store,
    keyring: Arc<Keyring>,
    accounts: RwLock<Accounts>,
    signer: RwLock<Option<RemoteSigner>>,
    /// The signer app on this device (Android), when the app has one.
    device_signer: std::sync::RwLock<Option<Arc<dyn nm_signer::DeviceSigner>>>,
    /// NIP-42 sign-in, for relays you've allowed.
    auth: relay_auth::AuthGate,
    /// Every lookup sent to relays waits its turn here (see `gate`).
    gate: gate::Gate,
    /// Lookups gathered so that many asks make one request (see `batch`).
    profile_batch: Arc<batch::Batch<PublicKey>>,
    note_batch: Arc<batch::Batch<EventId>>,
    count_batch: Arc<batch::Batch<EventId>>,
    /// Where the notes being gathered might be found (from whoever linked them).
    note_hints: std::sync::Mutex<Vec<RelayUrl>>,
    /// The proxy settings this session started with.
    network: network::NetworkSettings,
    /// The proxy settings as last saved (they apply from the next start).
    network_saved: std::sync::RwLock<network::NetworkSettings>,
    events: broadcast::Sender<CoreEvent>,
    data_dir: PathBuf,
    /// Relays from settings: where we look for the account's own lists.
    bootstrap_relays: Vec<RelayUrl>,
    /// The user's relay list (saved in the database).
    user_relays: RwLock<Vec<String>>,
    /// Held while the custom emoji list is being refreshed.
    emoji_refresh: tokio::sync::Mutex<()>,
    discovery_relays: Vec<RelayUrl>,
    prefs: RwLock<prefs::Prefs>,
    trust: RwLock<trust::TrustState>,
    /// The TrustR request under way, if any.
    trustr: trustr::Shared,
    /// Rankings other people published.
    published: published::Shared,
    /// The account's own lists were fetched from relays this session; only
    /// then may contact and mute lists be edited.
    /// Whose lists have been fetched from relays this session (edits to a
    /// list are refused until the current account's are in).
    lists_loaded: RwLock<Option<PublicKey>>,
    /// Actions the assistant proposed, waiting for your approval.
    proposals: RwLock<assistant::Queue>,
    /// The semantic filters' embedding model, once loaded.
    embedder: RwLock<Option<semantic::Embedder>>,
    /// The local LLM that judges column rules (started on first use).
    classifier: std::sync::OnceLock<Arc<classify::Classifier>>,
    /// Gift wraps being opened right now (so the signer is asked once).
    dm_opening: std::sync::Mutex<std::collections::HashSet<EventId>>,
    /// One model download at a time.
    embedder_download: tokio::sync::Mutex<()>,
    /// Authors waiting for an nspam score (scored in the background, so
    /// judging a note never waits on the model).
    nspam_jobs: tokio::sync::mpsc::UnboundedSender<PublicKey>,
    /// Where sensitive changes go to be confirmed before signing (the
    /// app's dialog). None: nothing to ask (tests, headless).
    confirmer: std::sync::RwLock<Option<tokio::sync::mpsc::UnboundedSender<ConfirmRequest>>>,
    /// Deletions: where your own events were seen, and deleted events to
    /// tell relays about again.
    deletions: deletions::DeletionState,
    /// Relays other people named, visited for lookups.
    visits: visits::Visits,
}

/// A sensitive change waiting for you to confirm it before it's signed.
pub struct ConfirmRequest {
    pub change: describe::Change,
    pub reply: tokio::sync::oneshot::Sender<bool>,
}

impl Core {
    /// Ask relays for events and wait for the answer: every lookup goes
    /// this way, so only a few are open at once (see `gate`). `wait` is how
    /// long the relays get once it's this lookup's turn.
    pub(crate) async fn ask<'a, T>(
        &self,
        target: T,
        wait: Duration,
    ) -> Result<std::collections::BTreeSet<Event>, nostr_sdk::error::Error>
    where
        T: Into<ReqTarget<'a>>,
    {
        let target: ReqTarget<'a> = target.into();
        let _turn = self.gate.enter(false).await;
        self.client.fetch_events(target).timeout(wait).await
    }

    /// The same, for something particular: what lands is announced as it
    /// lands, and it ends `settle` after `enough` first says so instead of
    /// waiting for every relay to finish (one slow relay is all it takes).
    pub(crate) async fn ask_until<'a, T>(
        &self,
        target: T,
        wait: Duration,
        settle: Duration,
        mut enough: impl FnMut(&Event) -> bool,
    ) -> Result<Vec<Event>, nostr_sdk::error::Error>
    where
        T: Into<ReqTarget<'a>>,
    {
        /// More than any such lookup should bring.
        const MOST: usize = 2000;
        let target: ReqTarget<'a> = target.into();
        let _turn = self.gate.enter(false).await;
        let mut stream = self.client.stream_events(target).timeout(wait).await?;
        let mut seen: HashSet<EventId> = HashSet::new();
        let mut found: Vec<Event> = Vec::new();
        let mut told = 0;
        let mut end: Option<tokio::time::Instant> = None;
        let mut tick = tokio::time::interval(Duration::from_millis(50));
        while found.len() < MOST {
            tokio::select! {
                next = stream.next() => match next {
                    Some((_, Ok(e))) => {
                        if seen.insert(e.id) {
                            if end.is_none() && enough(&e) {
                                end = Some(tokio::time::Instant::now() + settle);
                            }
                            found.push(e);
                        }
                    }
                    // One relay failing doesn't stop the others.
                    Some((_, Err(_))) => {}
                    None => break,
                },
                _ = tick.tick(), if told < found.len() => {
                    self.announce(found[told..].to_vec());
                    told = found.len();
                }
                _ = async { tokio::time::sleep_until(end.expect("guarded")).await }, if end.is_some() => break,
            }
        }
        self.announce(found[told..].to_vec());
        Ok(found)
    }

    /// The same, for what nobody is waiting on (profiles, counts,
    /// deletions): fewer at once, and never in the way of the other kind.
    pub(crate) async fn ask_quietly<'a, T>(
        &self,
        target: T,
        wait: Duration,
    ) -> Result<std::collections::BTreeSet<Event>, nostr_sdk::error::Error>
    where
        T: Into<ReqTarget<'a>>,
    {
        let target: ReqTarget<'a> = target.into();
        let _turn = self.gate.enter(true).await;
        self.client.fetch_events(target).timeout(wait).await
    }

    /// A relay said something. If one of your own relays says we ask too
    /// much, lookups hold off for a moment.
    /// And a relay of someone else's that says it doesn't answer requests
    /// is dropped, and not asked again for a day.
    fn heed(self: &Arc<Self>, relay: &RelayUrl, message: &str) {
        if gate::says_slow_down(message) && self.bootstrap_relays.contains(relay) {
            tracing::debug!("{relay} asked us to slow down: {message}");
            self.gate.slow_down(gate::retry_after(message));
        }
        if crowd::says_no_requests(message) && self.blocked_relays.2.shun(relay) {
            tracing::debug!("{relay} doesn't answer requests: leaving it");
            let (core, relay) = (self.clone(), relay.clone());
            tokio::spawn(async move {
                if let Ok(Some(there)) = core.client.relay(&relay).await {
                    there.disconnect();
                }
            });
        }
    }

    /// Open the store (creating its key on first run) and start the relay pool.
    pub async fn start(config: Config, keyring: Keyring) -> Result<Arc<Self>, CoreError> {
        install_tls_provider();
        let data_dir = config.paths.data.clone();
        std::fs::create_dir_all(&data_dir).map_err(|source| CoreError::Files { path: data_dir.clone(), source })?;
        restrict_permissions(&data_dir);

        let key = keyring.database_key()?;
        let store = Store::open(&data_dir.join("events.db"), &key)?;
        drop(key);

        // Where people post, for as many people as could matter in a
        // session (least recently used first out): every relay list a
        // relay sends is noted here, so without a bound it only grows.
        let gossip = NostrGossipMemory::bounded(GOSSIP_PEOPLE);
        seed_gossip(&store, &gossip).await;

        // Don't hold a new feed back for long while relay lists sync; the
        // background refresher keeps filling them in.
        // Up to six of each person's relays are offered, and the ones chosen
        // for reaching the most follows are used (see `crowd`): with the
        // usual three, someone's three might not include a chosen one.
        let gossip_config = GossipConfig::default()
            .limits(GossipRelayLimits {
                write_relays_per_user: 6,
                // Relays someone was merely seen on aren't followed: they
                // would hold the room meant for lookups for as long as a
                // column stayed open. People without a relay list are
                // asked for on your own relays.
                hint_relays_per_user: 0,
                most_used_relays_per_user: 0,
                ..Default::default()
            })
            .sync_initial_timeout(Duration::from_secs(3))
            .sync_idle_timeout(Duration::from_secs(1));
        // A saved relay list (from Settings) replaces the defaults.
        let mut config = config;
        let saved_prefs = prefs::Prefs::load(&store, &data_dir).await;
        if !saved_prefs.indexer_relays.is_empty() {
            config.discovery_relays = saved_prefs.indexer_relays.clone();
        }
        if let Some(saved) = settings::SavedRelays::load(&store, &data_dir).await
            && !saved.relays.is_empty()
        {
            config.relays = saved.relays;
        }
        let blocked_relays = relays::BlockedRelays::default();
        let auth = relay_auth::AuthGate::new(&saved_prefs.auth_relays);
        auth.set_policy(relay_auth::Policy::parse(&saved_prefs.auth_policy));
        let network = network::NetworkSettings::load(&store, &data_dir).await;
        network::set_http_proxy(&network);
        // The signer's and the wallet's own relay connections too.
        nm_signer::set_proxy(network::relay_proxy(&network));
        // A relay can answer a request with any validly signed event: only
        // take ones that match what was asked (author, kind, ids, tags, time).
        // Lookups for one author's list or draft rely on this.
        let mut builder =
            Client::builder().authenticator(auth.clone()).verify_subscriptions(true).relay_limits(relay_limits());
        if let Some(proxy) = network::relay_proxy(&network) {
            builder = builder.proxy(proxy);
        }
        let client = builder
            .database(store.clone())
            .gossip(gossip)
            .gossip_config(gossip_config)
            .admit_policy(blocked_relays.clone())
            .build();
        // The relays Nevermore starts with are never limited (see `crowd`);
        // the ones in your own lists join them once those are read.
        blocked_relays.2.set_own(
            config.relays.iter().chain(&config.discovery_relays).filter_map(|r| RelayUrl::parse(r).ok()).collect(),
        );
        for url in &config.relays {
            client.add_relay(url.as_str()).await.map_err(|e| CoreError::Relays(e.to_string()))?;
        }
        for url in &config.discovery_relays {
            client
                .add_relay(url.as_str())
                .capabilities(RelayCapabilities::DISCOVERY)
                .await
                .map_err(|e| CoreError::Relays(e.to_string()))?;
        }
        client.connect().await;

        let bootstrap_relays: Vec<RelayUrl> = config
            .relays
            .iter()
            .chain(config.discovery_relays.iter())
            .filter_map(|u| RelayUrl::parse(u).ok())
            .collect();
        let (events, _) = broadcast::channel(1024);
        let accounts = Accounts::load(&store, &data_dir).await;
        let prefs = saved_prefs.clone();
        let (nspam_jobs, nspam_queue) = tokio::sync::mpsc::unbounded_channel();
        let core = Arc::new(Self {
            client,
            write_relays: Default::default(),
            waking: Default::default(),
            rested: Default::default(),
            away: Default::default(),
            lean: Default::default(),
            blocked_relays,
            store,
            keyring: Arc::new(keyring),
            accounts: RwLock::new(accounts),
            signer: RwLock::new(None),
            device_signer: std::sync::RwLock::new(None),
            auth,
            gate: Default::default(),
            profile_batch: Arc::new(batch::Batch::new(true, 1)),
            // A note nobody has takes a while to give up on: others needn't wait.
            note_batch: Arc::new(batch::Batch::new(true, 3)),
            count_batch: Arc::new(batch::Batch::new(false, 1)),
            note_hints: Default::default(),
            network_saved: std::sync::RwLock::new(network.clone()),
            network,
            events,
            data_dir,
            bootstrap_relays,
            user_relays: RwLock::new(config.relays.clone()),
            emoji_refresh: tokio::sync::Mutex::new(()),
            discovery_relays: config.discovery_relays.iter().filter_map(|u| RelayUrl::parse(u).ok()).collect(),
            prefs: RwLock::new(prefs),
            trust: RwLock::new(Default::default()),
            trustr: Default::default(),
            published: Default::default(),
            lists_loaded: RwLock::new(None),
            proposals: RwLock::new(Default::default()),
            embedder: RwLock::new(None),
            classifier: std::sync::OnceLock::new(),
            dm_opening: Default::default(),
            embedder_download: tokio::sync::Mutex::new(()),
            nspam_jobs,
            confirmer: std::sync::RwLock::new(None),
            deletions: Default::default(),
            visits: Default::default(),
        });
        tokio::spawn(trust::nspam_worker(Arc::downgrade(&core), nspam_queue));
        core.load_safelist().await;
        core.clone().spawn_notification_pump();
        core.clone().spawn_write_relay_watch();
        core.clone().spawn_sleep_watch();
        core.spawn_trustr_schedule();
        // Which relays reach the people you follow, from the relay lists
        // already in the store: before any column asks for anything.
        core.refresh_crowd().await;
        // Again now that the database and settings files exist.
        restrict_permissions(&core.data_dir);
        Ok(core)
    }

    /// The data folder (the encrypted store, prefs, the picture cache).
    pub fn data_dir(&self) -> &std::path::Path {
        &self.data_dir
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.events.subscribe()
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    /// The signed-in account, if any.
    pub async fn account(&self) -> Option<PublicKey> {
        self.signer.read().await.as_ref().map(|s| s.account())
    }

    /// Reconnect the last active account's signer, if one was saved.
    pub async fn restore_session(self: &Arc<Self>) -> Result<Option<PublicKey>, CoreError> {
        let Some(active) = self.accounts.read().await.active() else { return Ok(None) };
        match nm_signer::restore(&active, &self.keyring, nm_signer::DEFAULT_TIMEOUT, self.device_signer()).await? {
            Some(signer) => Ok(Some(self.signed_in(signer).await)),
            None => Ok(None),
        }
    }

    /// The signer app on this device (NIP-55), set once by the Android app.
    pub fn set_device_signer(&self, device: Arc<dyn nm_signer::DeviceSigner>) {
        *self.device_signer.write().unwrap() = Some(device);
    }

    pub(crate) fn device_signer(&self) -> Option<Arc<dyn nm_signer::DeviceSigner>> {
        self.device_signer.read().unwrap().clone()
    }

    /// Sign in as `account` with the signer app on this device. It has to
    /// sign a challenge as that account first.
    pub async fn sign_in_with_device(self: &Arc<Self>, account: PublicKey) -> Result<PublicKey, CoreError> {
        let device = self.device_signer().ok_or(CoreError::SignedOut)?;
        let signer = nm_signer::connect_device(device, account, &self.keyring).await?;
        Ok(self.signed_in(signer).await)
    }

    pub async fn sign_in_with_bunker(self: &Arc<Self>, link: &str) -> Result<PublicKey, CoreError> {
        tracing::debug!("connecting to bunker");
        let signer = nm_signer::connect_bunker(link, &self.keyring, nm_signer::DEFAULT_TIMEOUT).await?;
        tracing::debug!("bunker connected");
        Ok(self.signed_in(signer).await)
    }

    /// Start a nostrconnect:// sign-in; show `link()` and then `finish_connection`.
    pub fn begin_connection(&self) -> Result<PendingConnection, CoreError> {
        let relays: Vec<&str> = nm_signer_relays();
        Ok(nm_signer::request_connection(&relays, "Nevermore", nm_signer::DEFAULT_TIMEOUT)?)
    }

    pub async fn finish_connection(self: &Arc<Self>, pending: PendingConnection) -> Result<PublicKey, CoreError> {
        let signer = pending.wait(&self.keyring).await?;
        Ok(self.signed_in(signer).await)
    }

    /// Sign out the active account and forget its signer connection.
    pub async fn sign_out(&self) -> Result<(), CoreError> {
        let Some(signer) = self.signer.write().await.take() else { return Ok(()) };
        self.auth.set_signer(None);
        let account = signer.account();
        nm_signer::forget(&account, &self.keyring)?;
        let mut accounts = self.accounts.write().await;
        accounts.remove(&account);
        accounts.save(&self.store).await?;
        crate::dms::forget_opened_files();
        // Its TrustR ranking goes with it, here at least.
        self.trustr_reset();
        self.trust.write().await.trustr = None;
        let _ = self.forget_trustr(&account).await;
        // Its wallet goes with it (each account has its own).
        let _ = self.keyring.delete(&nm_keyring::Secret::WalletConnection { account: account.to_hex() });
        let _ = self.events.send(CoreEvent::SignedOut);
        Ok(())
    }

    pub(crate) async fn signed_in(self: &Arc<Self>, signer: RemoteSigner) -> PublicKey {
        self.signed_in_as(signer, true).await
    }

    /// Reconnect the last account's signer and nothing more: its lists and
    /// its network aren't fetched again. For the phone's background work (a
    /// check for notifications, a reply from the shade), which runs every
    /// few minutes and must stay cheap. Lists can't be edited in a session
    /// started this way; opening the app restores the session in full.
    pub async fn restore_session_quietly(self: &Arc<Self>) -> Result<Option<PublicKey>, CoreError> {
        if let Some(account) = self.account().await {
            return Ok(Some(account));
        }
        let Some(active) = self.accounts.read().await.active() else { return Ok(None) };
        match nm_signer::restore(&active, &self.keyring, nm_signer::DEFAULT_TIMEOUT, self.device_signer()).await? {
            Some(signer) => Ok(Some(self.signed_in_as(signer, false).await)),
            None => Ok(None),
        }
    }

    async fn signed_in_as(self: &Arc<Self>, signer: RemoteSigner, refresh: bool) -> PublicKey {
        let account = signer.account();
        // A new session: no list may be edited until this account's are in.
        *self.lists_loaded.write().await = None;
        self.auth.set_signer(Some(signer.clone()));
        *self.signer.write().await = Some(signer);
        tracing::debug!("signer stored");
        // Nobody is judged by another account's TrustR ranking. (After the
        // signer: one is only put to use while its own account's is held.)
        self.trustr_reset();
        self.trust.write().await.trustr = None;
        {
            let mut accounts = self.accounts.write().await;
            accounts.add_and_activate(account);
            if let Err(e) = accounts.save(&self.store).await {
                tracing::warn!("couldn't save the account list: {e}");
            }
        }
        let _ = self.events.send(CoreEvent::SignedIn(account));
        // Fetch the account's own profile, follows and relay lists in the background.
        if refresh {
            // The saved TrustR ranking doesn't wait for relays.
            let core = self.clone();
            tokio::spawn(async move { core.recall_trustr().await });
            let core = self.clone();
            tokio::spawn(async move { core.refresh_account(account).await });
        }
        account
    }

    /// Have the signed-in account's lists been fetched? Edits wait for this.
    pub(crate) async fn lists_ready(&self) -> bool {
        let loaded = *self.lists_loaded.read().await;
        loaded.is_some() && loaded == self.account().await
    }

    /// Fetch the user's profile, contact list and every list Nevermore
    /// reads or edits: first from the configured and discovery relays, then
    /// again from the user's own outbox and DM relays (lists that live only
    /// there would otherwise be missed). The store keeps the newest version.
    /// After that, a live subscription brings in edits made elsewhere.
    async fn refresh_account(self: &Arc<Self>, account: PublicKey) {
        let kinds = || ACCOUNT_LISTS.iter().map(|k| Kind::from(*k));
        let filter = Filter::new().author(account).kinds(kinds());
        // Ask the configured relays directly: the account's own relay list may
        // not be known yet, so outbox routing has nothing to go on.
        let target = ReqTarget::manual(self.bootstrap_relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
        // Lists count as loaded only after a fetch that worked: editing a
        // list we never saw would publish a new one over it.
        let mut fetched = false;
        for attempt in 0..3u64 {
            match self.ask(target.clone(), Duration::from_secs(10)).await {
                Ok(events) => {
                    tracing::debug!("fetched {} account list events", events.len());
                    self.announce(events.into_iter().collect());
                    fetched = true;
                    break;
                }
                Err(e) => {
                    tracing::warn!("couldn't fetch account lists: {e}");
                    tokio::time::sleep(Duration::from_secs(5 * (attempt + 1))).await;
                }
            }
        }
        // Second pass: your own relays, now that your relay lists are known.
        let extra: Vec<RelayUrl> =
            self.own_relays(&account).await.into_iter().filter(|r| !self.bootstrap_relays.contains(r)).collect();
        if !extra.is_empty() {
            for r in &extra {
                let _ = self.client.add_relay(r.clone()).await;
                let _ = self.client.connect_relay(r.clone()).await;
            }
            let target = ReqTarget::manual(extra.iter().map(|r| (r.clone(), vec![filter.clone()])));
            if let Ok(events) = self.ask(target, Duration::from_secs(8)).await {
                tracing::debug!("fetched {} account list events from your own relays", events.len());
                self.announce(events.into_iter().collect());
                fetched = true;
            }
        }
        if fetched && self.account().await == Some(account) {
            *self.lists_loaded.write().await = Some(account);
        }
        // Your relay lists are in: relay sign-in knows which relays are yours.
        self.refresh_own_auth_relays().await;
        self.load_blocked_relays().await;
        self.load_mutes().await;
        // Edits made in other apps or on other devices, as they happen.
        let live = Filter::new().author(account).kinds(kinds()).since(Timestamp::now());
        let target = ReqTarget::manual(
            self.bootstrap_relays.iter().chain(extra.iter()).map(|r| (r.clone(), vec![live.clone()])),
        );
        if let Err(e) = self.client.subscribe(target).await {
            tracing::warn!("couldn't watch your lists for changes: {e}");
        }
        // Your custom emoji, resolved ahead of the first time you need them.
        let core = self.clone();
        tokio::spawn(async move {
            core.refresh_custom_emoji().await;
        });
        // Build the web of trust in the background; it fetches a lot.
        let core = self.clone();
        tokio::spawn(async move { core.refresh_trust().await });
        // Decks and settings from your other devices.
        let core = self.clone();
        tokio::spawn(async move { core.pull_synced_until_done().await });
    }

    /// Forward newly stored events to the UI in small batches.
    fn spawn_notification_pump(self: Arc<Self>) {
        let mut notifications = self.client.notifications();
        tokio::spawn(async move {
            let mut batch: Vec<Event> = Vec::new();
            // Which relay delivered each note first (for the flood tally).
            let mut origins: Vec<(RelayUrl, Event)> = Vec::new();
            let mut tick = tokio::time::interval(Duration::from_millis(100));
            // The signed-in account (refreshed each tick).
            let mut me: Option<PublicKey> = None;
            loop {
                tokio::select! {
                    n = notifications.next() => match n {
                        Some(ClientNotification::Event { relay_url, event, .. }) => {
                            if matches!(event.kind, Kind::TextNote | Kind::Comment) {
                                origins.push((relay_url, (*event).clone()));
                            }
                            batch.push(*event)
                        }
                        Some(ClientNotification::Shutdown) | None => break,
                        // Say why a relay stopped a subscription (columns
                        // catch up on their own; this is for diagnosis).
                        Some(ClientNotification::Message { relay_url, message }) => {
                            match message.as_ref() {
                                RelayMessage::Closed { subscription_id, message } => {
                                    tracing::debug!("{relay_url} closed subscription {subscription_id}: {message}");
                                    self.heed(&relay_url, message);
                                }
                                RelayMessage::Notice(message) => self.heed(&relay_url, message),
                                // Every copy, from every relay (stored or not):
                                // where your own events live, and relays still
                                // serving something its author deleted.
                                RelayMessage::Event { event, .. } => {
                                    if me.is_some_and(|m| m == event.pubkey) {
                                        self.seen_own(event.id, &relay_url);
                                    }
                                    self.resend_deletion_if_deleted(&relay_url, event.id);
                                }
                                _ => {}
                            }
                        }

                    },
                    _ = tick.tick() => {
                        me = self.account().await;
                        if !origins.is_empty() {
                            let noisy: Vec<RelayUrl> = {
                                let mut t = self.trust.write().await;
                                let mut out = Vec::new();
                                for (relay, e) in origins.drain(..) {
                                    let dup = t.duplicates.observe(&e);
                                    if t.relays.record(relay.as_str(), dup) {
                                        out.push(relay);
                                    }
                                }
                                out
                            };
                            for relay in noisy {
                                let core = self.clone();
                                tokio::spawn(async move { core.penalise_relay(&relay).await });
                            }
                        }
                        if !batch.is_empty() {
                            // Your lists changed elsewhere: apply the ones that steer the app.
                            if batch.iter().any(|e| e.kind == Kind::Custom(10006)) {
                                let core = self.clone();
                                tokio::spawn(async move { core.load_blocked_relays().await });
                            }
                            let mut wraps: Vec<Event> =
                                batch.iter().filter(|e| e.kind == Kind::GiftWrap).cloned().collect();
                            // Opening one asks your signer twice, and anyone
                            // can send them: past a steady stream, the rest
                            // stay stored and open with the next sync.
                            wraps.truncate(crate::dms::live_allowance(wraps.len()));
                            if !wraps.is_empty() {
                                let core = self.clone();
                                tokio::spawn(async move { core.open_wraps(wraps).await });
                            }
                            let deletions: Vec<Event> =
                                batch.iter().filter(|e| e.kind == Kind::EventDeletion).cloned().collect();
                            if !deletions.is_empty() {
                                let core = self.clone();
                                tokio::spawn(async move { core.note_deletions(&deletions).await });
                            }
                            if batch.iter().any(|e| e.kind == Kind::MuteList) {
                                let core = self.clone();
                                tokio::spawn(async move { core.load_mutes().await });
                            }
                            let _ = self.events.send(CoreEvent::Stored(std::mem::take(&mut batch)));
                        }
                    }
                }
            }
        });
    }

    /// One-off fetches don't produce live notifications; tell the UI about
    /// their results the same way (timelines ignore ids they already have).
    pub(crate) fn announce(&self, events: Vec<Event>) {
        if !events.is_empty() {
            let _ = self.events.send(CoreEvent::Stored(events));
        }
    }

    pub async fn shutdown(&self) {
        self.client.shutdown().await;
    }
}

/// Relays the signer and Nevermore meet on for nostrconnect://. Opal listens
/// on the ones in the link it is given.
fn nm_signer_relays() -> Vec<&'static str> {
    vec!["wss://relay.nsec.app", "wss://relay.primal.net"]
}

/// How many people's relays the gossip layer remembers at once.
const GOSSIP_PEOPLE: std::num::NonZeroUsize = std::num::NonZeroUsize::new(20_000).unwrap();

/// Relay lists already in the store tell the gossip layer where people post,
/// so outbox routing works right after a restart.
async fn seed_gossip(store: &Store, gossip: &NostrGossipMemory) {
    use nm_store::nostr_database::NostrDatabase;
    // The newest ones, as many as it keeps (two lists a person).
    let filter = Filter::new().kinds([Kind::RelayList, Kind::InboxRelays]).limit(GOSSIP_PEOPLE.get() * 2);
    match store.query(filter).await {
        Ok(events) => {
            for e in events.iter() {
                let _ = gossip.process(e, None).await;
            }
        }
        Err(e) => tracing::warn!("couldn't seed relay lists from the store: {e}"),
    }
}

/// The data folder is yours alone, and so is each file in it (the folder's
/// mode would do, until a backup or a sync tool restores it looser).
#[cfg(unix)]
fn restrict_permissions(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Err(e) = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)) {
        tracing::warn!(
            "couldn't make the data folder private ({e}): other users of this computer may be able to read it"
        );
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_file())
            && entry.metadata().is_ok_and(|m| m.permissions().mode() & 0o077 != 0)
        {
            let _ = std::fs::set_permissions(entry.path(), std::fs::Permissions::from_mode(0o600));
        }
    }
}

#[cfg(not(unix))]
fn restrict_permissions(_dir: &Path) {}

/// Pick the TLS crypto provider for the whole process before anything opens
/// a TLS connection (relays, Blossom, wallets, lightning addresses).
/// ring, because nostr-sdk's relay connections already use it: one crypto
/// library instead of two. (rustls marks it deprecated only for lacking
/// post-quantum key exchange; revisit when nostr-sdk moves.)
#[allow(deprecated)]
pub fn install_tls_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}
