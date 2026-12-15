//! `Nest`: being in a Nests audio room. Listening uses a throwaway key for
//! the room's auth server (it never learns who listens); speaking signs in
//! with your key, because only you may publish as you. Your microphone is
//! open only while you're on stage, and mute stops audio on this computer.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// "idle", "joining", "listening", "speaking", "error"
        #[qproperty(QString, state, READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        /// You may speak (host, admin or speaker), and you're the host.
        #[qproperty(bool, can_speak, cxx_name = "canSpeak", READ, NOTIFY = changed)]
        #[qproperty(bool, is_host, cxx_name = "isHost", READ, NOTIFY = changed)]
        #[qproperty(bool, muted, READ, NOTIFY = changed)]
        /// Your microphone hears you right now (muted or not).
        #[qproperty(bool, mic_active, cxx_name = "micActive", READ, NOTIFY = changed)]
        #[qproperty(bool, hand, READ, NOTIFY = changed)]
        /// Announce that you're here (kind 10312). On by default.
        #[qproperty(bool, present, READ, NOTIFY = changed)]
        /// [{pubkey, name, picture, role, online, speaking, muted}]
        #[qproperty(QString, stage_json, cxx_name = "stageJson", READ, NOTIFY = changed)]
        /// [{pubkey, name, picture, hand}]
        #[qproperty(QString, audience_json, cxx_name = "audienceJson", READ, NOTIFY = changed)]
        #[qproperty(bool, ended, READ, NOTIFY = changed)]
        /// Scheduled, not started yet; `starts` says when (unix seconds).
        #[qproperty(bool, planned, READ, NOTIFY = changed)]
        #[qproperty(i64, starts, READ, NOTIFY = changed)]
        type Nest = super::NestRust;

        #[qsignal]
        fn changed(self: Pin<&mut Nest>);
        /// Load the room and who's in it, without joining.
        #[qinvokable]
        fn preview(self: Pin<&mut Nest>, address: &QString);
        /// Join to listen (`address` = 30312:<host>:<d>).
        #[qinvokable]
        fn join(self: Pin<&mut Nest>, address: &QString);
        #[qinvokable]
        fn leave(self: Pin<&mut Nest>);
        /// Go on stage (you're a speaker) or back to the audience.
        #[qinvokable]
        #[cxx_name = "setSpeaking"]
        fn set_speaking(self: Pin<&mut Nest>, on: bool);
        #[qinvokable]
        #[cxx_name = "setMuted"]
        fn set_muted(self: Pin<&mut Nest>, on: bool);
        #[qinvokable]
        #[cxx_name = "setHand"]
        fn set_hand(self: Pin<&mut Nest>, up: bool);
        #[qinvokable]
        #[cxx_name = "setPresent"]
        fn set_present(self: Pin<&mut Nest>, on: bool);
        /// Host: invite someone to speak, or take them off stage.
        #[qinvokable]
        #[cxx_name = "setRole"]
        fn set_role(self: Pin<&mut Nest>, pubkey: &QString, role: &QString);
        /// Host: end the room.
        #[qinvokable]
        #[cxx_name = "endRoom"]
        fn end_room(self: Pin<&mut Nest>);
        /// Host: start a planned room now, and join it.
        #[qinvokable]
        #[cxx_name = "goLive"]
        fn go_live(self: Pin<&mut Nest>);
    }

    impl cxx_qt::Threading for Nest {}
    impl cxx_qt::Initialize for Nest {}
}

use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::nests::Room;
use nm_core::nostr_sdk::prelude::*;
use tokio::task::AbortHandle;

use crate::app;

pub struct NestRust {
    state: QString,
    error: QString,
    can_speak: bool,
    is_host: bool,
    muted: bool,
    mic_active: bool,
    hand: bool,
    present: bool,
    stage_json: QString,
    audience_json: QString,
    ended: bool,
    planned: bool,
    starts: i64,
    room: Option<Room>,
    session: Option<AbortHandle>,
    heartbeat: Option<AbortHandle>,
    mic_muted: Arc<AtomicBool>,
    speaking: bool,
}

impl Default for NestRust {
    fn default() -> Self {
        Self {
            state: QString::from("idle"),
            error: QString::default(),
            can_speak: false,
            is_host: false,
            muted: false,
            mic_active: false,
            hand: false,
            present: true,
            stage_json: QString::from("[]"),
            audience_json: QString::from("[]"),
            ended: false,
            planned: false,
            starts: 0,
            room: None,
            session: None,
            heartbeat: None,
            mic_muted: Arc::new(AtomicBool::new(false)),
            speaking: false,
        }
    }
}

impl Drop for NestRust {
    fn drop(&mut self) {
        if let Some(s) = self.session.take() {
            s.abort();
        }
        if let Some(h) = self.heartbeat.take() {
            h.abort();
        }
    }
}

impl cxx_qt::Initialize for qobject::Nest {
    fn initialize(self: Pin<&mut Self>) {}
}

/// Live state from the audio loop, for the stage view.
#[derive(Default, Clone)]
struct Live {
    online: HashSet<String>,
    /// When each speaker was last heard above a whisper.
    heard: HashMap<String, Instant>,
}

impl qobject::Nest {
    fn fail(mut self: Pin<&mut Self>, msg: &str) {
        let mut r = self.as_mut().rust_mut();
        r.state = QString::from("error");
        r.error = QString::from(msg);
        self.changed();
    }

    pub fn preview(self: Pin<&mut Self>, address: &QString) {
        let address = address.to_string();
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let Some((room, _)) = core.room(&address).await else { return };
            let me = core.account().await;
            let _ = qt.queue(move |mut this| {
                if this.room.is_some() {
                    return;
                }
                {
                    let mut r = this.as_mut().rust_mut();
                    r.can_speak = me.is_some_and(|m| room.on_stage(&m));
                    r.is_host = me.is_some_and(|m| m.to_hex() == room.host);
                    (r.ended, r.planned, r.starts) = timing(&room);
                    r.room = Some(room);
                }
                this.as_mut().changed();
                this.as_mut().refresh(false);
                // Names arrive in the background: look again shortly.
                let qt = this.qt_thread();
                app::spawn(async move {
                    for wait in [3, 6] {
                        tokio::time::sleep(Duration::from_secs(wait)).await;
                        if qt
                            .queue(|this| {
                                if this.heartbeat.is_none() {
                                    this.refresh(false)
                                }
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                });
            });
        });
    }

    pub fn join(mut self: Pin<&mut Self>, address: &QString) {
        let address = address.to_string();
        let Some(core) = app::core() else { return };
        self.as_mut().stop();
        // Room audio travels over UDP, which a SOCKS proxy (Tor) can't
        // carry: joining would show the room's server your address.
        if crate::session::proxy_everything() {
            self.fail(
                "Audio rooms can't go through your proxy, so this one wasn't joined (it would show the room's server your address). To join, set the proxy to onion-only or off in Settings › Relays, and restart.",
            );
            return;
        }
        {
            let mut r = self.as_mut().rust_mut();
            r.state = QString::from("joining");
            r.error = QString::default();
            r.speaking = false;
            r.hand = false;
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let Some((room, _)) = core.room(&address).await else {
                let _ = qt.queue(|this| this.fail("This room couldn't be found."));
                return;
            };
            let me = core.account().await;
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.can_speak = me.is_some_and(|m| room.on_stage(&m));
                    r.is_host = me.is_some_and(|m| m.to_hex() == room.host);
                    (r.ended, r.planned, r.starts) = timing(&room);
                    r.room = Some(room);
                }
                this.as_mut().changed();
                // Nothing to join yet (planned) or any more (ended).
                if this.ended || this.planned {
                    let mut r = this.as_mut().rust_mut();
                    r.state = QString::from("idle");
                    this.as_mut().changed();
                    return;
                }
                this.as_mut().connect(false);
                this.as_mut().start_heartbeat();
            });
        });
    }

    /// (Re)connect the audio session: listening, or speaking too.
    fn connect(mut self: Pin<&mut Self>, speak: bool) {
        let Some(room) = self.room.clone() else { return };
        let Some(core) = app::core() else { return };
        if let Some(s) = self.as_mut().rust_mut().session.take() {
            s.abort();
        }
        let muted = self.mic_muted.clone();
        muted.store(self.muted, Ordering::Relaxed);
        let qt = self.qt_thread();
        self.as_mut().rust_mut().session = Some(app::spawn(async move {
            let mut attempts = 0u32;
            loop {
                let started = Instant::now();
                match run_session(&core, &room, speak, muted.clone(), qt.clone()).await {
                    Ok(()) => {}
                    Err(e) => {
                        let e = redact_token(&e);
                        tracing::info!("nests session: {e}");
                        if attempts >= 3 {
                            let _ = qt.queue(move |this| this.fail(&e));
                            return;
                        }
                    }
                }
                // Tokens last ten minutes: a session that ran a while just
                // reconnects; quick failures back off and give up.
                attempts = if started.elapsed() > Duration::from_secs(60) { 0 } else { attempts + 1 };
                tokio::time::sleep(Duration::from_secs(2 * attempts as u64 + 1)).await;
            }
        }));
        self.as_mut().rust_mut().speaking = speak;
        self.as_mut().rust_mut().mic_active = false;
        self.as_mut().rust_mut().state = QString::from("joining");
        self.changed();
    }

    fn start_heartbeat(mut self: Pin<&mut Self>) {
        if let Some(h) = self.as_mut().rust_mut().heartbeat.take() {
            h.abort();
        }
        let qt = self.qt_thread();
        // Presence now and every two minutes; the audience every 20 s.
        self.as_mut().rust_mut().heartbeat = Some(app::spawn(async move {
            let mut n = 0u32;
            loop {
                let announce = n.is_multiple_of(6);
                if qt.queue(move |this| this.refresh(announce)).is_err() {
                    return;
                }
                n += 1;
                tokio::time::sleep(Duration::from_secs(20)).await;
            }
        }));
    }

    /// Re-read the room and who's in it; announce presence if asked.
    fn refresh(self: Pin<&mut Self>, announce: bool) {
        let Some(room) = self.room.clone() else { return };
        let Some(core) = app::core() else { return };
        let (hand, speaking, muted, present) = (self.hand, self.speaking, self.muted, self.present);
        let qt = self.qt_thread();
        app::spawn(async move {
            if announce && present {
                let _ = core.announce_presence(&room, hand, speaking, speaking, muted).await;
            }
            let room = core.room(&room.address).await.map(|(r, _)| r).unwrap_or(room);
            let presence = core.room_presence(&room).await;
            let me = core.account().await;
            let stage_keys: HashSet<String> = room.participants.iter().map(|p| p.pubkey.clone()).collect();
            let mut people: Vec<PublicKey> =
                room.participants.iter().filter_map(|p| PublicKey::from_hex(&p.pubkey).ok()).collect();
            people.extend(presence.iter().filter_map(|p| PublicKey::from_hex(&p.pubkey).ok()));
            core.fetch_missing_profiles(people.clone());
            let profiles = core.profiles(&people).await;
            // You and the people you follow: their pictures load.
            let near: HashSet<String> = crate::widget::trusted_set(&core).await.iter().map(|p| p.to_hex()).collect();
            let info = |hex: &str| -> (String, String) {
                let p = profiles.iter().find(|e| e.pubkey.to_hex() == hex);
                let name = p.and_then(nm_core::display_name).unwrap_or_else(|| format!("{}…", &hex[..8]));
                let picture = p
                    .and_then(|e| serde_json::from_str::<serde_json::Value>(&e.content).ok())
                    .and_then(|v| v["picture"].as_str().map(String::from))
                    .filter(|u| u.starts_with("https://"))
                    .unwrap_or_default();
                (name, picture)
            };
            let pres: HashMap<String, &nm_core::nests::Presence> =
                presence.iter().map(|p| (p.pubkey.clone(), p)).collect();
            let stage: Vec<serde_json::Value> = room
                .participants
                .iter()
                .map(|p| {
                    let (name, picture) = info(&p.pubkey);
                    serde_json::json!({"pubkey": p.pubkey, "name": name, "picture": picture, "role": p.role,
                        "followed": near.contains(&p.pubkey),
                        "muted": pres.get(&p.pubkey).is_some_and(|x| x.muted)})
                })
                .collect();
            let audience: Vec<serde_json::Value> = presence
                .iter()
                .filter(|p| !stage_keys.contains(&p.pubkey))
                .map(|p| {
                    let (name, picture) = info(&p.pubkey);
                    serde_json::json!({"pubkey": p.pubkey, "name": name, "picture": picture, "hand": p.hand,
                        "followed": near.contains(&p.pubkey)})
                })
                .collect();
            let can_speak = me.is_some_and(|m| room.on_stage(&m));
            let (ended, planned, starts) = timing(&room);
            let _ = qt.queue(move |mut this| {
                let was_speaker = this.speaking;
                {
                    let mut r = this.as_mut().rust_mut();
                    r.can_speak = can_speak;
                    r.ended = ended;
                    r.planned = planned;
                    r.starts = starts;
                    r.room = Some(room);
                    r.stage_json = QString::from(serde_json::to_string(&stage).unwrap_or_default().as_str());
                    r.audience_json = QString::from(serde_json::to_string(&audience).unwrap_or_default().as_str());
                }
                this.as_mut().changed();
                // Taken off stage by the host: back to listening.
                if was_speaker && !can_speak {
                    this.as_mut().connect(false);
                }
                if ended || planned {
                    this.stop();
                }
            });
        });
    }

    fn stop(mut self: Pin<&mut Self>) {
        let mut r = self.as_mut().rust_mut();
        if let Some(s) = r.session.take() {
            s.abort();
        }
        if let Some(h) = r.heartbeat.take() {
            h.abort();
        }
        r.speaking = false;
        r.mic_active = false;
        r.state = QString::from("idle");
        self.changed();
    }

    pub fn leave(self: Pin<&mut Self>) {
        self.stop();
    }

    pub fn set_speaking(mut self: Pin<&mut Self>, on: bool) {
        if on && !self.can_speak {
            return self.fail("Only people the host invited can speak. Raise your hand to ask.");
        }
        self.as_mut().rust_mut().hand = false;
        self.as_mut().connect(on);
        self.refresh(true);
    }

    pub fn set_muted(mut self: Pin<&mut Self>, on: bool) {
        self.mic_muted.store(on, Ordering::Relaxed);
        self.as_mut().rust_mut().muted = on;
        self.as_mut().changed();
        self.refresh(true);
    }

    pub fn set_hand(mut self: Pin<&mut Self>, up: bool) {
        self.as_mut().rust_mut().hand = up;
        if up {
            // Raising a hand needs others to see it.
            self.as_mut().rust_mut().present = true;
        }
        self.as_mut().changed();
        self.refresh(true);
    }

    pub fn set_present(mut self: Pin<&mut Self>, on: bool) {
        self.as_mut().rust_mut().present = on;
        if !on {
            self.as_mut().rust_mut().hand = false;
        }
        self.as_mut().changed();
        if on {
            self.refresh(true);
        }
    }

    pub fn set_role(self: Pin<&mut Self>, pubkey: &QString, role: &QString) {
        let Ok(who) = PublicKey::from_hex(&pubkey.to_string()) else { return };
        let role = role.to_string();
        let Some(room) = self.room.clone() else { return };
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let r = core.edit_room(&room.address, None, Some((&who, role.as_str()))).await;
            let _ = qt.queue(move |mut this| match r {
                Ok(_) => this.refresh(false),
                Err(e) => {
                    this.as_mut().rust_mut().error = QString::from(e.to_string().as_str());
                    this.changed();
                }
            });
        });
    }

    pub fn go_live(self: Pin<&mut Self>) {
        let Some(room) = self.room.clone() else { return };
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let r = core.edit_room(&room.address, Some("live"), None).await;
            let _ = qt.queue(move |mut this| match r {
                Ok(_) => {
                    {
                        let mut r = this.as_mut().rust_mut();
                        r.planned = false;
                        r.ended = false;
                        r.room = None;
                    }
                    this.as_mut().changed();
                    this.join(&QString::from(room.address.as_str()));
                }
                Err(e) => {
                    this.as_mut().rust_mut().error = QString::from(e.to_string().as_str());
                    this.changed();
                }
            });
        });
    }

    pub fn end_room(self: Pin<&mut Self>) {
        let Some(room) = self.room.clone() else { return };
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let r = core.edit_room(&room.address, Some("ended"), None).await;
            let _ = qt.queue(move |mut this| match r {
                Ok(_) => {
                    this.as_mut().rust_mut().ended = true;
                    this.as_mut().rust_mut().planned = false;
                    this.stop();
                }
                Err(e) => {
                    this.as_mut().rust_mut().error = QString::from(e.to_string().as_str());
                    this.changed();
                }
            });
        });
    }
}

/// (ended, planned, starts) as the room screen shows them. A planned room
/// isn't ended, though it isn't live yet.
fn timing(room: &Room) -> (bool, bool, i64) {
    let planned = room.status == "planned";
    (!room.is_live() && !planned, planned, room.starts as i64)
}

/// One audio session: token, connect, play what arrives (and send your
/// microphone when speaking). Returns when the connection ends.
async fn run_session(
    core: &Arc<nm_core::Core>,
    room: &Room,
    speak: bool,
    muted: Arc<AtomicBool>,
    qt: cxx_qt::CxxQtThread<qobject::Nest>,
) -> Result<(), String> {
    let me = core.account().await.ok_or("signed out")?;
    let nip98 = if speak {
        core.room_auth_event(room).await.map_err(|e| format!("Your signer didn't approve speaking: {e}"))?
    } else {
        // Listening: a throwaway key, made and dropped here.
        let k = Keys::generate();
        nm_core::nests::auth_event(&room.auth, k.public_key()).finalize(&k).map_err(|e| e.to_string())?
    };
    let token = nm_nests::auth::token(&room.auth, &nip98.as_json(), &room.namespace(), speak)
        .await
        .map_err(|e| e.to_string())?;
    let mut joined = nm_nests::join(nm_nests::room::JoinOptions {
        server: room.server.clone(),
        namespace: room.namespace(),
        token,
        speak_as: speak.then(|| me.to_hex()),
        roots: Vec::new(),
    })
    .await
    .map_err(|e| e.to_string())?;
    let speakers = nm_nests::device::Speakers::open().ok();
    let mic = match (&joined.mic, speak) {
        (Some(tx), true) => match nm_nests::device::Microphone::open(tx.clone()) {
            Ok(m) => {
                m.muted.store(muted.load(Ordering::Relaxed), Ordering::Relaxed);
                Some(m)
            }
            Err(e) => return Err(format!("Couldn't open your microphone: {e}")),
        },
        _ => None,
    };
    let no_speakers = speakers.is_none();
    let state = if speak { "speaking" } else { "listening" };
    let _ = qt.queue(move |mut this| {
        let mut r = this.as_mut().rust_mut();
        r.state = QString::from(state);
        r.error = if no_speakers { QString::from("No speakers or headphones found.") } else { QString::default() };
        this.changed();
    });
    let mut live = Live::default();
    let mut mic_heard: Option<Instant> = None;
    let mut last_ui = Instant::now();
    let mut ticker = tokio::time::interval(Duration::from_millis(250));
    loop {
        tokio::select! {
            ev = joined.events.recv() => match ev {
                Some(nm_nests::RoomEvent::Audio { pubkey, pcm }) => {
                    if nm_nests::codec::level(&pcm) > 0.02 {
                        live.heard.insert(pubkey.clone(), Instant::now());
                    }
                    if let Some(s) = &speakers {
                        s.push(&pubkey, &pcm);
                    }
                }
                Some(nm_nests::RoomEvent::Speaker { pubkey, online }) => {
                    if online {
                        live.online.insert(pubkey);
                    } else {
                        if let Some(s) = &speakers {
                            s.forget(&pubkey);
                        }
                        live.online.remove(&pubkey);
                    }
                }
                Some(nm_nests::RoomEvent::Closed(why)) => return Err(why),
                None => return Ok(()),
            },
            _ = ticker.tick() => {
                if let Some(m) = &mic {
                    m.muted.store(muted.load(Ordering::Relaxed), Ordering::Relaxed);
                    if m.take_level() > 0.02 {
                        mic_heard = Some(Instant::now());
                    }
                }
                if last_ui.elapsed() >= Duration::from_millis(250) {
                    last_ui = Instant::now();
                    // Your own voice never comes back from the server: your
                    // ring follows your microphone (unless you're muted).
                    let mic_active = mic_heard.is_some_and(|t| t.elapsed() < Duration::from_millis(400));
                    if mic_active && !muted.load(Ordering::Relaxed) {
                        live.heard.insert(me.to_hex(), Instant::now());
                    }
                    let speaking: HashSet<String> = live
                        .heard
                        .iter()
                        .filter(|(_, t)| t.elapsed() < Duration::from_millis(400))
                        .map(|(k, _)| k.clone())
                        .collect();
                    let online = live.online.clone();
                    let me_hex = me.to_hex();
                    let me_on = speak;
                    let _ = qt.queue(move |mut this| {
                        let mut changed = false;
                        if this.mic_active != mic_active {
                            this.as_mut().rust_mut().mic_active = mic_active;
                            changed = true;
                        }
                        let Ok(mut stage) = serde_json::from_str::<Vec<serde_json::Value>>(&this.stage_json.to_string()) else {
                            if changed {
                                this.changed();
                            }
                            return;
                        };
                        for p in stage.iter_mut() {
                            let k = p["pubkey"].as_str().unwrap_or("").to_string();
                            let on = online.contains(&k) || (k == me_hex && me_on);
                            let sp = speaking.contains(&k);
                            if p["online"].as_bool() != Some(on) || p["speaking"].as_bool() != Some(sp) {
                                p["online"] = on.into();
                                p["speaking"] = sp.into();
                                changed = true;
                            }
                        }
                        if changed {
                            this.as_mut().rust_mut().stage_json = QString::from(serde_json::to_string(&stage).unwrap_or_default().as_str());
                            this.changed();
                        }
                    });
                }
            }
        }
    }
}

/// Error text without any `jwt=` token in a URL it quotes.
fn redact_token(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("jwt=") {
        out.push_str(&rest[..i]);
        out.push_str("jwt=…");
        let after = &rest[i + 4..];
        let end = after.find(|c: char| c.is_whitespace() || matches!(c, '&' | '"' | ')' | '\'')).unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn tokens_stay_out_of_errors() {
        let e = super::redact_token("connect https://moq.x/nests/a?jwt=eyJabc.def failed; jwt=zzz&x=1");
        assert_eq!(e, "connect https://moq.x/nests/a?jwt=… failed; jwt=…&x=1");
    }
}
