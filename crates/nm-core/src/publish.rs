//! Publishing: the one path every outgoing event takes.
//!
//! build → client tag → proof of work (optional, mined locally) → remote
//! signer (checked: exactly what we asked for) → audit log → encrypted store
//! → relays (outbox routing) → UI.

use std::sync::Arc;
use std::time::Duration;

use nm_store::AuditEntry;
use nostr_sdk::prelude::*;

use crate::pow::{self, MiningJob};
use crate::{Core, CoreError, add_client_tag};

/// Proof of work for one post.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowChoice {
    /// Use the preference for this kind.
    #[default]
    Default,
    Off,
    Bits(u8),
}

/// What happened after publishing.
#[derive(Debug, Clone)]
pub struct Published {
    pub event: Event,
    /// Relays that had accepted it when publishing answered, which is as
    /// soon as the first one does (the others are still being sent to).
    /// Zero means it's saved locally and no relay has taken it yet.
    pub accepted_by: usize,
}

/// Short, readable description for the audit log and approval prompts.
fn summarize(e: &UnsignedEvent) -> String {
    let text: String = e.content.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text.chars().take(80).collect();
    match e.kind {
        Kind::TextNote => format!("note: {text}"),
        Kind::Comment => format!("comment: {text}"),
        Kind::Reaction => format!("reaction {}", if text.is_empty() { "+" } else { &text }),
        Kind::Repost | Kind::GenericRepost => "repost".into(),
        k => format!("kind {}", k.as_u16()),
    }
}

impl Core {
    /// Where to send sensitive changes for confirmation (the app's dialog).
    pub fn set_confirmer(&self, tx: tokio::sync::mpsc::UnboundedSender<crate::ConfirmRequest>) {
        if let Ok(mut c) = self.confirmer.write() {
            *c = Some(tx);
        }
    }

    /// Ask the app to confirm a change. Nothing to ask (no app): yes.
    /// No answer within ten minutes, or the dialog went away: no.
    async fn confirm(&self, change: crate::describe::Change) -> bool {
        let Some(tx) = self.confirmer.read().ok().and_then(|c| c.clone()) else { return true };
        let (reply, answer) = tokio::sync::oneshot::channel();
        if tx.send(crate::ConfirmRequest { change, reply }).is_err() {
            return false;
        }
        matches!(tokio::time::timeout(std::time::Duration::from_secs(600), answer).await, Ok(Ok(true)))
    }

    /// What signing `next` over `current` changes, with people's names.
    pub async fn describe_change(
        &self,
        current: Option<&Event>,
        next: &UnsignedEvent,
    ) -> Option<crate::describe::Change> {
        if !crate::describe::is_sensitive(next.kind) {
            return None;
        }
        let mut people: Vec<PublicKey> = next.tags.public_keys().collect();
        if let Some(c) = current {
            people.extend(c.tags.public_keys());
        }
        people.sort();
        people.dedup();
        // Only the people who changed need names (follow lists are long).
        let before: std::collections::HashSet<PublicKey> =
            current.map(|c| c.tags.public_keys().collect()).unwrap_or_default();
        let after: std::collections::HashSet<PublicKey> = next.tags.public_keys().collect();
        let changed: Vec<PublicKey> = if next.kind == Kind::Custom(31871) {
            people
        } else {
            before.symmetric_difference(&after).copied().take(40).collect()
        };
        let mut names: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for p in self.profiles(&changed).await {
            if let Some(n) = crate::display_name(&p) {
                names.insert(p.pubkey.to_hex(), n);
            }
        }
        let name = |hex: &str| -> String {
            names.get(hex).cloned().unwrap_or_else(|| {
                PublicKey::from_hex(hex)
                    .ok()
                    .and_then(|p| p.to_bech32().ok())
                    .map(|n| format!("{}…{}", &n[..10], &n[n.len() - 4..]))
                    .unwrap_or_else(|| hex.chars().take(12).collect())
            })
        };
        crate::describe::describe(current, next, &name)
    }

    /// Sign and publish an event built by `builder`.
    pub async fn publish(
        self: &Arc<Self>,
        builder: EventBuilder,
        pow_choice: PowChoice,
        job: MiningJob,
    ) -> Result<Published, CoreError> {
        let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
        let account = signer.account();
        let prefs = self.prefs.read().await.clone();

        let mut unsigned =
            crate::add_mention_tags(add_client_tag(builder.finalize_unsigned(account), prefs.client_tag));
        // A new version of a list (replaceable or addressable) must be newer
        // than the one it replaces: two edits in the same second would
        // otherwise tie, and NIP-01 keeps the lower id, so an edit could
        // silently lose to the version it was meant to replace.
        let mut current: Option<Event> = None;
        if unsigned.kind.is_replaceable() || unsigned.kind.is_addressable() {
            let mut head = Filter::new().author(account).kind(unsigned.kind).limit(1);
            if unsigned.kind.is_addressable() {
                head = head.identifier(unsigned.tags.identifier().unwrap_or_default());
            }
            current = self.store.query(head.clone()).await.ok().and_then(|s| s.into_iter().next());
            if let Some(current) = &current {
                guard_list_shrink(current, &unsigned)?;
            }
            // One of your lists, and none is stored here: before publishing a
            // first one, make sure there really isn't one out there. Lists
            // load at sign-in, but a relay that was slow or down then would
            // leave a list unseen, and this edit (made from nothing) would
            // replace it.
            if current.is_none() && crate::ACCOUNT_LISTS.contains(&unsigned.kind.as_u16()) {
                let what = "the list this would replace";
                match self.client.fetch_events(head).timeout(Duration::from_secs(6)).await {
                    Ok(found) if found.is_empty() => {}
                    Ok(found) => {
                        self.announce(found.into_iter().collect());
                        return Err(CoreError::Publish(format!(
                            "not published: {what} had not loaded from your relays yet. It has now; please try again."
                        )));
                    }
                    Err(e) => {
                        return Err(CoreError::Publish(format!(
                            "not published: couldn't check your relays for {what} ({e}). Try again when they're reachable."
                        )));
                    }
                }
            }
            if let Some(current) = &current
                && current.created_at >= unsigned.created_at
            {
                unsigned.created_at = current.created_at + 1u64;
                unsigned.id = Some(EventId::compute(
                    &unsigned.pubkey,
                    &unsigned.created_at,
                    &unsigned.kind,
                    &unsigned.tags,
                    &unsigned.content,
                ));
            }
        }
        let bits = match pow_choice {
            PowChoice::Off => 0,
            PowChoice::Bits(b) => b.min(32),
            PowChoice::Default if prefs.pow_kinds.contains(&unsigned.kind.as_u16()) => prefs.pow_bits,
            PowChoice::Default => 0,
        };
        // How long each step took, for the log: a slow post should say why.
        let started = std::time::Instant::now();
        if bits > 0 {
            let base = unsigned.clone();
            let job = job.clone();
            unsigned = tokio::task::spawn_blocking(move || pow::mine(&base, bits, &job))
                .await
                .map_err(|e| CoreError::Publish(e.to_string()))?
                .ok_or(CoreError::Cancelled)?;
        }

        // Sensitive changes: described for the audit log, and confirmed
        // first unless it's a single add or remove.
        let change = self.describe_change(current.as_ref(), &unsigned).await;
        if let Some(change) = &change
            && change.confirm
            && !self.confirm(change.clone()).await
        {
            let audit = AuditEntry {
                at: Timestamp::now().as_secs(),
                account: account.to_bytes(),
                kind: unsigned.kind.as_u16(),
                event_id: None,
                outcome: "cancelled".into(),
                summary: format!("{}: {}", change.title, change.lines.join("; ")).chars().take(500).collect(),
            };
            let _ = self.store.record_signature(audit).await;
            return Err(CoreError::Cancelled);
        }
        let summary = match &change {
            Some(c) if !c.lines.is_empty() => {
                format!("{}: {}", c.title, c.lines.join("; ")).chars().take(500).collect()
            }
            _ => summarize(&unsigned),
        };
        let kind = unsigned.kind.as_u16();
        let mined = started.elapsed();
        let signed = signer.sign(unsigned).await;
        let signing = started.elapsed() - mined;
        let (outcome, event_id) = match &signed {
            Ok(e) => ("signed", Some(e.id.to_bytes())),
            Err(nm_signer::SignerError::Declined(_)) => ("declined", None),
            Err(_) => ("failed", None),
        };
        let audit = AuditEntry {
            at: Timestamp::now().as_secs(),
            account: account.to_bytes(),
            kind,
            event_id,
            outcome: outcome.into(),
            summary,
        };
        if let Err(e) = self.store.record_signature(audit).await {
            tracing::warn!("couldn't write the audit log: {e}");
        }
        let event = signed?;
        if bits > 0 && pow::pow_of(&event) < bits {
            return Err(CoreError::Publish("the signer changed the event and lost its proof of work".into()));
        }

        // Saved locally first, so a failed send never loses it.
        use nm_store::nostr_database::NostrDatabase;
        if let Err(e) = self.store.save_event(&event).await {
            tracing::warn!("couldn't save my event locally: {e}");
        }
        self.announce(vec![event.clone()]);

        // Broadcast relays get every post too (kept to public events).
        let broadcast: Vec<RelayUrl> = prefs.broadcast_relays.iter().filter_map(|u| RelayUrl::parse(u).ok()).collect();
        if !broadcast.is_empty() && !matches!(event.kind.as_u16(), 1059 | 13 | 14 | 15 | 24133 | 22242 | 27235) {
            let (client, event) = (self.client.clone(), event.clone());
            tokio::spawn(async move {
                // By name only: with WRITE they'd get the private kinds too.
                for r in &broadcast {
                    let _ = client.add_relay(r.clone()).capabilities(RelayCapabilities::GOSSIP).await;
                }
                let _ = client.send_event(&event).to(broadcast).await;
            });
        }
        let before_sending = started.elapsed();
        let accepted_by = self.send_until_accepted(&event).await;
        tracing::info!(
            "published kind {kind}: proof of work ({bits} bits) and approval {mined:.1?}, signing {signing:.1?}, first relay {:.1?}{}",
            started.elapsed() - before_sending,
            if accepted_by == 0 { " (none accepted it)" } else { "" }
        );
        Ok(Published { event, accepted_by })
    }

    /// The relays you write to, to send to directly. Asked of the pool when
    /// it answers at once, and remembered for when it doesn't: the pool
    /// keeps its relays behind one lock, a send holds that lock until every
    /// relay has answered or timed out, and once a relay is being added
    /// (which happens all the time, as people's relays are looked up)
    /// everything else queues behind the two of them. A post made while an
    /// earlier one was still waiting on a slow relay sat there for seconds.
    async fn write_relays(&self) -> Vec<Relay> {
        let asked = self.client.relays().with_capabilities(RelayCapabilities::WRITE);
        match tokio::time::timeout(Duration::from_millis(30), asked).await {
            Ok(found) => {
                let found: Vec<Relay> = found.into_values().collect();
                *self.write_relays.lock().expect("not poisoned") = found.clone();
                found
            }
            Err(_) => self.write_relays.lock().expect("not poisoned").clone(),
        }
    }

    /// Keep the remembered write relays current (they change when you edit
    /// your relay list), so a post never has to wait to learn them.
    pub(crate) fn spawn_write_relay_watch(self: Arc<Self>) {
        tokio::spawn(async move {
            loop {
                let found = self.client.relays().with_capabilities(RelayCapabilities::WRITE).await;
                *self.write_relays.lock().expect("not poisoned") = found.into_values().collect();
                tokio::time::sleep(Duration::from_secs(20)).await;
            }
        });
    }

    /// Send to every relay it belongs on, and answer as soon as one accepts
    /// it: the rest carry on in the background. Waiting for all of them made
    /// every post take as long as the slowest relay (ten seconds and more
    /// for one that's down, or while a mentioned person's relays are looked
    /// up). Returns 0 when none has accepted it within 15 seconds.
    async fn send_until_accepted(self: &Arc<Self>, event: &Event) -> usize {
        // Listening before sending, so the first answer can't be missed.
        let mut answers = self.client.notifications();
        let id = event.id;
        // Your own relays first, each on its own and at once.
        for relay in self.write_relays().await {
            let event = event.clone();
            tokio::spawn(async move {
                // A relay that isn't connected this instant (the phone has
                // just woken and every connection is being made afresh)
                // gets the note as soon as it is: sent straight away it
                // went nowhere, and nothing sent it again. And one whose
                // connection turned out to be dead gets a second go.
                for _ in 0..2 {
                    let started = std::time::Instant::now();
                    while relay.status() != RelayStatus::Connected && started.elapsed() < Duration::from_secs(25) {
                        tokio::time::sleep(Duration::from_millis(150)).await;
                    }
                    match relay.send_event(&event).await {
                        Ok(_) => return,
                        Err(e) => tracing::debug!("{} didn't take it: {e}", relay.url()),
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            });
        }
        // Then the full routing (people mentioned, relay hints), which may
        // have to look relays up, or wait its turn, before it sends anything.
        // It doesn't wait for answers: that would hold the pool's lock (see
        // `write_relays`) for as long as the slowest relay takes, and slow
        // everything else the app asks of its relays meanwhile. The answers
        // are heard below either way.
        let (client, sending) = (self.client.clone(), event.clone());
        tokio::spawn(async move {
            let send = client.send_event(&sending).ack_policy(AckPolicy::none());
            match tokio::time::timeout(Duration::from_secs(30), send).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::warn!("send failed: {e}"),
                Err(_) => tracing::warn!("send timed out"),
            }
        });
        let first = async {
            while let Some(n) = answers.next().await {
                if let ClientNotification::Message { message, .. } = n
                    && let RelayMessage::Ok { event_id, status: true, .. } = message.as_ref()
                    && *event_id == id
                {
                    return;
                }
            }
            std::future::pending::<()>().await
        };
        tokio::select! {
            _ = first => 1,
            _ = tokio::time::sleep(Duration::from_secs(15)) => 0,
        }
    }

    /// Send an event as it is (already signed: nothing is signed again) to
    /// all your relays: outbox, inbox, broadcast relays and the ones you
    /// started with. Private kinds (DMs, gift wraps, signer traffic) are
    /// never broadcast. Returns (accepted by, asked).
    pub async fn broadcast_event(self: &Arc<Self>, id: &EventId) -> Result<(usize, usize), CoreError> {
        if self.event(id).await.is_none() {
            self.fetch_by_ids(&[*id], &[]).await;
        }
        let event = self.event(id).await.ok_or(CoreError::NotFound)?;
        if matches!(event.kind.as_u16(), 4 | 13 | 14 | 15 | 1059 | 24133 | 22242 | 27235 | 23194 | 23195) {
            return Err(CoreError::Publish("private messages and signer traffic are never broadcast".into()));
        }
        event.verify().map_err(|_| CoreError::Publish("that event's signature doesn't check out".into()))?;
        let mut targets: Vec<RelayUrl> = Vec::new();
        let config = self.relay_config().await;
        for u in config.outbox.iter().chain(&config.inbox).chain(&config.broadcast) {
            if let Ok(r) = RelayUrl::parse(u) {
                targets.push(r);
            }
        }
        targets.extend(self.bootstrap_relays.iter().cloned());
        targets.sort();
        targets.dedup();
        targets.retain(|r| !self.relay_blocked(r));
        if targets.is_empty() {
            return Err(CoreError::Publish("you have no relays set up to broadcast to".into()));
        }
        for r in &targets {
            let _ = self.client.add_relay(r.clone()).capabilities(RelayCapabilities::GOSSIP).await;
            let _ = self.client.try_connect_relay(r.clone(), Duration::from_secs(3)).await;
        }
        let asked = targets.len();
        let accepted =
            match tokio::time::timeout(Duration::from_secs(15), self.client.send_event(&event).to(targets)).await {
                Ok(Ok(output)) => output.success.len(),
                Ok(Err(e)) => return Err(CoreError::Publish(format!("broadcast failed: {e}"))),
                Err(_) => 0,
            };
        Ok((accepted, asked))
    }

    /// The event as raw JSON (pretty), from the store or relays.
    pub async fn event_json(self: &Arc<Self>, id: &EventId) -> Option<String> {
        if self.event(id).await.is_none() {
            self.fetch_by_ids(&[*id], &[]).await;
        }
        let e = self.event(id).await?;
        serde_json::from_str::<serde_json::Value>(&e.as_json()).ok().and_then(|v| serde_json::to_string_pretty(&v).ok())
    }

    /// Look an event up in the local store.
    pub async fn event(&self, id: &EventId) -> Option<Event> {
        use nm_store::nostr_database::NostrDatabase;
        self.store.event_by_id(id).await.ok().flatten()
    }

    /// An event to act on (reply to, react to, repost). A note can be on
    /// screen without being in the store: a repost carries its original
    /// inside it, and that is what the column shows. So: the store, then a
    /// repost we hold that carries it (kept from then on), then relays.
    pub async fn wanted(self: &Arc<Self>, id: &EventId) -> Option<Event> {
        if let Some(found) = self.event(id).await {
            return Some(found);
        }
        let reposts = Filter::new().kinds([Kind::Repost, Kind::GenericRepost]).event(*id);
        for repost in
            self.store.query(reposts).await.map(|found| found.into_iter().collect::<Vec<_>>()).unwrap_or_default()
        {
            if let Ok(inner) = Event::from_json(&repost.content)
                && inner.id == *id
                && inner.verify().is_ok()
            {
                let _ = self.store.save_event(&inner).await;
                return Some(inner);
            }
        }
        self.fetch_by_ids(&[*id], &[]).await.into_iter().find(|e| e.id == *id)
    }

    /// A new short note.
    pub async fn post_note(
        self: &Arc<Self>,
        text: &str,
        pow: PowChoice,
        job: MiningJob,
    ) -> Result<Published, CoreError> {
        self.publish(EventBuilder::new(Kind::TextNote, text), pow, job).await
    }

    /// A new note with uploaded media (URLs appended, NIP-92 imeta tags).
    pub async fn post_note_with_media(
        self: &Arc<Self>,
        text: &str,
        media: &[crate::Uploaded],
        pow: PowChoice,
        job: MiningJob,
    ) -> Result<Published, CoreError> {
        let (content, tags) = crate::note_with_media(text, media);
        self.publish(EventBuilder::new(Kind::TextNote, content).tags(tags), pow, job).await
    }

    /// Reply to an event. Always a NIP-22 comment (kind 1111), also for kind 1
    /// notes (allowed since NIP-22's 2026 revision); Nevermore still reads
    /// kind 1 replies from other clients.
    pub async fn reply(
        self: &Arc<Self>,
        parent: &EventId,
        text: &str,
        media: &[crate::Uploaded],
        pow: PowChoice,
        job: MiningJob,
    ) -> Result<Published, CoreError> {
        self.reply_with(parent, text, media, &crate::PostExtras::default(), pow, job).await
    }

    /// A reply with extras (content warning, custom emoji).
    pub async fn reply_with(
        self: &Arc<Self>,
        parent: &EventId,
        text: &str,
        media: &[crate::Uploaded],
        extras: &crate::PostExtras,
        pow: PowChoice,
        job: MiningJob,
    ) -> Result<Published, CoreError> {
        // Media: URLs appended to the text, NIP-92 imeta tags (as for notes).
        let (content, mut tags) = crate::note_with_media(text, media);
        tags.extend(extras.tags(&content));
        let builder = self.comment_builder(parent, &content).await?;
        self.publish(builder.tags(tags), pow, job).await
    }

    /// A NIP-22 comment on `parent`, rooted where its thread is rooted.
    pub(crate) async fn comment_builder(
        self: &Arc<Self>,
        parent: &EventId,
        content: &str,
    ) -> Result<EventBuilder, CoreError> {
        let parent = self.wanted(parent).await.ok_or(CoreError::NotFound)?;
        let target = |e: &Event| CommentTarget::event(e.id, e.kind, Some(e.pubkey), None);
        // The thread's root: a comment's root scope, a kind 1 reply's NIP-10
        // root, or the parent itself.
        let nip10_root = |e: &Event| {
            e.tags.iter().find_map(|t| {
                let s = t.as_slice();
                (s.first().map(String::as_str) == Some("e") && s.get(3).map(String::as_str) == Some("root"))
                    .then(|| EventId::from_hex(&s[1]).ok())
                    .flatten()
            })
        };
        let mut builder = CommentBuilder::new(content, target(&parent));
        if parent.kind == Kind::Comment {
            if let Some(root) = nip22::extract_root(&parent) {
                builder = builder.root(root);
            }
        } else if let Some(root_id) = (parent.kind == Kind::TextNote).then(|| nip10_root(&parent)).flatten()
            && let Some(root) = self.event(&root_id).await
        {
            builder = builder.root(target(&root));
        } else {
            builder = builder.root(target(&parent));
        }
        Ok(builder.into_event_builder())
    }

    /// Post a voice note (NIP-A0): upload the recording to your Blossom
    /// servers, then publish kind 1222, or kind 1244 (NIP-22 shaped) when
    /// replying. `waveform` is optional (0–100 values).
    pub async fn post_voice(
        self: &Arc<Self>,
        bytes: Vec<u8>,
        name: &str,
        duration_secs: u64,
        waveform: &[u8],
        parent: Option<&EventId>,
    ) -> Result<Published, CoreError> {
        if duration_secs > 600 {
            return Err(CoreError::Publish("voice notes are meant to be short (a minute or so)".into()));
        }
        let up = self.upload(bytes, name).await?;
        let mut imeta = vec![
            "imeta".to_string(),
            format!("url {}", up.url),
            format!("m {}", up.mime),
            format!("x {}", up.sha256),
            format!("size {}", up.size),
        ];
        if duration_secs > 0 {
            imeta.push(format!("duration {duration_secs}"));
        }
        if !waveform.is_empty() {
            let w: Vec<String> = waveform.iter().take(100).map(|v| v.min(&100).to_string()).collect();
            imeta.push(format!("waveform {}", w.join(" ")));
        }
        imeta.extend(up.mirrors.iter().map(|m| format!("fallback {m}")));
        let imeta = Tag::parse(imeta).map_err(|e| CoreError::Publish(e.to_string()))?;
        let builder = match parent {
            None => EventBuilder::new(Kind::from(crate::feeds::KIND_VOICE), &up.url)
                .tags([imeta, Tag::parse(["alt", "Voice message"]).expect("valid alt tag")]),
            Some(parent) => {
                // The same NIP-22 tags a text reply gets, on kind 1244.
                let mut b = self.comment_builder(parent, &up.url).await?;
                b.kind = Kind::from(crate::feeds::KIND_VOICE_REPLY);
                b.tags([imeta, Tag::parse(["alt", "Voice reply"]).expect("valid alt tag")])
            }
        };
        self.publish(builder, PowChoice::Off, MiningJob::new()).await
    }

    /// React to an event ("+" is a like).
    pub async fn react(self: &Arc<Self>, target: &EventId, reaction: &str) -> Result<Published, CoreError> {
        let target = self.wanted(target).await.ok_or(CoreError::NotFound)?;
        let builder = ReactionBuilder::new(ReactionTarget::new(&target, None), reaction).into_event_builder();
        self.publish(builder, PowChoice::Off, MiningJob::new()).await
    }

    /// Repost an event (kind 6 for notes, 16 for anything else).
    pub async fn repost(self: &Arc<Self>, target: &EventId) -> Result<Published, CoreError> {
        let target = self.wanted(target).await.ok_or(CoreError::NotFound)?;
        let builder = RepostBuilder::new(&target).into_event_builder();
        self.publish(builder, PowChoice::Off, MiningJob::new()).await
    }

    /// Relays that asked you to sign in (NIP-42) and haven't been allowed.
    pub fn relay_auth_requests(&self) -> Vec<String> {
        self.auth.requests()
    }

    /// Allow (or stop allowing) a relay to have you sign in. Allowing it
    /// reconnects, so it can ask again and get an answer.
    pub async fn set_relay_auth(self: &Arc<Self>, url: &str, allow: bool) -> Result<(), CoreError> {
        let key = crate::relay_auth::key(url);
        let mut prefs = self.prefs().await;
        prefs.auth_relays.retain(|u| crate::relay_auth::key(u) != key);
        if allow {
            prefs.auth_relays.push(key.clone());
        }
        // Allowing it reconnects (set_prefs), so it can ask again.
        self.set_prefs(prefs).await
    }

    /// Current posting preferences.
    pub async fn prefs(&self) -> crate::prefs::Prefs {
        self.prefs.read().await.clone()
    }

    /// Change and save posting preferences.
    pub async fn set_prefs(self: &Arc<Self>, prefs: crate::prefs::Prefs) -> Result<(), CoreError> {
        self.set_prefs_quietly(prefs).await?;
        self.changed_locally(crate::sync::D_PREFS).await;
        Ok(())
    }

    /// Change preferences on this device only (e.g. ones that arrived by sync).
    pub(crate) async fn set_prefs_quietly(&self, prefs: crate::prefs::Prefs) -> Result<(), CoreError> {
        let prefs = prefs.sanitized();
        prefs.save(&self.store).await?;
        self.auth.set_allowed(&prefs.auth_relays);
        self.auth.set_policy(crate::relay_auth::Policy::parse(&prefs.auth_policy));
        self.reconnect_newly_allowed();
        *self.prefs.write().await = prefs;
        self.load_safelist().await;
        // Some prefs change what columns collapse.
        let _ = self.events.send(crate::CoreEvent::TrustUpdated);
        Ok(())
    }
}

impl Core {
    /// Follow or unfollow someone by editing the account's newest contact list.
    ///
    /// Safety: a contact list is replaced wholesale, so publishing one built
    /// from an incomplete copy wipes follows. This only edits a list we
    /// actually have, keeps every other tag and the content unchanged, and
    /// changes exactly one entry.
    pub async fn set_following(self: &Arc<Self>, who: &PublicKey, follow: bool) -> Result<Published, CoreError> {
        use nm_store::nostr_database::NostrDatabase;
        let account = self.account().await.ok_or(CoreError::SignedOut)?;
        if !self.lists_ready().await {
            return Err(CoreError::Publish(
                "your lists haven't loaded from your relays yet, so changing follows now could erase them. Try again in a moment.".into(),
            ));
        }
        let filter = Filter::new().author(account).kind(Kind::ContactList).limit(1);
        let current = self.store.query(filter).await.ok().and_then(|s| s.into_iter().next()).ok_or_else(|| {
            CoreError::Publish(
                "your follow list hasn't loaded yet, so changing it now could erase it. Try again in a moment.".into(),
            )
        })?;
        let tags = edit_contact_tags(&current, who, follow);
        let builder = EventBuilder::new(Kind::ContactList, current.content.clone()).tags(tags);
        self.publish(builder, PowChoice::Off, MiningJob::new()).await
    }

    /// Follow someone's new key and unfollow their old one, in one change
    /// (one approval). Everything else in the list is kept.
    pub async fn switch_follow(self: &Arc<Self>, old: &PublicKey, new: &PublicKey) -> Result<Published, CoreError> {
        use nm_store::nostr_database::NostrDatabase;
        let account = self.account().await.ok_or(CoreError::SignedOut)?;
        if !self.lists_ready().await {
            return Err(CoreError::Publish(
                "your lists haven't loaded from your relays yet, so changing follows now could erase them. Try again in a moment.".into(),
            ));
        }
        let filter = Filter::new().author(account).kind(Kind::ContactList).limit(1);
        let current = self.store.query(filter).await.ok().and_then(|s| s.into_iter().next()).ok_or_else(|| {
            CoreError::Publish(
                "your follow list hasn't loaded yet, so changing it now could erase it. Try again in a moment.".into(),
            )
        })?;
        let tags = switch_contact_tags(&current, old, new);
        let builder = EventBuilder::new(Kind::ContactList, current.content.clone()).tags(tags);
        self.publish(builder, PowChoice::Off, MiningJob::new()).await
    }
}

/// The contact list's tags with `old` swapped for `new` (kept in old's
/// place, with its relay hint and petname dropped since they were for the
/// old key). Nothing else changes.
pub(crate) fn switch_contact_tags(list: &Event, old: &PublicKey, new: &PublicKey) -> Vec<Tag> {
    let (old_hex, new_hex) = (old.to_hex(), new.to_hex());
    let is = |t: &Tag, hex: &str| t.kind() == "p" && t.content() == Some(hex);
    let had_new = list.tags.iter().any(|t| is(t, &new_hex));
    let mut tags = Vec::new();
    let mut placed = had_new;
    for t in list.tags.iter() {
        if is(t, &old_hex) {
            if !placed {
                tags.push(Tag::public_key(*new));
                placed = true;
            }
        } else {
            tags.push(t.clone());
        }
    }
    if !placed {
        tags.push(Tag::public_key(*new));
    }
    tags
}

/// The contact list's tags with exactly one follow added or removed.
pub(crate) fn edit_contact_tags(list: &Event, who: &PublicKey, follow: bool) -> Vec<Tag> {
    let hex = who.to_hex();
    let is_them = |t: &Tag| t.kind() == "p" && t.content() == Some(hex.as_str());
    let mut tags: Vec<Tag> = list.tags.iter().filter(|t| !(is_them(t))).cloned().collect();
    if follow {
        tags.push(Tag::public_key(*who));
    }
    tags
}

/// Follow and mute lists only ever change a little at a time (one follow,
/// one mute, or a batch added). A new version that drops much of the
/// current one is refused: a bug or a half-loaded list must never wipe
/// someone's contacts or mutes.
pub(crate) fn guard_list_shrink(current: &Event, next: &UnsignedEvent) -> Result<(), CoreError> {
    if !matches!(next.kind, Kind::ContactList | Kind::MuteList) {
        return Ok(());
    }
    let (before, after) = (current.tags.len(), next.tags.len());
    // (The private part of a mute list is guarded where it's edited: the
    // edit is refused if that part can't be read.)
    let dropped = before.saturating_sub(after);
    if dropped > 5 && dropped * 5 > before {
        let what = if next.kind == Kind::ContactList { "follow" } else { "mute" };
        return Err(CoreError::Publish(format!(
            "not publishing: this would shrink your {what} list from {before} to {after} entries"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod follow_tests {
    use super::*;

    #[test]
    fn switching_keys_swaps_one_follow_and_keeps_the_rest() {
        let me = Keys::generate();
        let (old, new, other) =
            (Keys::generate().public_key(), Keys::generate().public_key(), Keys::generate().public_key());
        let list = EventBuilder::new(Kind::ContactList, "{}")
            .tags([Tag::public_key(other), Tag::public_key(old), Tag::hashtag("keep")])
            .finalize(&me)
            .unwrap();
        let tags = switch_contact_tags(&list, &old, &new);
        let ps: Vec<PublicKey> = Tags::from_list(tags.clone()).public_keys().collect();
        assert_eq!(ps, vec![other, new]);
        assert_eq!(tags.len(), 3, "other tags kept");
        // Already following the new key: just drop the old one.
        let both = EventBuilder::new(Kind::ContactList, "")
            .tags([Tag::public_key(old), Tag::public_key(new)])
            .finalize(&me)
            .unwrap();
        let ps: Vec<PublicKey> = Tags::from_list(switch_contact_tags(&both, &old, &new)).public_keys().collect();
        assert_eq!(ps, vec![new]);
    }

    #[test]
    fn editing_follows_keeps_everything_else() {
        let me = Keys::generate();
        let (a, b, c) = (Keys::generate().public_key(), Keys::generate().public_key(), Keys::generate().public_key());
        let list = EventBuilder::new(Kind::ContactList, "{\"wss://relay.example\":{}}")
            .tags([Tag::public_key(a), Tag::public_key(b), Tag::parse(["t", "nostr"]).unwrap()])
            .finalize(&me)
            .unwrap();
        let added = edit_contact_tags(&list, &c, true);
        assert_eq!(added.len(), 4);
        let removed = edit_contact_tags(&list, &a, false);
        assert_eq!(removed.len(), 2);
        assert!(removed.iter().any(|t| t.kind() == "t"), "non-follow tags survive");
        assert!(!removed.iter().any(|t| t.content() == Some(a.to_hex().as_str())));
        // Following someone already followed doesn't duplicate them.
        assert_eq!(edit_contact_tags(&list, &a, true).iter().filter(|t| t.kind() == "p").count(), 2);
    }
}

/// Profile fields Nevermore edits. Everything else in the profile JSON is kept.
pub const PROFILE_FIELDS: &[&str] =
    &["name", "display_name", "about", "picture", "banner", "website", "nip05", "lud16", "shape"];

/// Merge edited fields into the current profile JSON, keeping unknown fields.
/// Empty values remove the field.
pub(crate) fn merge_profile(current: &str, edits: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut obj: serde_json::Map<String, serde_json::Value> = serde_json::from_str(current).unwrap_or_default();
    for key in PROFILE_FIELDS {
        if let Some(v) = edits.get(*key) {
            match v.as_str().map(str::trim) {
                Some("") | None => {
                    obj.remove(*key);
                }
                Some(text) => {
                    obj.insert((*key).to_string(), serde_json::Value::String(text.to_string()));
                }
            }
        }
    }
    serde_json::Value::Object(obj).to_string()
}

impl Core {
    /// Edit your profile (kind 0). Only the fields in `edits` change; fields
    /// Nevermore doesn't know (other clients' extras, Ditto's shape…) stay.
    pub async fn update_profile(
        self: &Arc<Self>,
        edits: serde_json::Map<String, serde_json::Value>,
    ) -> Result<Published, CoreError> {
        use nm_store::nostr_database::NostrDatabase;
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        if !self.lists_ready().await {
            return Err(CoreError::Publish(
                "your profile hasn't loaded from your relays yet, so saving now could lose fields. Try again in a moment.".into(),
            ));
        }
        let current = self
            .store
            .query(Filter::new().author(me).kind(Kind::Metadata).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next());
        let content = merge_profile(current.as_ref().map(|e| e.content.as_str()).unwrap_or("{}"), &edits);
        // Keep any tags the old profile had (e.g. NIP-39 identities).
        let tags: Vec<Tag> = current.map(|e| e.tags.iter().cloned().collect()).unwrap_or_default();
        self.publish(EventBuilder::new(Kind::Metadata, content).tags(tags), PowChoice::Off, MiningJob::new()).await
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn merging_keeps_unknown_fields_and_clears_empty_ones() {
        let current = r#"{"name":"derek","about":"old","shape":"🌙","lud16":"x@y.z"}"#;
        let mut edits = serde_json::Map::new();
        edits.insert("about".into(), "new about".into());
        edits.insert("lud16".into(), "".into());
        edits.insert("evil".into(), "ignored".into());
        let merged: serde_json::Value = serde_json::from_str(&merge_profile(current, &edits)).unwrap();
        assert_eq!(merged["about"], "new about");
        assert_eq!(merged["shape"], "🌙", "Ditto's shape survives");
        assert_eq!(merged["name"], "derek");
        assert!(merged.get("lud16").is_none(), "emptied field removed");
        assert!(merged.get("evil").is_none(), "only known fields are edited");
    }
}

#[cfg(test)]
mod shrink_tests {
    use super::*;

    fn list(keys: &Keys, kind: Kind, n: usize, content: &str) -> Event {
        let tags = (0..n).map(|_| Tag::public_key(Keys::generate().public_key()));
        EventBuilder::new(kind, content).tags(tags).finalize(keys).unwrap()
    }

    #[test]
    fn small_edits_pass_and_big_drops_are_refused() {
        let me = Keys::generate();
        let current = list(&me, Kind::ContactList, 100, "");
        let next = |n| list(&me, Kind::ContactList, n, "").unsigned_for_test();
        assert!(guard_list_shrink(&current, &next(99)).is_ok(), "unfollow one");
        assert!(guard_list_shrink(&current, &next(150)).is_ok(), "follow many");
        assert!(guard_list_shrink(&current, &next(85)).is_ok(), "drop 15 of 100");
        assert!(guard_list_shrink(&current, &next(0)).is_err(), "wipe");
        assert!(guard_list_shrink(&current, &next(70)).is_err(), "drop 30 of 100");
        // A small list can lose a few.
        let small = list(&me, Kind::ContactList, 4, "");
        assert!(guard_list_shrink(&small, &next(0)).is_ok());
    }

    trait ForTest {
        fn unsigned_for_test(self) -> UnsignedEvent;
    }
    impl ForTest for Event {
        fn unsigned_for_test(self) -> UnsignedEvent {
            EventBuilder::new(self.kind, self.content.clone()).tags(self.tags.clone()).finalize_unsigned(self.pubkey)
        }
    }
}
