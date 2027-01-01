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
        /// Your six reactions, as a JSON array; the first is the quick one.
        #[qproperty(QString, reactions_json, cxx_name = "reactionsJson", READ, NOTIFY = prefs_changed)]
        #[qproperty(i32, pow_bits, cxx_name = "powBits", READ, NOTIFY = prefs_changed)]
        /// Show the ⛏ badge on notes with at least this many bits.
        #[qproperty(i32, pow_badge_min, cxx_name = "powBadgeMin", READ, NOTIFY = prefs_changed)]
        /// Strangers' replies with enough proof of work skip the trust rule.
        #[qproperty(bool, pow_passes_trust, cxx_name = "powPassesTrust", READ, NOTIFY = prefs_changed)]
        /// Pictures and media load from your network too, not only your follows.
        #[qproperty(bool, media_from_network, cxx_name = "mediaFromNetwork", READ, NOTIFY = prefs_changed)]
        /// Assistant: "claude", "opencode", "off" or "" (whichever is installed).
        /// libmpv can play live streams in this build (and no proxy is set).
        #[qproperty(bool, mpv_available, cxx_name = "mpvAvailable", READ, NOTIFY = prefs_changed)]
        #[qproperty(QString, ai_backend, cxx_name = "aiBackend", READ, NOTIFY = prefs_changed)]
        #[qproperty(QString, ai_model, cxx_name = "aiModel", READ, NOTIFY = prefs_changed)]
        /// Local LLM for column rules (OpenAI-compatible, on this computer or your network).
        #[qproperty(QString, classifier_url, cxx_name = "classifierUrl", READ, NOTIFY = prefs_changed)]
        #[qproperty(QString, classifier_model, cxx_name = "classifierModel", READ, NOTIFY = prefs_changed)]
        /// nspam on strangers' replies, and its threshold in percent.
        #[qproperty(bool, spam_filter, cxx_name = "spamFilter", READ, NOTIFY = prefs_changed)]
        #[qproperty(i32, spam_threshold, cxx_name = "spamThreshold", READ, NOTIFY = prefs_changed)]
        /// Notifications only from people in your network.
        #[qproperty(bool, network_notifications, cxx_name = "networkNotifications", READ, NOTIFY = prefs_changed)]
        /// Measured hashes per second on this machine (0 until measured).
        #[qproperty(f64, hash_rate, cxx_name = "hashRate", READ, NOTIFY = prefs_changed)]
        /// People matching the last searchPeople(): [{pubkey, name, nip05}].
        #[qproperty(QString, people_json, cxx_name = "peopleJson", READ, NOTIFY = prefs_changed)]
        /// People to mention for the last suggestMentions():
        /// {query, items: [{pubkey, name, nip05, picture, uri, follow}]}.
        #[qproperty(QString, mentions_json, cxx_name = "mentionsJson", READ, NOTIFY = mentions_changed)]
        /// How loud the microphone is while recording a voice note, 0–1.
        #[qproperty(f64, voice_level, cxx_name = "voiceLevel", READ, NOTIFY = voice_level_changed)]
        #[qproperty(bool, mention_relay_search, cxx_name = "mentionRelaySearch", READ, NOTIFY = prefs_changed)]
        /// Your custom emoji (NIP-30): [{code, url, set}].
        #[qproperty(QString, custom_emoji_json, cxx_name = "customEmojiJson", READ, NOTIFY = changed)]
        /// How much the picture cache holds ("38 MB"), after loadMediaCacheSize.
        #[qproperty(QString, media_cache_size, cxx_name = "mediaCacheSize", READ, NOTIFY = changed)]
        /// Files attached to the note being written: [{url, mime, size}].
        #[qproperty(QString, attachments_json, cxx_name = "attachmentsJson", READ, NOTIFY = changed)]
        /// Safety and Web of trust tabs: {safelist: [{pubkey, name}], filtered: [{pubkey, name, reason, count}]}
        #[qproperty(QString, safety_json, cxx_name = "safetyJson", READ, NOTIFY = changed)]
        /// Rank providers people you follow use: [{service, relay, users, count}].
        #[qproperty(QString, friend_providers_json, cxx_name = "friendProvidersJson", READ, NOTIFY = changed)]
        /// TrustR: {on, people, at, stale, working, step, error, waiting, auto, every_days, next}.
        #[qproperty(QString, trustr_json, cxx_name = "trustrJson", READ, NOTIFY = changed)]
        /// GIF results: {query, loading, error, gifs: [{url, title, width, height, blurhash}]}
        #[qproperty(QString, gifs_json, cxx_name = "gifsJson", READ, NOTIFY = changed)]
        #[qproperty(bool, uploading, READ, NOTIFY = changed)]
        /// Notifications since you last looked (capped at 100).
        #[qproperty(i32, unread_notifications, cxx_name = "unreadNotifications", READ, NOTIFY = changed)]
        /// While several files upload: "2 of 5".
        #[qproperty(QString, upload_status, cxx_name = "uploadStatus", READ, NOTIFY = changed)]
        /// The file uploading now, and how far: 0..1, or -1 while it waits
        /// (preparing, your signer, mirroring).
        #[qproperty(QString, upload_name, cxx_name = "uploadName", READ, NOTIFY = changed)]
        #[qproperty(f64, upload_fraction, cxx_name = "uploadFraction", READ, NOTIFY = changed)]
        /// The ids (hex, space separated) of the notes you've bookmarked,
        /// once asked for with loadBookmarks(): a note's menu offers to
        /// remove a bookmark only where there is one.
        #[qproperty(QString, bookmarks, READ, NOTIFY = bookmarks_changed)]
        /// Your Blossom servers as JSON: {servers: [...], mine: bool}.
        #[qproperty(QString, blossom_json, cxx_name = "blossomJson", READ, NOTIFY = prefs_changed)]
        /// Wallet state and limits as JSON: {connected, balance, spentToday,
        /// max, daily, confirmAbove, amounts}.
        #[qproperty(QString, wallet_json, cxx_name = "walletJson", READ, NOTIFY = prefs_changed)]
        /// Your mutes as JSON: [{kind, value, label, private}] (refreshMutes()).
        #[qproperty(QString, mutes_json, cxx_name = "mutesJson", READ, NOTIFY = prefs_changed)]
        /// Profile tabs in your order: [{key, label, hidden, optional}].
        #[qproperty(QString, profile_tabs_json, cxx_name = "profileTabsJson", READ, NOTIFY = prefs_changed)]
        /// Sync decks and settings between your devices.
        #[qproperty(bool, sync_settings, cxx_name = "syncSettings", READ, NOTIFY = prefs_changed)]
        type Actions = super::ActionsRust;

        #[qsignal]
        fn changed(self: Pin<&mut Actions>);
        #[qsignal]
        #[cxx_name = "prefsChanged"]
        fn prefs_changed(self: Pin<&mut Actions>);
        #[qsignal]
        #[cxx_name = "bookmarksChanged"]
        fn bookmarks_changed(self: Pin<&mut Actions>);
        /// The raw JSON of an event, for Show JSON ("" if it couldn't be found).
        #[qsignal]
        #[cxx_name = "eventJsonReady"]
        fn event_json_ready(self: Pin<&mut Actions>, event_id: QString, json: QString);
        #[qsignal]
        #[cxx_name = "mentionsChanged"]
        fn mentions_changed(self: Pin<&mut Actions>);
        #[qsignal]
        #[cxx_name = "voiceLevelChanged"]
        fn voice_level_changed(self: Pin<&mut Actions>);
        /// Watch the microphone's level (for the recording meter). Samples
        /// never leave this computer; only a loudness number reaches the UI.
        /// Count what's new since you last looked into unreadNotifications.
        /// Reads the local store only.
        #[qinvokable]
        #[cxx_name = "checkNotifications"]
        fn check_notifications(self: Pin<&mut Actions>);
        /// You've looked at your notifications (the active account's).
        #[qinvokable]
        #[cxx_name = "sawNotifications"]
        fn saw_notifications(self: Pin<&mut Actions>);
        #[qinvokable]
        #[cxx_name = "startVoiceLevel"]
        fn start_voice_level(self: Pin<&mut Actions>);
        #[qinvokable]
        #[cxx_name = "stopVoiceLevel"]
        fn stop_voice_level(self: Pin<&mut Actions>);
        /// A post finished (successfully or not); `ok` says which.
        #[qsignal]
        fn finished(self: Pin<&mut Actions>, ok: bool);

        /// Post a note. `pow`: -1 = my default, 0 = off, n = n bits.
        /// `extras`: JSON {content_warning, emoji: [[code, url]]}.
        #[qinvokable]
        fn post(self: Pin<&mut Actions>, text: &QString, pow: i32, extras: &QString);
        /// Reply to the event with this hex id.
        #[qinvokable]
        fn reply(self: Pin<&mut Actions>, parent_id: &QString, text: &QString, pow: i32, extras: &QString);
        /// Publish a poll: JSON {question, options, multiple, hours, extras}.
        #[qinvokable]
        #[cxx_name = "postPoll"]
        fn post_poll(self: Pin<&mut Actions>, json: &QString);
        /// Publish a calendar event: JSON {title, description, all_day,
        /// start, end, tz, location}.
        #[qinvokable]
        #[cxx_name = "postEvent"]
        fn post_event(self: Pin<&mut Actions>, json: &QString);
        /// Emoji for the picker matching `query`: [{group, items: [{e, n}]}].
        #[qinvokable]
        #[cxx_name = "emojiJson"]
        fn emoji_json(self: &Actions, query: &QString) -> QString;
        /// Load your custom emoji into customEmojiJson.
        #[qinvokable]
        #[cxx_name = "loadCustomEmoji"]
        fn load_custom_emoji(self: Pin<&mut Actions>);
        /// Measure the picture cache into mediaCacheSize.
        #[qinvokable]
        #[cxx_name = "loadMediaCacheSize"]
        fn load_media_cache_size(self: Pin<&mut Actions>);
        /// Empty the picture cache (pictures download again as needed).
        #[qinvokable]
        #[cxx_name = "clearMediaCache"]
        fn clear_media_cache(self: Pin<&mut Actions>);
        /// Version, build and links for Settings › About.
        #[qinvokable]
        #[cxx_name = "buildInfoJson"]
        fn build_info_json(self: &Actions) -> QString;
        /// The interface size this run started with (1 = normal).
        #[qinvokable]
        #[cxx_name = "uiScaleAtLaunch"]
        fn ui_scale_at_launch(self: &Actions) -> f64;
        /// True when QT_SCALE_FACTOR was set outside Nevermore (it wins).
        #[qinvokable]
        #[cxx_name = "uiScaleFromEnv"]
        fn ui_scale_from_env(self: &Actions) -> bool;
        /// Start a new Nevermore that opens once this one has closed. On
        /// success the caller quits; false if it couldn't be started.
        #[qinvokable]
        fn restart(self: &Actions) -> bool;
        /// The time zone this computer is set to (IANA name), for events.
        #[qinvokable]
        #[cxx_name = "localTimeZone"]
        fn local_time_zone(self: &Actions) -> QString;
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
        /// Upload a local file (file:// URL) for the note being written.
        #[qinvokable]
        /// Attach a file, or several: a file URL or a JSON list of them.
        /// They upload one at a time (each upload asks your signer).
        fn attach(self: Pin<&mut Actions>, file_url: &QString);
        /// Attach what's on the clipboard (copied pictures or files) and
        /// start uploading it. False when there's nothing to attach, so the
        /// paste goes in as text.
        #[qinvokable]
        #[cxx_name = "pasteMedia"]
        fn paste_media(self: Pin<&mut Actions>) -> bool;
        /// Trending GIFs (empty query) or a search, into gifsJson.
        #[qinvokable]
        #[cxx_name = "searchGifs"]
        fn search_gifs(self: Pin<&mut Actions>, query: &QString);
        /// Attach a GIF picked from the results (linked, not uploaded).
        #[qinvokable]
        #[cxx_name = "addGif"]
        fn add_gif(self: Pin<&mut Actions>, url: &QString);
        #[qinvokable]
        #[cxx_name = "removeAttachment"]
        fn remove_attachment(self: Pin<&mut Actions>, index: i32);
        /// Look up the same file on the author's other Blossom servers;
        /// answers with fallbacksFound(url, json list).
        #[qinvokable]
        #[cxx_name = "findFallbacks"]
        fn find_fallbacks(self: Pin<&mut Actions>, url: &QString, pubkey: &QString);
        #[qsignal]
        #[cxx_name = "fallbacksFound"]
        fn fallbacks_found(self: Pin<&mut Actions>, url: QString, json: QString);
        #[qinvokable]
        #[cxx_name = "refreshBlossom"]
        fn refresh_blossom(self: Pin<&mut Actions>);
        #[qinvokable]
        #[cxx_name = "editBlossom"]
        fn edit_blossom(self: Pin<&mut Actions>, server: &QString, add: bool);
        /// Bookmark (privately) or un-bookmark a note.
        #[qinvokable]
        fn bookmark(self: Pin<&mut Actions>, event_id: &QString, add: bool);
        /// Read which notes are bookmarked into `bookmarks` (your signer
        /// decrypts the private ones; asked again only when the list changed).
        #[qinvokable]
        #[cxx_name = "loadBookmarks"]
        fn load_bookmarks(self: Pin<&mut Actions>);
        #[qinvokable]
        #[cxx_name = "refreshWallet"]
        fn refresh_wallet(self: Pin<&mut Actions>);
        /// Save a wallet connection (kept only in the OS keyring).
        #[qinvokable]
        #[cxx_name = "connectWallet"]
        fn connect_wallet(self: Pin<&mut Actions>, uri: &QString);
        #[qinvokable]
        #[cxx_name = "disconnectWallet"]
        fn disconnect_wallet(self: Pin<&mut Actions>);
        #[qinvokable]
        #[cxx_name = "setZapLimits"]
        fn set_zap_limits(self: Pin<&mut Actions>, max: i32, daily: i32, confirm_above: i32);
        /// A Lightning invoice for its card: {invoice, sats|null, description,
        /// expires_at, expired, network, qr, modules}, or "" if it isn't one.
        #[qinvokable]
        #[cxx_name = "readInvoice"]
        fn read_invoice(self: &Actions, invoice: &QString) -> QString;
        /// Pay an invoice from your wallet (the card asked you first).
        #[qinvokable]
        #[cxx_name = "payInvoice"]
        fn pay_invoice(self: Pin<&mut Actions>, invoice: &QString);
        /// Zap someone. Without `confirmed`, a large zap or a zap to a
        /// compromised account asks first (zapNeedsConfirmation).
        #[qinvokable]
        fn zap(
            self: Pin<&mut Actions>,
            pubkey: &QString,
            event_id: &QString,
            sats: i32,
            message: &QString,
            confirmed: bool,
        );
        #[qsignal]
        #[cxx_name = "zapNeedsConfirmation"]
        fn zap_needs_confirmation(
            self: Pin<&mut Actions>,
            pubkey: QString,
            event_id: QString,
            sats: i32,
            message: QString,
            reason: QString,
        );
        /// How a zap of `sats` to this note divides (its zap tags); answers
        /// with zapSplit: JSON [{name, sats}], empty array when it isn't split.
        #[qinvokable]
        #[cxx_name = "checkZapSplit"]
        fn check_zap_split(self: Pin<&mut Actions>, pubkey: &QString, event_id: &QString, sats: i32);
        #[qsignal]
        #[cxx_name = "zapSplit"]
        fn zap_split(self: Pin<&mut Actions>, event_id: QString, sats: i32, split_json: QString);
        /// Look up whether people you trust say these keys (hex, comma
        /// separated) were compromised; answers with keyWarning.
        #[qinvokable]
        #[cxx_name = "checkKeyWarning"]
        fn check_key_warning(self: Pin<&mut Actions>, pubkeys: &QString);
        /// The warning for `pubkeys` (empty if none).
        #[qsignal]
        #[cxx_name = "keyWarning"]
        fn key_warning(self: Pin<&mut Actions>, pubkeys: QString, warning: QString);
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
        /// Take an author off the "not spam" list.
        #[qinvokable]
        fn unsafelist(self: Pin<&mut Actions>, pubkey_hex: &QString);
        /// Use a relay again that was dropped this session for floods.
        #[qinvokable]
        #[cxx_name = "forgiveRelay"]
        fn forgive_relay(self: Pin<&mut Actions>, url: &QString);
        /// Where the composer records a voice note (a private folder in memory).
        #[qinvokable]
        #[cxx_name = "voiceRecordingUrl"]
        fn voice_recording_url(self: &Actions) -> QString;
        /// Post a recorded voice note; a reply when `parent_id` is set.
        #[qinvokable]
        #[cxx_name = "postVoice"]
        fn post_voice(self: Pin<&mut Actions>, url: &QString, duration_ms: i64, parent_id: &QString);
        /// Start an audio room you host (Nests); `roomStarted` follows.
        #[qinvokable]
        #[cxx_name = "startRoom"]
        fn start_room(
            self: Pin<&mut Actions>,
            title: &QString,
            summary: &QString,
            image: &QString,
            hashtags: &QString,
            starts: i64,
        );
        #[qsignal]
        #[cxx_name = "roomStarted"]
        fn room_started(self: Pin<&mut Actions>, address: QString);
        /// Delete a recording that won't be posted.
        #[qinvokable]
        #[cxx_name = "discardRecording"]
        fn discard_recording(self: &Actions, url: &QString);
        /// Add or remove a NIP-85 trust provider (rank cards for strangers).
        #[qinvokable]
        #[cxx_name = "setTrustProvider"]
        fn set_trust_provider(self: Pin<&mut Actions>, service: &QString, relay: &QString, add: bool);
        /// Ask TrustR to rank people from your point of view (or to refresh
        /// that): you're asked first, then your signer is.
        #[qinvokable]
        #[cxx_name = "askTrustr"]
        fn ask_trustr(self: &Actions);
        /// Refresh it by itself every so many days (0: don't).
        #[qinvokable]
        #[cxx_name = "setTrustrAuto"]
        fn set_trustr_auto(self: &Actions, every_days: i32);
        /// Look again for the ranking a request already sent should bring.
        #[qinvokable]
        #[cxx_name = "checkTrustr"]
        fn check_trustr(self: &Actions);
        /// Call off the request under way; the ranking you have stays.
        #[qinvokable]
        #[cxx_name = "cancelTrustr"]
        fn cancel_trustr(self: &Actions);
        /// Stop using TrustR, and forget its ranking here.
        #[qinvokable]
        #[cxx_name = "stopTrustr"]
        fn stop_trustr(self: &Actions);
        /// Look up which rank providers people you follow use (friendProvidersJson).
        #[qinvokable]
        #[cxx_name = "loadFriendProviders"]
        fn load_friend_providers(self: Pin<&mut Actions>);
        /// Load the Safety screen's lists into safetyJson.
        #[qinvokable]
        #[cxx_name = "refreshSafety"]
        fn refresh_safety(self: Pin<&mut Actions>);
        /// Show a notice (used by the UI for warnings).
        #[qinvokable]
        fn notify(self: Pin<&mut Actions>, text: &QString);
        #[qinvokable]
        #[cxx_name = "clearNotice"]
        fn clear_notice(self: Pin<&mut Actions>);
        /// Look up an event's JSON; `eventJsonReady` answers.
        #[qinvokable]
        #[cxx_name = "loadEventJson"]
        fn load_event_json(self: Pin<&mut Actions>, event_id: &QString);
        /// Send an event as it is to all your relays.
        #[qinvokable]
        #[cxx_name = "broadcastEvent"]
        fn broadcast_event(self: Pin<&mut Actions>, event_id: &QString);
        /// React to a note with this emoji (one of yours, or any emoji).
        #[qinvokable]
        fn react(self: Pin<&mut Actions>, event_id: &QString, emoji: &QString);
        /// Take back your reaction (its event id): a NIP-09 deletion.
        #[qinvokable]
        fn unreact(self: Pin<&mut Actions>, reaction_id: &QString);
        /// Ask relays to delete one of your own posts (NIP-09). It goes from
        /// here and from open columns at once.
        #[qinvokable]
        #[cxx_name = "deleteEvent"]
        fn delete_event(self: Pin<&mut Actions>, event_id: &QString);
        /// Save your reactions (a JSON array of up to six emoji).
        /// People to suggest while typing `@query`: local first, then (if
        /// allowed in Settings) search relays. Answers in mentionsJson.
        #[qinvokable]
        #[cxx_name = "suggestMentions"]
        fn suggest_mentions(self: Pin<&mut Actions>, query: &QString);
        #[qinvokable]
        #[cxx_name = "setMentionRelaySearch"]
        fn set_mention_relay_search(self: Pin<&mut Actions>, on: bool);
        #[qinvokable]
        #[cxx_name = "setReactions"]
        fn set_reactions(self: Pin<&mut Actions>, json: &QString);
        #[qinvokable]
        #[cxx_name = "setClientTag"]
        fn set_client_tag_pref(self: Pin<&mut Actions>, on: bool);
        #[qinvokable]
        #[cxx_name = "setPowBadgeMin"]
        fn set_pow_badge_min(self: Pin<&mut Actions>, bits: i32);
        #[qinvokable]
        #[cxx_name = "setPowPassesTrust"]
        fn set_pow_passes_trust(self: Pin<&mut Actions>, on: bool);
        #[qinvokable]
        #[cxx_name = "setMediaFromNetwork"]
        fn set_media_from_network(self: Pin<&mut Actions>, on: bool);
        #[qinvokable]
        #[cxx_name = "setAssistantPrefs"]
        fn set_assistant_prefs(
            self: Pin<&mut Actions>,
            backend: &QString,
            model: &QString,
            classifier_url: &QString,
            classifier_model: &QString,
        );
        /// Ask the local model one small question; the answer comes as a notice.
        #[qinvokable]
        #[cxx_name = "testClassifier"]
        fn test_classifier(self: Pin<&mut Actions>);
        /// Save profile tab order and hidden tabs (JSON arrays of keys).
        #[qinvokable]
        #[cxx_name = "setProfileTabs"]
        fn set_profile_tabs(self: Pin<&mut Actions>, order_json: &QString, hidden_json: &QString);
        #[qinvokable]
        #[cxx_name = "setSyncSettings"]
        fn set_sync_settings(self: Pin<&mut Actions>, on: bool);
        #[qinvokable]
        #[cxx_name = "setSpamFilter"]
        fn set_spam_filter(self: Pin<&mut Actions>, on: bool, threshold_percent: i32);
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
use nm_core::nostr_sdk::prelude::{EventId, PublicKey};
use nm_core::pow::{self, MiningJob};
use nm_core::{Core, CoreError, PowChoice, Published};

use crate::app;

#[derive(Default)]
pub struct ActionsRust {
    busy: bool,
    progress: QString,
    notice: QString,
    client_tag: bool,
    reactions_json: QString,
    pow_bits: i32,
    network_notifications: bool,
    pow_badge_min: i32,
    pow_passes_trust: bool,
    media_from_network: bool,
    mpv_available: bool,
    ai_backend: QString,
    ai_model: QString,
    classifier_url: QString,
    classifier_model: QString,
    spam_filter: bool,
    spam_threshold: i32,
    profile_tabs_json: QString,
    sync_settings: bool,
    hash_rate: f64,
    mutes_json: QString,
    people_json: QString,
    mentions_json: QString,
    voice_level: f64,
    custom_emoji_json: QString,
    media_cache_size: QString,
    mention_relay_search: bool,
    wallet_json: QString,
    attachments_json: QString,
    gifs_json: QString,
    safety_json: QString,
    friend_providers_json: QString,
    trustr_json: QString,
    /// Told about an old TrustR ranking already, this session.
    trustr_reminded: bool,
    uploading: bool,
    upload_status: QString,
    upload_name: QString,
    upload_fraction: f64,
    unread_notifications: i32,
    blossom_json: QString,
    bookmarks: QString,
    attachments: Vec<nm_core::Uploaded>,
    job: Option<MiningJob>,
}

fn pow_choice(pow: i32) -> PowChoice {
    match pow {
        p if p < 0 => PowChoice::Default,
        0 => PowChoice::Off,
        p => PowChoice::Bits(p.min(32) as u8),
    }
}

/// What to say when a publish finishes. Routine successes (posts, replies,
/// quotes, reactions, reposts…) say nothing: the result shows in the app.
/// Problems always say so, and a report is confirmed (nothing else shows it).
fn result_text(r: &Result<Published, CoreError>, verb: &str) -> String {
    match r {
        Ok(p) if p.accepted_by == 0 => format!("{verb}, but no relay accepted it yet. It's saved and will be retried."),
        Ok(_) if verb == "Reported" => verb.to_string(),
        Ok(_) => String::new(),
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

/// Every profile tab in your order, with whether you hid it.
fn profile_tabs_json(prefs: &nm_core::Prefs) -> String {
    use nm_core::profile_tabs::{TABS, arrange, label};
    let all: Vec<String> = TABS.iter().map(|(k, _, _)| k.to_string()).collect();
    let ordered = arrange(&all, &prefs.profile_tab_order, &[]);
    let v: Vec<serde_json::Value> = ordered
        .iter()
        .map(|k| {
            serde_json::json!({
                "key": k,
                "label": label(k),
                "hidden": prefs.profile_tabs_hidden.contains(k),
                "optional": TABS.iter().any(|(t, _, o)| t == k && *o),
            })
        })
        .collect();
    serde_json::to_string(&v).unwrap_or_default()
}

/// The microphone, open only while a voice note is being recorded.
static VOICE_LEVEL: std::sync::Mutex<Option<(nm_nests::device::Microphone, tokio::task::AbortHandle)>> =
    std::sync::Mutex::new(None);

/// Put the bookmarked ids where QML reads them (only if they changed).
async fn show_bookmarks(core: &Arc<Core>, qt: &cxx_qt::CxxQtThread<qobject::Actions>) {
    let Ok(ids) = core.bookmarks().await else { return };
    let mut ids: Vec<String> = ids.iter().map(|id| id.to_hex()).collect();
    ids.sort();
    let ids = QString::from(ids.join(" ").as_str());
    let _ = qt.queue(move |mut this| {
        if this.bookmarks != ids {
            this.as_mut().rust_mut().bookmarks = ids;
            this.bookmarks_changed();
        }
    });
}

impl qobject::Actions {
    pub fn check_zap_split(self: Pin<&mut Self>, pubkey: &QString, event_id: &QString, sats: i32) {
        let (Ok(recipient), Ok(event)) =
            (PublicKey::from_hex(&pubkey.to_string()), EventId::from_hex(&event_id.to_string()))
        else {
            return;
        };
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        let asked = event_id.clone();
        app::spawn(async move {
            let target =
                nm_core::ZapTarget { recipient, event: Some(event), sats: sats.max(0) as u64, message: String::new() };
            let parts = core.zap_recipients(&target).await;
            let split: Vec<serde_json::Value> = if parts.len() == 1 && parts[0].0 == recipient {
                Vec::new()
            } else {
                let who: Vec<PublicKey> = parts.iter().map(|p| p.0).collect();
                let names: std::collections::HashMap<PublicKey, String> = core
                    .profiles(&who)
                    .await
                    .iter()
                    .filter_map(|p| nm_core::display_name(p).map(|n| (p.pubkey, n)))
                    .collect();
                parts
                    .iter()
                    .map(|(pk, s)| {
                        let name = names.get(pk).cloned().unwrap_or_else(|| format!("{}…", &pk.to_hex()[..10]));
                        serde_json::json!({"name": name, "sats": s})
                    })
                    .collect()
            };
            let json = serde_json::to_string(&split).unwrap_or_default();
            let _ = qt.queue(move |this| this.zap_split(asked, sats, QString::from(&json)));
        });
    }

    pub fn check_key_warning(self: Pin<&mut Self>, pubkeys: &QString) {
        let asked = pubkeys.clone();
        let keys: Vec<PublicKey> =
            pubkeys.to_string().split(',').filter_map(|h| PublicKey::from_hex(h.trim()).ok()).collect();
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut warning = String::new();
            for k in &keys {
                if let Some(w) = core.key_warning(k).await {
                    warning = w;
                    break;
                }
            }
            let _ = qt.queue(move |this| this.key_warning(asked, QString::from(warning.as_str())));
        });
    }

    fn apply_prefs(mut self: Pin<&mut Self>, prefs: &nm_core::Prefs) {
        {
            let mut r = self.as_mut().rust_mut();
            r.client_tag = prefs.client_tag;
            r.mention_relay_search = prefs.mention_relay_search;
            r.reactions_json = QString::from(&serde_json::to_string(&prefs.reactions).unwrap_or_default());
            r.pow_bits = prefs.pow_bits as i32;
            r.network_notifications = prefs.notifications_network_only;
            r.pow_badge_min = prefs.pow_badge_min as i32;
            r.pow_passes_trust = prefs.pow_passes_trust;
            r.media_from_network = prefs.media_from_network;
            r.mpv_available = crate::media_cache::mpv_available();
            r.ai_backend = QString::from(&prefs.ai_backend);
            r.ai_model = QString::from(&prefs.ai_model);
            r.classifier_url = QString::from(&prefs.classifier_url);
            r.classifier_model = QString::from(&prefs.classifier_model);
            r.spam_filter = prefs.nspam_enabled;
            r.spam_threshold = (prefs.nspam_threshold * 100.0).round() as i32;
            r.profile_tabs_json = QString::from(&profile_tabs_json(prefs));
            r.sync_settings = prefs.sync_settings;
        }
        self.prefs_changed();
    }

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
            // A panic inside the task must not leave the app stuck "busy".
            let result = match tokio::spawn(task(core, job)).await {
                Ok(result) => result,
                Err(e) => {
                    tracing::error!("action task failed: {e}");
                    Err(CoreError::Publish("something went wrong inside Nevermore (details in the log)".into()))
                }
            };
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

    pub fn post(mut self: Pin<&mut Self>, text: &QString, pow: i32, extras: &QString) {
        let text = text.to_string();
        if text.trim().is_empty() && self.attachments.is_empty() {
            return;
        }
        let extras: nm_core::PostExtras = serde_json::from_str(&extras.to_string()).unwrap_or_default();
        let choice = pow_choice(pow);
        let media = std::mem::take(&mut self.as_mut().rust_mut().attachments);
        self.as_mut().rust_mut().attachments_json = QString::from("[]");
        self.run(
            "Posted",
            pow != 0,
            move |core, job| async move { core.post(&text, &media, &extras, choice, job).await },
        );
    }

    pub fn reply(mut self: Pin<&mut Self>, parent_id: &QString, text: &QString, pow: i32, extras: &QString) {
        let text = text.to_string();
        let Ok(parent) = EventId::from_hex(&parent_id.to_string()) else { return };
        if text.trim().is_empty() && self.attachments.is_empty() {
            return;
        }
        let extras: nm_core::PostExtras = serde_json::from_str(&extras.to_string()).unwrap_or_default();
        let choice = pow_choice(pow);
        let media = std::mem::take(&mut self.as_mut().rust_mut().attachments);
        self.as_mut().rust_mut().attachments_json = QString::from("[]");
        self.run("Replied", pow != 0, move |core, job| async move {
            core.reply_with(&parent, &text, &media, &extras, choice, job).await
        });
    }

    pub fn post_poll(self: Pin<&mut Self>, json: &QString) {
        let draft: nm_core::PollDraft = match serde_json::from_str(&json.to_string()) {
            Ok(d) => d,
            Err(_) => return,
        };
        self.run("Poll posted", false, move |core, _| async move { core.create_poll(&draft).await });
    }

    pub fn post_event(self: Pin<&mut Self>, json: &QString) {
        let draft: nm_core::EventDraft = match serde_json::from_str(&json.to_string()) {
            Ok(d) => d,
            Err(_) => return,
        };
        self.run("Event posted", false, move |core, _| async move { core.create_calendar_event(&draft).await });
    }

    pub fn check_notifications(self: Pin<&mut Self>) {
        self.count_notifications(false);
    }

    pub fn saw_notifications(self: Pin<&mut Self>) {
        self.count_notifications(true);
    }

    fn count_notifications(self: Pin<&mut Self>, saw: bool) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            if saw && let Some(me) = core.account().await {
                core.mark_notices_seen(&me, nm_core::nostr_sdk::prelude::Timestamp::now()).await;
            }
            let n = core.unread_notices().await as i32;
            let _ = qt.queue(move |mut this| {
                if this.unread_notifications != n {
                    this.as_mut().rust_mut().unread_notifications = n;
                    this.changed();
                }
            });
        });
    }

    pub fn start_voice_level(self: Pin<&mut Self>) {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<f32>>(64);
        let mic = match nm_nests::device::Microphone::open(tx) {
            Ok(m) => m,
            Err(e) => {
                tracing::info!("no level meter: {e}");
                return;
            }
        };
        let qt = self.qt_thread();
        let task = app::spawn(async move {
            // About 20 updates a second: the loudest chunk in each window.
            let (mut peak, mut last) = (0.0f32, std::time::Instant::now());
            while let Some(chunk) = rx.recv().await {
                if chunk.is_empty() {
                    continue;
                }
                let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt();
                peak = peak.max(rms);
                if last.elapsed() >= std::time::Duration::from_millis(50) {
                    // -55 dB (quiet room) .. -5 dB (loud voice) -> 0..1.
                    let db = 20.0 * peak.max(1e-6).log10();
                    let level = ((db + 55.0) / 50.0).clamp(0.0, 1.0) as f64;
                    let _ = qt.queue(move |mut this| {
                        this.as_mut().rust_mut().voice_level = level;
                        this.voice_level_changed();
                    });
                    peak = 0.0;
                    last = std::time::Instant::now();
                }
            }
        });
        if let Some((_, old)) = VOICE_LEVEL.lock().unwrap_or_else(|p| p.into_inner()).replace((mic, task)) {
            old.abort();
        }
    }

    pub fn stop_voice_level(mut self: Pin<&mut Self>) {
        // Dropping the microphone closes it.
        if let Some((mic, task)) = VOICE_LEVEL.lock().unwrap_or_else(|p| p.into_inner()).take() {
            drop(mic);
            task.abort();
        }
        self.as_mut().rust_mut().voice_level = 0.0;
        self.voice_level_changed();
    }

    pub fn emoji_json(&self, query: &QString) -> QString {
        QString::from(nm_view::emoji::search(&query.to_string()).to_string().as_str())
    }

    pub fn load_custom_emoji(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let list: Vec<serde_json::Value> = core
                .my_custom_emoji()
                .await
                .into_iter()
                .map(|(code, url, set)| serde_json::json!({ "code": code, "url": url, "set": set }))
                .collect();
            let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().custom_emoji_json = QString::from(json.as_str());
                this.changed();
            });
        });
    }

    pub fn load_media_cache_size(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let dir = core.data_dir().to_path_buf();
            let bytes = tokio::task::spawn_blocking(move || crate::media_cache::size(&dir)).await.unwrap_or(0);
            let text = human_size(bytes);
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().media_cache_size = QString::from(text.as_str());
                this.changed();
            });
        });
    }

    pub fn clear_media_cache(mut self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        crate::media_cache::clear();
        self.as_mut().rust_mut().media_cache_size = QString::from("Clearing…");
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            // Each cache empties itself on its own thread; then sweep up
            // anything left by caches not running yet.
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            let dir = crate::media_cache::dir(core.data_dir());
            let data = core.data_dir().to_path_buf();
            let bytes = tokio::task::spawn_blocking(move || {
                fn sweep(p: &std::path::Path) {
                    let Ok(entries) = std::fs::read_dir(p) else { return };
                    for e in entries.flatten() {
                        match e.file_type() {
                            Ok(t) if t.is_dir() => sweep(&e.path()),
                            Ok(_) => {
                                let _ = std::fs::remove_file(e.path());
                            }
                            Err(_) => {}
                        }
                    }
                }
                sweep(&dir);
                crate::media_cache::size(&data)
            })
            .await
            .unwrap_or(0);
            let text = human_size(bytes);
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().media_cache_size = QString::from(text.as_str());
                this.as_mut().rust_mut().notice = QString::from("Picture cache cleared");
                this.changed();
            });
        });
    }

    pub fn ui_scale_at_launch(&self) -> f64 {
        crate::ui_scale::launch_scale()
    }

    pub fn ui_scale_from_env(&self) -> bool {
        crate::ui_scale::from_env()
    }

    pub fn restart(&self) -> bool {
        match crate::ui_scale::spawn_replacement() {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!("couldn't restart Nevermore: {e}");
                false
            }
        }
    }

    pub fn build_info_json(&self) -> QString {
        let data = nm_core::Paths::default_for_user().map(|p| p.data.display().to_string()).unwrap_or_default();
        let json = serde_json::json!({
            "name": "Nevermore",
            "version": env!("CARGO_PKG_VERSION"),
            "build": env!("NEVERMORE_COMMIT"),
            "date": env!("NEVERMORE_BUILD_DATE"),
            "platform": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            "license": env!("CARGO_PKG_LICENSE"),
            "repo": "https://github.com/derekross/nevermore",
            "data": data,
        });
        QString::from(json.to_string().as_str())
    }

    pub fn local_time_zone(&self) -> QString {
        // TZ if set, else the zoneinfo /etc/localtime points into.
        let tz = std::env::var("TZ")
            .ok()
            .map(|t| t.trim_start_matches(':').to_string())
            .filter(|t| t.contains('/'))
            .or_else(|| {
                std::fs::read_link("/etc/localtime")
                    .ok()
                    .and_then(|p| p.to_string_lossy().split("zoneinfo/").nth(1).map(String::from))
            })
            .unwrap_or_default();
        QString::from(tz.as_str())
    }

    /// React with your first reaction (`f`, or a click).
    pub fn like(self: Pin<&mut Self>, event_id: &QString) {
        let Ok(id) = EventId::from_hex(&event_id.to_string()) else { return };
        self.run("Reacted", false, move |core, _| async move {
            let first = core.prefs().await.reactions.into_iter().next().unwrap_or_else(|| "+".into());
            core.react(&id, &first).await
        });
    }

    pub fn react(self: Pin<&mut Self>, event_id: &QString, emoji: &QString) {
        let Ok(id) = EventId::from_hex(&event_id.to_string()) else { return };
        let emoji = emoji.to_string().trim().to_string();
        if !nm_core::valid_reaction(&emoji) {
            return;
        }
        self.run("Reacted", false, move |core, _| async move { core.react(&id, &emoji).await });
    }

    pub fn unreact(self: Pin<&mut Self>, reaction_id: &QString) {
        let Ok(id) = EventId::from_hex(&reaction_id.to_string()) else { return };
        self.run("Took back your reaction", false, move |core, _| async move { core.unreact(&id).await });
    }

    pub fn delete_event(self: Pin<&mut Self>, event_id: &QString) {
        let Ok(id) = EventId::from_hex(&event_id.to_string()) else { return };
        self.run("Asked relays to delete it", false, move |core, _| async move { core.delete_own(&[id]).await });
    }

    pub fn suggest_mentions(self: Pin<&mut Self>, query: &QString) {
        let query = query.to_string();
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        let remote = self.mention_relay_search;
        app::spawn(async move {
            let send = |items: Vec<nm_core::MentionCandidate>| {
                let list: Vec<serde_json::Value> = items
                    .iter()
                    .map(|c| {
                        serde_json::json!({
                            "pubkey": c.pubkey.to_hex(), "name": c.name, "nip05": c.nip05,
                            "picture": c.picture, "uri": c.uri, "follow": c.follow,
                        })
                    })
                    .collect();
                let json = serde_json::json!({ "query": query, "items": list }).to_string();
                let _ = qt.queue(move |mut this| {
                    this.as_mut().rust_mut().mentions_json = QString::from(json.as_str());
                    this.mentions_changed();
                });
            };
            // What's stored answers at once; relays only if that's thin.
            let local = core.mention_candidates(&query, 6, false).await;
            let thin = local.len() < 4;
            send(local);
            if remote && thin && query.trim().chars().count() >= 2 {
                send(core.mention_candidates(&query, 6, true).await);
            }
        });
    }

    pub fn set_mention_relay_search(self: Pin<&mut Self>, on: bool) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.mention_relay_search = on;
            let _ = core.set_prefs(prefs).await;
            let prefs = core.prefs().await;
            let _ = qt.queue(move |this| this.apply_prefs(&prefs));
        });
    }

    pub fn set_reactions(self: Pin<&mut Self>, json: &QString) {
        let Ok(list) = serde_json::from_str::<Vec<String>>(&json.to_string()) else { return };
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.reactions = list;
            let result = core.set_prefs(prefs).await;
            let prefs = core.prefs().await;
            let _ = qt.queue(move |mut this| {
                if let Err(e) = result {
                    this.as_mut().rust_mut().notice = QString::from(e.to_string().as_str());
                    this.as_mut().changed();
                }
                this.apply_prefs(&prefs);
            });
        });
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

    fn attachments_changed(mut self: Pin<&mut Self>) {
        let list: Vec<serde_json::Value> = self
            .attachments
            .iter()
            .map(|a| serde_json::json!({ "url": a.url, "mime": a.mime, "size": a.size, "mirrors": a.mirrors.len() }))
            .collect();
        self.as_mut().rust_mut().attachments_json =
            QString::from(serde_json::to_string(&list).unwrap_or_default().as_str());
        self.changed();
    }

    pub fn paste_media(self: Pin<&mut Self>) -> bool {
        let Some(data) = app::get().data_dir.clone() else { return false };
        let files = crate::clipboard::media(&data);
        if files == "[]" || files.is_empty() {
            return false;
        }
        if self.uploading {
            // Still sending the last one: say so rather than pasting a path.
            let mut this = self;
            this.as_mut().rust_mut().notice = QString::from("Wait for the upload to finish, then paste again");
            this.as_mut().changed();
            return true;
        }
        self.attach(&QString::from(files.as_str()));
        true
    }

    pub fn attach(mut self: Pin<&mut Self>, file_url: &QString) {
        let raw = file_url.to_string();
        let urls: Vec<String> =
            if raw.trim_start().starts_with('[') { serde_json::from_str(&raw).unwrap_or_default() } else { vec![raw] };
        let paths: Vec<String> = urls
            .iter()
            .map(|u| percent_decode(u.strip_prefix("file://").unwrap_or(u)))
            .filter(|p| !p.is_empty())
            .collect();
        if paths.is_empty() || self.uploading {
            return;
        }
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().uploading = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        let total = paths.len();
        app::spawn(async move {
            let (mut done, mut failed): (usize, Vec<String>) = (0, Vec::new());
            for (i, path) in paths.into_iter().enumerate() {
                let name = std::path::Path::new(&path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let progress = nm_core::UploadProgress::new();
                // Progress for the UI, four times a second.
                let ticker = {
                    let (qt, progress, name) = (qt.clone(), progress.clone(), name.clone());
                    app::spawn(async move {
                        loop {
                            let fraction = progress.fraction().unwrap_or(-1.0);
                            let stage = match progress.stage() {
                                nm_core::UploadStage::Preparing => "Preparing",
                                nm_core::UploadStage::Signing => "Waiting for your signer",
                                nm_core::UploadStage::Uploading => "Uploading",
                                nm_core::UploadStage::Mirroring => "Copying to your other servers",
                            };
                            let count = if total > 1 { format!(" ({} of {total})", i + 1) } else { String::new() };
                            let pct = if fraction >= 0.0 {
                                format!(" {}%", (fraction * 100.0).round())
                            } else {
                                String::new()
                            };
                            let status = format!("{stage}{pct}{count}");
                            let name = name.clone();
                            if qt
                                .queue(move |mut this| {
                                    {
                                        let mut r = this.as_mut().rust_mut();
                                        r.upload_status = QString::from(status.as_str());
                                        r.upload_name = QString::from(name.as_str());
                                        r.upload_fraction = fraction;
                                    }
                                    this.changed();
                                })
                                .is_err()
                            {
                                break;
                            }
                            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                        }
                    })
                };
                let result = match tokio::fs::read(&path).await {
                    Ok(bytes) if bytes.len() <= 100 * 1024 * 1024 => {
                        let (core, name, progress) = (core.clone(), name.clone(), progress.clone());
                        guarded(async move { core.upload_tracked(bytes, &name, &progress).await })
                            .await
                            .map_err(|e| e.to_string())
                    }
                    Ok(_) => Err("it's over 100 MB".to_string()),
                    Err(e) => Err(format!("couldn't read it: {e}")),
                };
                ticker.abort();
                match result {
                    Ok(up) => {
                        done += 1;
                        let _ = qt.queue(move |mut this| {
                            this.as_mut().rust_mut().attachments.push(up);
                            this.attachments_changed();
                        });
                    }
                    Err(e) => failed.push(format!("{name}: {e}")),
                }
            }
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().uploading = false;
                this.as_mut().rust_mut().upload_status = QString::default();
                this.as_mut().rust_mut().upload_name = QString::default();
                this.as_mut().rust_mut().upload_fraction = -1.0;
                let msg = match (done, failed.len()) {
                    (_, 0) if total == 1 => "Uploaded".to_string(),
                    (_, 0) => format!("Uploaded {done} files"),
                    (0, _) if total == 1 => format!("Couldn't upload {}", failed[0]),
                    (0, _) => format!("Couldn't upload them ({})", failed.join("; ")),
                    _ => format!("Uploaded {done} of {total}. Couldn't upload {}", failed.join("; ")),
                };
                this.as_mut().rust_mut().notice = QString::from(msg.as_str());
                this.changed();
            });
        });
    }

    pub fn search_gifs(mut self: Pin<&mut Self>, query: &QString) {
        let query = query.to_string();
        let loading = serde_json::json!({ "query": query, "loading": true, "gifs": [] }).to_string();
        self.as_mut().rust_mut().gifs_json = QString::from(&loading);
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = nm_core::gifs::search(&query).await;
            let json = match result {
                Ok(gifs) => serde_json::json!({ "query": query, "loading": false, "gifs": gifs }),
                Err(e) => serde_json::json!({ "query": query, "loading": false, "error": e.to_string(), "gifs": [] }),
            }
            .to_string();
            let _ = qt.queue(move |mut this| {
                // Only the latest search counts.
                let current: serde_json::Value = serde_json::from_str(&this.gifs_json.to_string()).unwrap_or_default();
                if current.get("query").and_then(|q| q.as_str()) != Some(query.as_str()) {
                    return;
                }
                this.as_mut().rust_mut().gifs_json = QString::from(&json);
                this.changed();
            });
        });
    }

    pub fn add_gif(mut self: Pin<&mut Self>, url: &QString) {
        let Some(gif) = nm_core::gifs::attachment(&url.to_string()) else { return };
        if self.attachments.iter().any(|a| a.url == gif.url) || self.attachments.len() >= 8 {
            return;
        }
        self.as_mut().rust_mut().attachments.push(gif);
        self.attachments_changed();
    }

    pub fn remove_attachment(mut self: Pin<&mut Self>, index: i32) {
        if index >= 0 && (index as usize) < self.attachments.len() {
            self.as_mut().rust_mut().attachments.remove(index as usize);
        }
        self.attachments_changed();
    }

    pub fn find_fallbacks(self: Pin<&mut Self>, url: &QString, pubkey: &QString) {
        let (url, pubkey) = (url.to_string(), pubkey.to_string());
        let Ok(author) = nm_core::nostr_sdk::prelude::PublicKey::from_hex(&pubkey) else { return };
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let list = core.blossom_fallbacks(&url, &author).await;
            let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
            let _ = qt.queue(move |this| {
                this.fallbacks_found(QString::from(url.as_str()), QString::from(json.as_str()));
            });
        });
    }

    pub fn refresh_blossom(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let (servers, mine) = core.blossom_servers().await;
            let json = serde_json::json!({ "servers": servers, "mine": mine }).to_string();
            let _ = qt.queue(move |mut this| {
                // Asked every couple of seconds while Settings is open, and
                // this signal is the one every preference notifies with:
                // only when the list really changed.
                let json = QString::from(json.as_str());
                if this.blossom_json != json {
                    this.as_mut().rust_mut().blossom_json = json;
                    this.prefs_changed();
                }
            });
        });
    }

    pub fn edit_blossom(mut self: Pin<&mut Self>, server: &QString, add: bool) {
        let server = server.to_string();
        let verb = if add { "Added server" } else { "Removed server" };
        self.as_mut().run(verb, false, move |core, _| async move { core.edit_blossom_servers(&server, add).await });
    }

    pub fn bookmark(mut self: Pin<&mut Self>, event_id: &QString, add: bool) {
        let Ok(id) = EventId::from_hex(&event_id.to_string()) else { return };
        let verb = if add { "Saved the bookmark" } else { "Removed the bookmark" };
        let qt = self.qt_thread();
        self.as_mut().run(verb, false, move |core, _| async move {
            let done = core.set_bookmarked(id, add, true).await;
            // What the menus show follows what the list now holds.
            show_bookmarks(&core, &qt).await;
            done
        });
    }

    pub fn load_bookmarks(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move { show_bookmarks(&core, &qt).await });
    }

    pub fn refresh_wallet(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let info = core.wallet_info().await;
            let json = wallet_json(&core, &info).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().wallet_json = QString::from(json.as_str());
                this.prefs_changed();
            });
        });
    }

    pub fn connect_wallet(mut self: Pin<&mut Self>, uri: &QString) {
        let uri = zeroize::Zeroizing::new(uri.to_string());
        let Some(core) = app::core() else { return };
        self.as_mut().set_state(true, "Checking the wallet…", None);
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = guarded({
                let (core, uri) = (core.clone(), uri.clone());
                async move { core.connect_wallet(&uri).await }
            })
            .await;
            let json = match &result {
                Ok(info) => Some(wallet_json(&core, info).await),
                Err(_) => None,
            };
            let _ = qt.queue(move |mut this| {
                let text = match &result {
                    Ok(_) => "Wallet connected".to_string(),
                    Err(e) => e.to_string(),
                };
                if let Some(json) = json {
                    this.as_mut().rust_mut().wallet_json = QString::from(json.as_str());
                }
                this.as_mut().set_state(false, "", Some(&text));
                this.prefs_changed();
            });
        });
    }

    pub fn disconnect_wallet(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.disconnect_wallet().await;
            let _ = qt.queue(move |mut this| {
                let text = match result {
                    Ok(()) => "Wallet disconnected".to_string(),
                    Err(e) => e.to_string(),
                };
                this.as_mut().set_state(false, "", Some(&text));
                this.refresh_wallet();
            });
        });
    }

    pub fn set_zap_limits(self: Pin<&mut Self>, max: i32, daily: i32, confirm_above: i32) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.zap_max_sats = max.max(1) as u64;
            prefs.zap_daily_sats = daily.max(1) as u64;
            prefs.zap_confirm_above = confirm_above.max(0) as u64;
            let _ = core.set_prefs(prefs).await;
            let _ = qt.queue(|this| this.refresh_wallet());
        });
    }

    pub fn zap(
        mut self: Pin<&mut Self>,
        pubkey: &QString,
        event_id: &QString,
        sats: i32,
        message: &QString,
        confirmed: bool,
    ) {
        use nm_core::nostr_sdk::prelude::PublicKey;
        let Ok(recipient) = PublicKey::from_hex(&pubkey.to_string()) else { return };
        let event = EventId::from_hex(&event_id.to_string()).ok();
        if sats <= 0 || self.busy {
            return;
        }
        let Some(core) = app::core() else { return };
        let target = nm_core::ZapTarget { recipient, event, sats: sats as u64, message: message.to_string() };
        let (pk, id, msg) = (pubkey.clone(), event_id.clone(), message.clone());
        self.as_mut().set_state(true, "Zapping…", None);
        let qt = self.qt_thread();
        app::spawn(async move {
            if !confirmed && let Some(reason) = core.zap_warning(&target).await {
                let _ = qt.queue(move |mut this| {
                    this.as_mut().set_state(false, "", None);
                    this.zap_needs_confirmation(pk, id, sats, msg, QString::from(reason.as_str()));
                });
                return;
            }
            let result = guarded({
                let core = core.clone();
                async move { core.zap(target).await }
            })
            .await;
            let info = core.wallet_info().await;
            let json = wallet_json(&core, &info).await;
            let _ = qt.queue(move |mut this| {
                let text = match result {
                    Ok(n) => format!("Zapped {n} sats"),
                    Err(e) => e.to_string(),
                };
                this.as_mut().rust_mut().wallet_json = QString::from(json.as_str());
                this.as_mut().set_state(false, "", Some(&text));
                this.prefs_changed();
            });
        });
    }

    pub fn read_invoice(&self, invoice: &QString) -> QString {
        let Some(inv) = nm_core::invoice::decode(&invoice.to_string()) else { return QString::default() };
        let now = nm_core::nostr_sdk::prelude::Timestamp::now().as_secs();
        // Wallets scan uppercase invoices as a denser QR code.
        let (qr, modules) =
            crate::qr::svg_path(&format!("lightning:{}", inv.invoice.to_uppercase())).unwrap_or_default();
        let json = serde_json::json!({
            "invoice": inv.invoice,
            "sats": inv.msats.map(|m| m / 1000),
            "description": inv.description,
            "expires_at": inv.expires_at,
            "expired": inv.expired(now),
            "network": inv.network,
            "qr": qr,
            "modules": modules,
        });
        QString::from(json.to_string().as_str())
    }

    pub fn pay_invoice(mut self: Pin<&mut Self>, invoice: &QString) {
        if self.busy {
            return;
        }
        let Some(core) = app::core() else { return };
        let invoice = invoice.to_string();
        self.as_mut().set_state(true, "Paying…", None);
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = guarded({
                let core = core.clone();
                async move { core.pay_invoice(&invoice).await }
            })
            .await;
            let info = core.wallet_info().await;
            let json = wallet_json(&core, &info).await;
            let _ = qt.queue(move |mut this| {
                let text = match result {
                    Ok(n) => format!("Paid {n} sats"),
                    Err(e) => e.to_string(),
                };
                this.as_mut().rust_mut().wallet_json = QString::from(json.as_str());
                this.as_mut().set_state(false, "", Some(&text));
                this.prefs_changed();
            });
        });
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
        let qt = self.qt_thread();
        app::spawn(async move {
            core.safelist(pk).await;
            let _ = qt.queue(|this| this.refresh_safety());
        });
    }

    pub fn unsafelist(self: Pin<&mut Self>, pubkey_hex: &QString) {
        let Ok(pk) = nm_core::nostr_sdk::prelude::PublicKey::from_hex(&pubkey_hex.to_string()) else { return };
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            core.unsafelist(pk).await;
            let _ = qt.queue(|this| this.refresh_safety());
        });
    }

    pub fn forgive_relay(self: Pin<&mut Self>, url: &QString) {
        let url = url.to_string();
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            core.forgive_relay(&url).await;
            let _ = qt.queue(|this| this.refresh_safety());
        });
    }

    /// `starts`: unix seconds, or 0 for now.
    pub fn start_room(
        mut self: Pin<&mut Self>,
        title: &QString,
        summary: &QString,
        image: &QString,
        hashtags: &QString,
        starts: i64,
    ) {
        let (title, summary) = (title.to_string(), summary.to_string());
        let options = nm_core::nests::RoomOptions {
            image: image.to_string(),
            hashtags: hashtags.to_string(),
            starts: (starts > 0).then_some(starts as u64),
        };
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.create_room(&title, &summary, &options).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().busy = false;
                match result {
                    Ok((room, _)) => {
                        this.as_mut().changed();
                        this.room_started(QString::from(room.address.as_str()));
                    }
                    Err(e) => {
                        this.as_mut().rust_mut().notice =
                            QString::from(format!("Couldn't start the room: {e}").as_str());
                        this.changed();
                    }
                }
            });
        });
    }

    pub fn discard_recording(&self, url: &QString) {
        let raw = url.to_string();
        let path = std::path::PathBuf::from(raw.strip_prefix("file://").unwrap_or(&raw));
        if crate::messages::in_private_dir(&path) {
            let _ = std::fs::remove_file(path);
        }
    }

    pub fn voice_recording_url(&self) -> QString {
        crate::messages::new_recording_url("m4a")
    }

    pub fn post_voice(self: Pin<&mut Self>, url: &QString, duration_ms: i64, parent_id: &QString) {
        let raw = url.to_string();
        let path = std::path::PathBuf::from(raw.strip_prefix("file://").unwrap_or(&raw));
        // Only recordings this app made, from its private folder.
        if !crate::messages::in_private_dir(&path) {
            return;
        }
        let parent = EventId::from_hex(&parent_id.to_string()).ok();
        let secs = (duration_ms.max(0) as u64).div_ceil(1000);
        self.run(
            if parent.is_some() { "Sent your voice reply" } else { "Posted your voice note" },
            false,
            move |core, _| async move {
                let name =
                    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "voice.m4a".into());
                let bytes = tokio::fs::read(&path)
                    .await
                    .map_err(|e| nm_core::CoreError::Publish(format!("couldn't read the recording: {e}")))?;
                // The waveform (and the real length) from the recording itself.
                let ext = name.rsplit('.').next().unwrap_or("m4a").to_string();
                let copy = bytes.clone();
                let shape =
                    tokio::task::spawn_blocking(move || nm_core::waveform::waveform(copy, &ext)).await.ok().flatten();
                let (bars, secs) = match shape {
                    Some((bars, s)) => (bars, (s.ceil() as u64).max(1)),
                    None => (Vec::new(), secs),
                };
                let result = core.post_voice(bytes, &name, secs, &bars, parent.as_ref()).await;
                // The recording isn't kept either way.
                let _ = tokio::fs::remove_file(&path).await;
                result
            },
        );
    }

    pub fn load_friend_providers(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let found = core.friends_trust_providers().await;
            let people: Vec<PublicKey> = found.iter().flat_map(|(_, u)| u.iter().copied()).collect();
            let names: std::collections::HashMap<PublicKey, String> = core
                .profiles(&people)
                .await
                .iter()
                .filter_map(|p| nm_core::display_name(p).map(|n| (p.pubkey, n)))
                .collect();
            let list: Vec<serde_json::Value> = found
                .iter()
                .map(|(p, users)| {
                    let named: Vec<String> = users
                        .iter()
                        .take(3)
                        .map(|u| names.get(u).cloned().unwrap_or_else(|| format!("{}…", &u.to_hex()[..8])))
                        .collect();
                    serde_json::json!({"service": p.service, "relay": p.relay, "users": named, "count": users.len()})
                })
                .collect();
            let json = serde_json::to_string(&list).unwrap_or_default();
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().friend_providers_json = QString::from(&json);
                this.changed();
            });
        });
    }

    // How each of these goes arrives as `CoreEvent::TrustrChanged`.
    pub fn ask_trustr(&self) {
        let Some(core) = app::core() else { return };
        app::spawn(async move {
            if let Err(e) = core.ask_trustr().await {
                tracing::info!("no TrustR request: {e}");
            }
        });
    }

    pub fn set_trustr_auto(&self, every_days: i32) {
        let Some(core) = app::core() else { return };
        app::spawn(async move {
            let every = u32::try_from(every_days).ok().filter(|d| *d > 0);
            if let Err(e) = core.set_trustr_auto(every).await {
                tracing::warn!("couldn't change when TrustR refreshes: {e}");
            }
        });
    }

    pub fn check_trustr(&self) {
        let Some(core) = app::core() else { return };
        app::spawn(async move { core.check_trustr().await });
    }

    pub fn cancel_trustr(&self) {
        let Some(core) = app::core() else { return };
        app::spawn(async move {
            if let Err(e) = core.cancel_trustr().await {
                tracing::warn!("couldn't call off the TrustR request: {e}");
            }
        });
    }

    pub fn stop_trustr(&self) {
        let Some(core) = app::core() else { return };
        app::spawn(async move {
            if let Err(e) = core.stop_trustr().await {
                tracing::warn!("couldn't turn TrustR off: {e}");
            }
        });
    }

    fn apply_trustr(mut self: Pin<&mut Self>, status: &nm_core::trustr::Status) {
        let json = serde_json::to_string(status).unwrap_or_default();
        self.as_mut().rust_mut().trustr_json = QString::from(&json);
        if status.stale && !status.working && !self.trustr_reminded {
            let now = nm_core::nostr_sdk::prelude::Timestamp::now().as_secs();
            let days = now.saturating_sub(status.at) / 86_400;
            self.as_mut().rust_mut().trustr_reminded = true;
            let what = if status.auto { " and hasn't refreshed by itself" } else { "" };
            self.as_mut().rust_mut().notice = QString::from(&format!(
                "Your TrustR ranking is {days} days old{what}. Refresh it in Settings › Web of trust."
            ));
        }
        self.changed();
    }

    pub fn set_trust_provider(self: Pin<&mut Self>, service: &QString, relay: &QString, add: bool) {
        let Some(core) = app::core() else { return };
        let (service, relay) = (service.to_string(), relay.to_string());
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.set_trust_provider(&service, &relay, add).await;
            let _ = qt.queue(move |mut this| {
                let msg = match result {
                    Ok(_) if add => "Trust provider added. Its ranks apply to people outside your network.".to_string(),
                    Ok(_) => "Trust provider removed.".to_string(),
                    Err(e) => format!("Couldn't change your trust providers: {e}"),
                };
                this.as_mut().rust_mut().notice = QString::from(&msg);
                this.as_mut().changed();
                this.refresh_safety();
            });
        });
    }

    pub fn refresh_safety(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let json = serde_json::to_string(&core.safety_report().await).unwrap_or_default();
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().safety_json = QString::from(&json);
                this.changed();
            });
        });
    }

    pub fn notify(mut self: Pin<&mut Self>, text: &QString) {
        self.as_mut().rust_mut().notice = text.clone();
        self.changed();
    }

    pub fn load_event_json(self: Pin<&mut Self>, event_id: &QString) {
        let hex = event_id.to_string();
        let Ok(id) = EventId::from_hex(&hex) else { return };
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let json = core.event_json(&id).await.unwrap_or_default();
            let _ = qt.queue(move |this| this.event_json_ready(QString::from(&hex), QString::from(&json)));
        });
    }

    pub fn broadcast_event(mut self: Pin<&mut Self>, event_id: &QString) {
        let Ok(id) = EventId::from_hex(&event_id.to_string()) else { return };
        let Some(core) = app::core() else { return };
        self.as_mut().set_state(false, "", Some("Broadcasting…"));
        let qt = self.qt_thread();
        app::spawn(async move {
            let text = match core.broadcast_event(&id).await {
                Ok((0, asked)) => format!("None of your {asked} relays took it. Check your connection and try again."),
                Ok((n, asked)) if n == asked => format!("Broadcast to all {n} of your relays"),
                Ok((n, asked)) => format!("Broadcast to {n} of your {asked} relays"),
                Err(e) => e.to_string(),
            };
            let _ = qt.queue(move |this| this.set_state(false, "", Some(&text)));
        });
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

    pub fn set_pow_badge_min(self: Pin<&mut Self>, bits: i32) {
        let bits = bits.clamp(1, 64);
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.pow_badge_min = bits as u8;
            let result = core.set_prefs(prefs).await;
            let _ = qt.queue(move |mut this| {
                if result.is_ok() {
                    this.as_mut().rust_mut().pow_badge_min = bits;
                }
                this.prefs_changed();
            });
        });
    }

    pub fn set_profile_tabs(self: Pin<&mut Self>, order_json: &QString, hidden_json: &QString) {
        let order: Vec<String> = serde_json::from_str(&order_json.to_string()).unwrap_or_default();
        let hidden: Vec<String> = serde_json::from_str(&hidden_json.to_string()).unwrap_or_default();
        let known = |t: &String| nm_core::profile_tabs::TABS.iter().any(|(k, _, _)| k == t);
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.profile_tab_order = order.into_iter().filter(known).collect();
            prefs.profile_tabs_hidden = hidden.into_iter().filter(|t| known(t) && t != "about").collect();
            let json = profile_tabs_json(&prefs);
            let ok = core.set_prefs(prefs).await.is_ok();
            let _ = qt.queue(move |mut this| {
                if ok {
                    this.as_mut().rust_mut().profile_tabs_json = QString::from(&json);
                }
                this.prefs_changed();
            });
        });
    }

    pub fn set_sync_settings(self: Pin<&mut Self>, on: bool) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.sync_settings = on;
            let ok = core.set_prefs(prefs).await.is_ok();
            if ok && on {
                // Turning it on: bring in what other devices saved, then send ours.
                core.pull_synced().await;
                let _ = core.push_synced(nm_core::sync::D_DECKS).await;
            }
            let _ = qt.queue(move |mut this| {
                if ok {
                    this.as_mut().rust_mut().sync_settings = on;
                }
                this.prefs_changed();
            });
        });
    }

    pub fn set_assistant_prefs(
        mut self: Pin<&mut Self>,
        backend: &QString,
        model: &QString,
        classifier_url: &QString,
        classifier_model: &QString,
    ) {
        let (backend, model) = (backend.to_string(), model.to_string().trim().to_string());
        let (url, cmodel) =
            (classifier_url.to_string().trim().to_string(), classifier_model.to_string().trim().to_string());
        if !url.is_empty() && !nm_core::classify::is_local_endpoint(&url) {
            self.as_mut().set_state(
                false,
                "",
                Some("The local model's address must be on this computer or your own network (like http://127.0.0.1:11434/v1)."),
            );
            return;
        }
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.ai_backend =
                if matches!(backend.as_str(), "claude" | "opencode" | "off") { backend } else { String::new() };
            prefs.ai_model = model;
            prefs.classifier_url = if url.is_empty() { nm_core::Prefs::default().classifier_url } else { url };
            prefs.classifier_model = cmodel;
            let result = core.set_prefs(prefs.clone()).await;
            let _ = qt.queue(move |mut this| {
                if result.is_ok() {
                    this.as_mut().apply_prefs(&prefs);
                } else {
                    this.prefs_changed();
                }
            });
        });
    }

    pub fn test_classifier(mut self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        self.as_mut().set_state(false, "", Some("Asking your local model…"));
        let qt = self.qt_thread();
        app::spawn(async move {
            let prefs = core.prefs().await;
            let text = if prefs.classifier_model.trim().is_empty() {
                "Add a model name first (for Ollama, one you've pulled, like llama3.2).".to_string()
            } else {
                let texts = [
                    "Here's my sourdough loaf from this morning!",
                    "Shipped a fix for the relay pool reconnect bug in Rust.",
                ];
                match nm_core::classify::judge(&prefs.classifier_url, &prefs.classifier_model, "about programming", &texts).await
                {
                    Ok(v) if v == [false, true] => "Your local model works: it sorted two test posts correctly.".to_string(),
                    Ok(_) => "Your local model answered, but sorted the test posts wrong. A bigger model may judge rules better.".to_string(),
                    Err(e) => format!("Couldn't use your local model: {e}"),
                }
            };
            let _ = qt.queue(move |this| this.set_state(false, "", Some(&text)));
        });
    }

    pub fn set_pow_passes_trust(self: Pin<&mut Self>, on: bool) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.pow_passes_trust = on;
            let result = core.set_prefs(prefs).await;
            let _ = qt.queue(move |mut this| {
                if result.is_ok() {
                    this.as_mut().rust_mut().pow_passes_trust = on;
                }
                this.prefs_changed();
            });
        });
    }

    pub fn set_media_from_network(self: Pin<&mut Self>, on: bool) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.media_from_network = on;
            let result = core.set_prefs(prefs).await;
            let _ = qt.queue(move |mut this| {
                if result.is_ok() {
                    this.as_mut().rust_mut().media_from_network = on;
                }
                this.prefs_changed();
            });
        });
    }

    pub fn set_spam_filter(self: Pin<&mut Self>, on: bool, threshold_percent: i32) {
        let pct = threshold_percent.clamp(50, 99);
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.nspam_enabled = on;
            prefs.nspam_threshold = pct as f32 / 100.0;
            let result = core.set_prefs(prefs).await;
            let _ = qt.queue(move |mut this| {
                if result.is_ok() {
                    this.as_mut().rust_mut().spam_filter = on;
                    this.as_mut().rust_mut().spam_threshold = pct;
                }
                this.prefs_changed();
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
            let _ = qt.queue(move |mut this| this.as_mut().apply_prefs(&prefs));
            // Preferences that arrive from another device.
            {
                let (core, qt) = (core.clone(), qt.clone());
                tokio::spawn(async move {
                    let mut events = core.subscribe();
                    let status = core.trustr_status().await;
                    let _ = qt.queue(move |this| this.apply_trustr(&status));
                    loop {
                        match events.recv().await {
                            Ok(nm_core::CoreEvent::Synced) => {
                                let prefs = core.prefs().await;
                                if qt.queue(move |mut this| this.as_mut().apply_prefs(&prefs)).is_err() {
                                    break;
                                }
                            }
                            Ok(nm_core::CoreEvent::TrustrChanged) => {
                                let status = core.trustr_status().await;
                                if qt.queue(move |this| this.apply_trustr(&status)).is_err() {
                                    break;
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                            // Fell behind (a busy launch): whatever was missed, this is how things are.
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                let (prefs, status) = (core.prefs().await, core.trustr_status().await);
                                let shown = qt.queue(move |mut this| {
                                    this.as_mut().apply_prefs(&prefs);
                                    this.apply_trustr(&status);
                                });
                                if shown.is_err() {
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                });
            }
            // Measure mining speed once, in the background, for time estimates.
            let rate = tokio::task::spawn_blocking(|| pow::measure_rate(400)).await.unwrap_or(0.0);
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().hash_rate = rate;
                this.prefs_changed();
            });
        });
    }
}

/// Decode %XX escapes in a file path from a file:// URL.
pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn wallet_json(core: &Core, info: &nm_core::WalletInfo) -> String {
    let prefs = core.prefs().await;
    serde_json::json!({
        "connected": info.connected,
        "balance": info.balance_sats,
        "spentToday": info.spent_today,
        "max": prefs.zap_max_sats,
        "daily": prefs.zap_daily_sats,
        "confirmAbove": prefs.zap_confirm_above,
        "amounts": prefs.zap_amounts,
    })
    .to_string()
}

/// Run a core call on its own task so a panic becomes an error message
/// instead of a UI stuck waiting.
async fn guarded<T: Send + 'static>(
    fut: impl Future<Output = Result<T, CoreError>> + Send + 'static,
) -> Result<T, CoreError> {
    match tokio::spawn(fut).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("task failed: {e}");
            Err(CoreError::Publish("something went wrong inside Nevermore (details in the log)".into()))
        }
    }
}

/// 0 → "Empty", 1_234_567 → "1.2 MB".
fn human_size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    match bytes {
        0 => "Empty".into(),
        b if (b as f64) < MB => format!("{} KB", (b as f64 / 1024.0).ceil() as u64),
        b if (b as f64) < 100.0 * MB => format!("{:.1} MB", b as f64 / MB),
        b => format!("{} MB", (b as f64 / MB).round() as u64),
    }
}
