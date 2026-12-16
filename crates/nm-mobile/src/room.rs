//! Being in a Nests audio room. Listening uses a throwaway key for the
//! room's sign-in server (it never learns who listens); speaking signs in
//! with your key, because only you may publish as you.
//!
//! The room's networking and Opus live in `nm-nests`. This module mixes the
//! speakers into one stream and hands it to the phone to play, and takes
//! the phone's microphone when you're on stage.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nm_core::Core;
use nm_core::nests::{Room, RoomOptions};
use nm_core::nostr_sdk::prelude::*;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;

use crate::{Mobile, MobileError, failed};

/// 20 ms at 48 kHz.
const FRAME: usize = nm_nests::FRAME;
/// A speaker is heard once this much has arrived (smooths out the network).
const HEAD_START: usize = FRAME * 3;
/// A speaker's backlog never grows past this (half a second): older sound is dropped.
const BACKLOG: usize = FRAME * 25;

/// The phone's side of a room.
#[uniffi::export(with_foreign)]
pub trait RoomSink: Send + Sync {
    /// Something in `RoomSession.snapshot()` changed.
    fn changed(&self);
    /// 20 ms of the room's sound to play: 48 kHz, mono, 16-bit
    /// little-endian samples.
    fn audio(&self, pcm: Vec<u8>);
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct OnStage {
    pub pubkey: String,
    pub name: String,
    pub picture: String,
    /// host, admin or speaker.
    pub role: String,
    pub followed: bool,
    pub muted: bool,
    pub online: bool,
    pub speaking: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Listener {
    pub pubkey: String,
    pub name: String,
    pub picture: String,
    pub hand: bool,
    pub followed: bool,
}

#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct RoomState {
    /// idle, joining, listening, speaking or error.
    pub state: String,
    pub error: String,
    pub title: String,
    pub summary: String,
    pub host: String,
    /// You may speak (host, admin or speaker).
    pub can_speak: bool,
    pub is_host: bool,
    pub muted: bool,
    /// Your microphone hears you right now.
    pub mic_active: bool,
    pub hand: bool,
    /// You're announcing that you're here.
    pub present: bool,
    pub ended: bool,
    /// Scheduled, not started yet; `starts` says when (unix seconds).
    pub planned: bool,
    pub starts: u64,
    pub stage: Vec<OnStage>,
    pub audience: Vec<Listener>,
    /// Where the room is on the web, and its link for sharing.
    pub web: String,
}

#[derive(Default)]
struct Inner {
    view: RoomState,
    room: Option<Room>,
    speaking: bool,
    session: Option<AbortHandle>,
    heartbeat: Option<AbortHandle>,
}

#[derive(uniffi::Object)]
pub struct RoomSession {
    core: Arc<Core>,
    address: String,
    sink: Arc<dyn RoomSink>,
    inner: Mutex<Inner>,
    muted: AtomicBool,
    /// Where microphone sound goes while you're on stage.
    mic: Mutex<Option<mpsc::Sender<Vec<f32>>>>,
    mic_heard: Mutex<Option<Instant>>,
}

impl Drop for RoomSession {
    fn drop(&mut self) {
        if let Ok(mut i) = self.inner.lock() {
            for task in [i.session.take(), i.heartbeat.take()].into_iter().flatten() {
                task.abort();
            }
        }
    }
}

/// (ended, planned, starts) as the room screen shows them.
fn timing(room: &Room) -> (bool, bool, u64) {
    let planned = room.status == "planned";
    (!room.is_live() && !planned, planned, room.starts)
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

/// Speakers' sound, mixed into one stream a frame at a time.
#[derive(Default)]
struct Mixer {
    /// Per speaker: what's waiting, and whether they've started playing.
    queues: HashMap<String, (VecDeque<f32>, bool)>,
}

impl Mixer {
    fn push(&mut self, who: &str, pcm: &[f32]) {
        let (q, _) = self.queues.entry(who.to_string()).or_default();
        q.extend(pcm);
        if q.len() > BACKLOG {
            let extra = q.len() - BACKLOG;
            q.drain(..extra);
        }
    }

    fn forget(&mut self, who: &str) {
        self.queues.remove(who);
    }

    /// The next 20 ms, or None when nobody has anything to say.
    fn frame(&mut self) -> Option<Vec<u8>> {
        let mut out = [0f32; FRAME];
        let mut any = false;
        for (q, started) in self.queues.values_mut() {
            if !*started {
                if q.len() < HEAD_START {
                    continue;
                }
                *started = true;
            }
            if q.is_empty() {
                // Ran dry: wait for a head start again.
                *started = false;
                continue;
            }
            let n = q.len().min(FRAME);
            for (slot, s) in out.iter_mut().zip(q.drain(..n)) {
                *slot += s;
            }
            any = true;
        }
        any.then(|| out.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect())
    }
}

impl RoomSession {
    fn with<T>(&self, f: impl FnOnce(&mut Inner) -> T) -> T {
        f(&mut self.inner.lock().expect("room state"))
    }

    fn fail(&self, msg: &str) {
        self.with(|i| {
            i.view.state = "error".into();
            i.view.error = msg.into();
        });
        self.sink.changed();
    }

    fn stop(&self) {
        self.with(|i| {
            for task in [i.session.take(), i.heartbeat.take()].into_iter().flatten() {
                task.abort();
            }
            i.speaking = false;
            i.view.mic_active = false;
            i.view.state = "idle".into();
        });
        *self.mic.lock().expect("mic") = None;
        self.sink.changed();
    }

    /// Take in what the room event says: who you are in it, and its times.
    async fn learn(&self, room: Room) {
        let me = self.core.account().await;
        let host = PublicKey::from_hex(&room.host).ok();
        let host_name = match host {
            Some(pk) => self
                .core
                .profiles(&[pk])
                .await
                .first()
                .and_then(nm_core::display_name)
                .unwrap_or_else(|| nm_view::rows::short_npub(&pk)),
            None => String::new(),
        };
        let web = Coordinate::parse(&room.address)
            .ok()
            .and_then(|c| c.to_bech32().ok())
            .map(|n| format!("https://nostrnests.com/{n}"))
            .unwrap_or_default();
        self.with(|i| {
            i.view.can_speak = me.is_some_and(|m| room.on_stage(&m));
            i.view.is_host = me.is_some_and(|m| m.to_hex() == room.host);
            (i.view.ended, i.view.planned, i.view.starts) = timing(&room);
            i.view.title = room.title.clone();
            i.view.summary = room.summary.clone();
            i.view.host = host_name;
            i.view.web = web;
            i.room = Some(room);
        });
    }

    /// (Re)connect the audio: listening, or speaking too.
    fn connect(self: &Arc<Self>, speak: bool) {
        let Some(room) = self.with(|i| i.room.clone()) else { return };
        let this = self.clone();
        let task = tokio::spawn(async move {
            let mut attempts = 0u32;
            loop {
                let started = Instant::now();
                if let Err(e) = this.run(&room, speak).await {
                    let e = redact_token(&e);
                    if attempts >= 3 {
                        this.fail(&e);
                        return;
                    }
                }
                *this.mic.lock().expect("mic") = None;
                // Tokens last ten minutes: a session that ran a while just
                // reconnects; quick failures back off and give up.
                attempts = if started.elapsed() > Duration::from_secs(60) { 0 } else { attempts + 1 };
                tokio::time::sleep(Duration::from_secs(2 * attempts as u64 + 1)).await;
            }
        })
        .abort_handle();
        self.with(|i| {
            if let Some(old) = i.session.replace(task) {
                old.abort();
            }
            i.speaking = speak;
            i.view.mic_active = false;
            i.view.state = "joining".into();
        });
        *self.mic.lock().expect("mic") = None;
        self.sink.changed();
    }

    fn start_heartbeat(self: &Arc<Self>) {
        let this = self.clone();
        // Presence now and every two minutes; the audience every 20 s.
        let task = tokio::spawn(async move {
            let mut n = 0u32;
            loop {
                this.refresh(n.is_multiple_of(6)).await;
                n += 1;
                tokio::time::sleep(Duration::from_secs(20)).await;
            }
        })
        .abort_handle();
        if let Some(old) = self.with(|i| i.heartbeat.replace(task)) {
            old.abort();
        }
    }

    /// Re-read the room and who's in it; announce presence if asked.
    async fn refresh(self: &Arc<Self>, announce: bool) {
        let Some(room) = self.with(|i| i.room.clone()) else { return };
        let core = &self.core;
        let (hand, speaking, present) = self.with(|i| (i.view.hand, i.speaking, i.view.present));
        let muted = self.muted.load(Ordering::Relaxed);
        if announce && present {
            let _ = core.announce_presence(&room, hand, speaking, speaking, muted).await;
        }
        let room = core.room(&room.address).await.map(|(r, _)| r).unwrap_or(room);
        let presence = core.room_presence(&room).await;
        let stage_keys: HashSet<String> = room.participants.iter().map(|p| p.pubkey.clone()).collect();
        let mut people: Vec<PublicKey> =
            room.participants.iter().filter_map(|p| PublicKey::from_hex(&p.pubkey).ok()).collect();
        people.extend(presence.iter().filter_map(|p| PublicKey::from_hex(&p.pubkey).ok()));
        let who = nm_view::widgets::people(core, &people).await;
        // You and the people you follow: their pictures load.
        let near: HashSet<String> = nm_view::widgets::trusted_set(core).await.iter().map(|p| p.to_hex()).collect();
        let info = |hex: &str| -> (String, String) {
            let found = PublicKey::from_hex(hex).ok().and_then(|pk| who.get(&pk));
            let name = found.map(|w| w.0.clone()).filter(|n| !n.is_empty());
            let picture = found.map(|w| w.1.clone()).filter(|u| u.starts_with("https://")).unwrap_or_default();
            (name.unwrap_or_else(|| format!("{}…", hex.get(..8).unwrap_or(hex))), picture)
        };
        let before: HashMap<String, (bool, bool)> =
            self.with(|i| i.view.stage.iter().map(|p| (p.pubkey.clone(), (p.online, p.speaking))).collect());
        let stage: Vec<OnStage> = room
            .participants
            .iter()
            .map(|p| {
                let (name, picture) = info(&p.pubkey);
                let (online, speaking) = before.get(&p.pubkey).copied().unwrap_or_default();
                OnStage {
                    name,
                    picture,
                    role: p.role.clone(),
                    followed: near.contains(&p.pubkey),
                    muted: presence.iter().any(|x| x.pubkey == p.pubkey && x.muted),
                    online,
                    speaking,
                    pubkey: p.pubkey.clone(),
                }
            })
            .collect();
        let audience: Vec<Listener> = presence
            .iter()
            .filter(|p| !stage_keys.contains(&p.pubkey))
            .map(|p| {
                let (name, picture) = info(&p.pubkey);
                Listener { name, picture, hand: p.hand, followed: near.contains(&p.pubkey), pubkey: p.pubkey.clone() }
            })
            .collect();
        let was_speaker = self.with(|i| i.speaking);
        self.learn(room).await;
        let (can_speak, over) = self.with(|i| {
            i.view.stage = stage;
            i.view.audience = audience;
            (i.view.can_speak, i.view.ended || i.view.planned)
        });
        self.sink.changed();
        // Taken off stage by the host: back to listening.
        if was_speaker && !can_speak {
            self.connect(false);
        }
        if over && self.with(|i| i.session.is_some()) {
            self.stop();
        }
    }

    /// One audio session: token, connect, play what arrives (and send your
    /// microphone when speaking). Returns when the connection ends.
    async fn run(self: &Arc<Self>, room: &Room, speak: bool) -> Result<(), String> {
        let core = &self.core;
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
        *self.mic.lock().expect("mic") = if speak { joined.mic.clone() } else { None };
        self.with(|i| {
            i.view.state = if speak { "speaking" } else { "listening" }.into();
            i.view.error.clear();
        });
        self.sink.changed();

        let me_hex = me.to_hex();
        let mut mixer = Mixer::default();
        let mut online: HashSet<String> = HashSet::new();
        // When each speaker was last heard above a whisper.
        let mut heard: HashMap<String, Instant> = HashMap::new();
        let mut ticker = tokio::time::interval(Duration::from_millis(20));
        let mut ticks = 0u32;
        loop {
            tokio::select! {
                ev = joined.events.recv() => match ev {
                    Some(nm_nests::RoomEvent::Audio { pubkey, pcm }) => {
                        if nm_nests::codec::level(&pcm) > 0.02 {
                            heard.insert(pubkey.clone(), Instant::now());
                        }
                        mixer.push(&pubkey, &pcm);
                    }
                    Some(nm_nests::RoomEvent::Speaker { pubkey, online: on }) => {
                        if on {
                            online.insert(pubkey);
                        } else {
                            mixer.forget(&pubkey);
                            online.remove(&pubkey);
                        }
                    }
                    Some(nm_nests::RoomEvent::Closed(why)) => return Err(why),
                    None => return Ok(()),
                },
                _ = ticker.tick() => {
                    if let Some(frame) = mixer.frame() {
                        self.sink.audio(frame);
                    }
                    ticks += 1;
                    if !ticks.is_multiple_of(12) {
                        continue;
                    }
                    // Your own voice never comes back from the server: your
                    // ring follows your microphone (unless you're muted).
                    let fresh = |t: &Instant| t.elapsed() < Duration::from_millis(400);
                    let mic_active = self.mic_heard.lock().expect("mic").as_ref().is_some_and(fresh);
                    if mic_active && speak && !self.muted.load(Ordering::Relaxed) {
                        heard.insert(me_hex.clone(), Instant::now());
                    }
                    let changed = self.with(|i| {
                        let mut changed = i.view.mic_active != mic_active;
                        i.view.mic_active = mic_active;
                        for p in i.view.stage.iter_mut() {
                            let on = online.contains(&p.pubkey) || (p.pubkey == me_hex && speak);
                            let sp = heard.get(&p.pubkey).is_some_and(fresh);
                            changed |= p.online != on || p.speaking != sp;
                            p.online = on;
                            p.speaking = sp;
                        }
                        changed
                    });
                    if changed {
                        self.sink.changed();
                    }
                }
            }
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl RoomSession {
    pub fn snapshot(&self) -> RoomState {
        let mut view = self.with(|i| i.view.clone());
        view.muted = self.muted.load(Ordering::Relaxed);
        view
    }

    /// Load the room and who's in it, without joining.
    pub async fn preview(self: Arc<Self>) {
        let Some((room, _)) = self.core.room(&self.address).await else {
            return self.fail("This room couldn't be found.");
        };
        if self.with(|i| i.session.is_some()) {
            return;
        }
        self.learn(room).await;
        self.sink.changed();
        self.refresh(false).await;
        // Names arrive in the background: look again shortly.
        let this = self.clone();
        tokio::spawn(async move {
            for wait in [3, 6] {
                tokio::time::sleep(Duration::from_secs(wait)).await;
                if this.with(|i| i.heartbeat.is_none()) {
                    this.refresh(false).await;
                }
            }
        });
    }

    /// Join to listen.
    pub async fn join(self: Arc<Self>) {
        self.stop();
        self.with(|i| {
            i.view.state = "joining".into();
            i.view.error.clear();
            i.view.hand = false;
        });
        self.sink.changed();
        let Some((room, _)) = self.core.room(&self.address).await else {
            return self.fail("This room couldn't be found.");
        };
        self.learn(room).await;
        // Nothing to join yet (planned) or any more (ended).
        if self.with(|i| i.view.ended || i.view.planned) {
            self.with(|i| i.view.state = "idle".into());
            return self.sink.changed();
        }
        // The session and its heartbeat live on the core's runtime.
        let this = self.clone();
        let _ = tokio::spawn(async move {
            this.connect(false);
            this.start_heartbeat();
        })
        .await;
    }

    pub fn leave(&self) {
        self.stop();
    }

    /// Go on stage (you're a speaker) or back to the audience.
    pub async fn set_speaking(self: Arc<Self>, on: bool) {
        if on && !self.with(|i| i.view.can_speak) {
            return self.fail("Only people the host invited can speak. Raise your hand to ask.");
        }
        self.with(|i| i.view.hand = false);
        let this = self.clone();
        let _ = tokio::spawn(async move {
            this.connect(on);
            this.refresh(true).await;
        })
        .await;
    }

    pub async fn set_muted(self: Arc<Self>, on: bool) {
        self.muted.store(on, Ordering::Relaxed);
        self.sink.changed();
        self.refresh(true).await;
    }

    pub async fn set_hand(self: Arc<Self>, up: bool) {
        self.with(|i| {
            i.view.hand = up;
            // Raising a hand needs others to see it.
            i.view.present |= up;
        });
        self.sink.changed();
        self.refresh(true).await;
    }

    /// Announce that you're here (on by default), or stop.
    pub async fn set_present(self: Arc<Self>, on: bool) {
        self.with(|i| {
            i.view.present = on;
            i.view.hand &= on;
        });
        self.sink.changed();
        if on {
            self.refresh(true).await;
        }
    }

    /// Host: invite someone to speak ("speaker", "admin"), or "" to take
    /// them off stage.
    pub async fn set_role(self: Arc<Self>, pubkey: String, role: String) -> Result<(), MobileError> {
        let who = PublicKey::from_hex(&pubkey).map_err(|_| MobileError::Failed("That isn't a person".into()))?;
        self.core.edit_room(&self.address, None, Some((&who, role.as_str()))).await.map_err(failed)?;
        self.refresh(false).await;
        Ok(())
    }

    /// Host: end the room.
    pub async fn end_room(self: Arc<Self>) -> Result<(), MobileError> {
        self.core.edit_room(&self.address, Some("ended"), None).await.map_err(failed)?;
        self.with(|i| {
            i.view.ended = true;
            i.view.planned = false;
        });
        self.stop();
        Ok(())
    }

    /// Host: start a planned room now, and join it.
    pub async fn go_live(self: Arc<Self>) -> Result<(), MobileError> {
        self.core.edit_room(&self.address, Some("live"), None).await.map_err(failed)?;
        self.with(|i| {
            i.view.planned = false;
            i.view.ended = false;
        });
        self.join().await;
        Ok(())
    }

    /// Microphone sound while you're on stage: 48 kHz, mono, 16-bit
    /// little-endian samples, any amount at a time. Dropped when you're
    /// muted or not speaking.
    pub fn mic(&self, pcm: Vec<u8>) {
        if self.muted.load(Ordering::Relaxed) {
            return;
        }
        let Some(tx) = self.mic.lock().expect("mic").clone() else { return };
        let pcm: Vec<f32> = pcm.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.0).collect();
        if nm_nests::codec::level(&pcm) > 0.02 {
            *self.mic_heard.lock().expect("mic") = Some(Instant::now());
        }
        let _ = tx.try_send(pcm);
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// A room (`30312:<host>:<d>`), not yet joined: call `preview` or `join`.
    pub fn open_room(&self, address: String, sink: Arc<dyn RoomSink>) -> Arc<RoomSession> {
        Arc::new(RoomSession {
            core: self.core.clone(),
            address: address.trim().trim_start_matches("live:").to_string(),
            sink,
            inner: Mutex::new(Inner {
                view: RoomState { state: "idle".into(), present: true, ..Default::default() },
                ..Default::default()
            }),
            muted: AtomicBool::new(false),
            mic: Mutex::new(None),
            mic_heard: Mutex::new(None),
        })
    }

    /// Start an audio room you host: live now, or planned for `starts`
    /// (unix seconds; 0 for now). Returns its address.
    pub async fn create_room(
        &self,
        title: String,
        summary: String,
        image: String,
        hashtags: String,
        starts: u64,
    ) -> Result<String, MobileError> {
        let options = RoomOptions { image: image.trim().into(), hashtags, starts: (starts > 0).then_some(starts) };
        let (room, _) = self.core.create_room(&title, &summary, &options).await.map_err(failed)?;
        Ok(room.address)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_stay_out_of_errors() {
        let e = redact_token("connect https://moq.x/nests/a?jwt=eyJabc.def failed; jwt=zzz&x=1");
        assert_eq!(e, "connect https://moq.x/nests/a?jwt=… failed; jwt=…&x=1");
    }

    #[test]
    fn speakers_mix_after_a_head_start() {
        let mut m = Mixer::default();
        m.push("a", &[0.25; FRAME]);
        // One frame isn't a head start yet.
        assert!(m.frame().is_none());
        m.push("a", &[0.25; FRAME * 2]);
        m.push("b", &[0.25; FRAME * 3]);
        let frame = m.frame().unwrap();
        assert_eq!(frame.len(), FRAME * 2);
        let first = |f: &[u8]| i16::from_le_bytes([f[0], f[1]]);
        // Two speakers at a quarter each: half.
        assert!((first(&frame) as f32 / 32767.0 - 0.5).abs() < 0.01);
        // Loud speakers together don't wrap around.
        m.forget("a");
        m.forget("b");
        m.push("a", &[0.9; FRAME * 3]);
        m.push("b", &[0.9; FRAME * 3]);
        assert_eq!(first(&m.frame().unwrap()), 32767);
        // A speaker who left is silent at once.
        m.forget("a");
        m.forget("b");
        assert!(m.frame().is_none());
    }

    #[test]
    fn a_backlog_is_capped() {
        let mut m = Mixer::default();
        m.push("a", &vec![0.1; BACKLOG * 3]);
        assert_eq!(m.queues["a"].0.len(), BACKLOG);
    }
}
