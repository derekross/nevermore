//! `Alerts`: notifications that pop up on the desktop while Nevermore is
//! open but not what you're looking at. What alerts is worked out in
//! nm-view, shared with the phone; this asks the desktop to show it and
//! opens what you click. Linux only: the desktop's notification service.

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
        /// This system can show them.
        #[qproperty(bool, available, READ, CONSTANT)]
        /// What alerts on this computer: {messages, replies, mentions, zaps, reactions, reposts, text}.
        #[qproperty(QString, settings, READ, NOTIFY = changed)]
        type Alerts = super::AlertsRust;

        #[qsignal]
        fn changed(self: Pin<&mut Alerts>);
        /// You clicked one: what to open.
        #[qsignal]
        fn clicked(self: Pin<&mut Alerts>, link: &QString);
        /// Something new arrived: count the bell again.
        #[qsignal]
        fn arrived(self: Pin<&mut Alerts>);
        /// Start (once signed in; more calls do nothing).
        #[qinvokable]
        fn start(self: Pin<&mut Alerts>);
        #[qinvokable]
        fn set(self: Pin<&mut Alerts>, key: &QString, on: bool);
        /// You're looking at Nevermore: nothing pops up, and what did goes.
        #[qinvokable]
        fn looking(self: &Alerts, yes: bool);
    }

    impl cxx_qt::Threading for Alerts {}
}

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_view::alerts::{Alert, Wants};
use serde::{Deserialize, Serialize};

use crate::app;

/// Kept on this computer, not synced: a phone has its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    #[serde(flatten)]
    wants: Wants,
    /// Show what was written, not only who wrote.
    text: bool,
}

#[derive(Default)]
struct Shared {
    settings: Mutex<Settings>,
    looking: AtomicBool,
}

pub struct AlertsRust {
    available: bool,
    settings: QString,
    started: bool,
    shared: Arc<Shared>,
}

impl Default for AlertsRust {
    fn default() -> Self {
        Self {
            available: cfg!(target_os = "linux"),
            settings: json(&Settings::default()),
            started: false,
            shared: Default::default(),
        }
    }
}

fn json(s: &Settings) -> QString {
    QString::from(serde_json::to_string(s).unwrap_or_default().as_str())
}

/// Where the settings are kept.
const SCOPE: &str = "settings";
const NAME: &str = "alerts";

/// What a click on an alert opens.
fn link(a: &Alert) -> String {
    match (a.sort, a.open.as_str()) {
        ("message", "") => "messages".into(),
        ("message", conversation) => format!("dm:{conversation}"),
        (_, "") => "notifications".into(),
        (_, note) => format!("thread:{note}"),
    }
}

/// An alert's two lines. Names and notes are other people's text: some
/// desktops read markup in the second line, so it's escaped there.
fn lines(a: &Alert, text: bool) -> (String, String) {
    let escape = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    if text && !a.text.is_empty() {
        (format!("{} {}", a.who, a.did).trim().into(), escape(&a.text))
    } else {
        (a.who.clone(), escape(&a.did))
    }
}

impl qobject::Alerts {
    pub fn start(mut self: Pin<&mut Self>) {
        if self.started {
            return;
        }
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().started = true;
        let shared = self.shared.clone();
        let qt = self.qt_thread();
        // The bell counts what's stored, so notifications are followed
        // whether or not a column shows them, and alerts or not.
        app::spawn(core.clone().follow_notifications());
        let offset = cxx_qt_lib::QDateTime::current_date_time().offset_from_utc() as i64;
        app::spawn(async move {
            if let Ok(Some(saved)) = core.store().value(SCOPE, NAME).await
                && let Ok(saved) = serde_json::from_str::<Settings>(&saved)
            {
                *shared.settings.lock().unwrap() = saved;
                let _ = qt.queue(move |mut this| {
                    this.as_mut().rust_mut().settings = json(&saved);
                    this.changed();
                });
            }
            // A test run keeps to itself unless it's alerts being tested.
            if app::get().ephemeral && std::env::var_os("NEVERMORE_TEST_ALERTS").is_none() {
                return;
            }
            let (to_open, to_count) = (qt.clone(), qt);
            let desktop = desktop::Desktop::new(move |link| {
                let _ = to_open.queue(move |this| this.clicked(&QString::from(link.as_str())));
            });
            let (asked, said) = (shared.clone(), shared);
            let wants = move || {
                let looking = asked.looking.load(Ordering::Relaxed);
                (!looking).then(|| asked.settings.lock().unwrap().wants)
            };
            nm_view::alerts::watch(core, offset, wants, move |alerts| {
                let text = said.settings.lock().unwrap().text;
                desktop.show(&alerts, text);
                let _ = to_count.queue(|this| this.arrived());
            })
            .await;
        });
    }

    pub fn set(mut self: Pin<&mut Self>, key: &QString, on: bool) {
        let settings = {
            let mut s = self.shared.settings.lock().unwrap();
            match key.to_string().as_str() {
                "messages" => s.wants.messages = on,
                "replies" => s.wants.replies = on,
                "mentions" => s.wants.mentions = on,
                "zaps" => s.wants.zaps = on,
                "reactions" => s.wants.reactions = on,
                "reposts" => s.wants.reposts = on,
                "text" => s.text = on,
                _ => return,
            }
            *s
        };
        self.as_mut().rust_mut().settings = json(&settings);
        self.changed();
        let Some(core) = app::core() else { return };
        app::spawn(async move {
            let saved = serde_json::to_string(&settings).unwrap_or_default();
            if let Err(e) = core.store().set_value(SCOPE, NAME, &saved).await {
                tracing::warn!("couldn't save what alerts: {e}");
            }
        });
    }

    pub fn looking(&self, yes: bool) {
        // (A test window with no screen always counts as in use.)
        let yes = yes && std::env::var_os("NEVERMORE_TEST_ALERTS").is_none_or(|v| v != "away");
        if self.shared.looking.swap(yes, Ordering::Relaxed) != yes && yes {
            desktop::clear();
        }
    }
}

#[cfg(target_os = "linux")]
mod desktop {
    //! The desktop's notification service (org.freedesktop.Notifications).

    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};

    use nm_view::alerts::Alert;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::Value;

    /// More than this at once becomes one.
    const AT_ONCE: usize = 4;

    /// What's on show: an alert's key, its number, and what a click opens.
    type Shown = Arc<Mutex<Vec<(String, u32, String)>>>;
    static SHOWN: OnceLock<(Connection, Shown)> = OnceLock::new();

    pub struct Desktop;

    fn service(c: &Connection) -> zbus::Result<Proxy<'static>> {
        Proxy::new(
            c,
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
        )
    }

    impl Desktop {
        pub fn new(open: impl Fn(String) + Send + 'static) -> Self {
            // Its own thread: connecting and listening both block.
            let _ = std::thread::Builder::new().name("alerts".into()).spawn(move || {
                let listen = || -> zbus::Result<()> {
                    let connection = Connection::session()?;
                    let shown = Shown::default();
                    let proxy = service(&connection)?;
                    let clicks = proxy.receive_signal("ActionInvoked")?;
                    let _ = SHOWN.set((connection, shown.clone()));
                    for message in clicks {
                        // Every app's clicks arrive here: only ours count.
                        let Ok((number, _action)) = message.body().deserialize::<(u32, String)>() else { continue };
                        let link = {
                            let mut shown = shown.lock().unwrap();
                            let at = shown.iter().position(|(_, n, _)| *n == number);
                            at.map(|at| shown.remove(at).2)
                        };
                        if let Some(link) = link {
                            open(link);
                        }
                    }
                    Ok(())
                };
                if let Err(e) = listen() {
                    tracing::info!("no desktop notifications here: {e}");
                }
            });
            Self
        }

        pub fn show(&self, alerts: &[Alert], text: bool) {
            let alerts: Vec<(String, (String, String), String)> = if alerts.len() > AT_ONCE {
                let all = format!("{} new notifications", alerts.len());
                vec![("many".into(), ("Nevermore".into(), all), "notifications".into())]
            } else {
                alerts.iter().map(|a| (a.key.clone(), super::lines(a, text), super::link(a))).collect()
            };
            let _ = std::thread::Builder::new().name("alert".into()).spawn(move || {
                for (key, lines, link) in alerts {
                    if let Err(e) = post(&key, &lines, &link) {
                        tracing::info!("couldn't show a desktop notification: {e}");
                    }
                }
            });
        }
    }

    fn post(key: &str, (title, body): &(String, String), link: &str) -> zbus::Result<()> {
        let Some((connection, shown)) = SHOWN.get() else { return Ok(()) };
        let before = shown.lock().unwrap().iter().find(|(k, _, _)| k == key).map_or(0, |(_, n, _)| *n);
        let hints: HashMap<&str, Value> =
            [("desktop-entry", Value::from("nevermore")), ("category", Value::from("im.received"))].into();
        let actions = ["default", "Open"];
        let number: u32 = service(connection)?
            .call("Notify", &("Nevermore", before, "nevermore", title, body, &actions[..], hints, -1i32))?;
        let mut shown = shown.lock().unwrap();
        shown.retain(|(k, _, _)| k != key);
        shown.push((key.into(), number, link.into()));
        let extra = shown.len().saturating_sub(50);
        shown.drain(..extra);
        Ok(())
    }

    /// Take away the ones on show.
    pub fn clear() {
        let Some((connection, shown)) = SHOWN.get() else { return };
        let gone = std::mem::take(&mut *shown.lock().unwrap());
        if gone.is_empty() {
            return;
        }
        let _ = std::thread::Builder::new().name("alert".into()).spawn(move || {
            let Ok(service) = service(connection) else { return };
            for (_, number, _) in gone {
                let _ = service.call::<_, _, ()>("CloseNotification", &(number,));
            }
        });
    }
}

#[cfg(not(target_os = "linux"))]
mod desktop {
    //! Not on this system yet: Mac and Windows only show notifications from
    //! apps they know (signed and installed), which these builds aren't.

    pub struct Desktop;
    impl Desktop {
        pub fn new(_open: impl Fn(String) + Send + 'static) -> Self {
            Self
        }
        pub fn show(&self, _alerts: &[nm_view::alerts::Alert], _text: bool) {}
    }
    pub fn clear() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alert(sort: &'static str, open: &str) -> Alert {
        Alert {
            key: "k".into(),
            sort,
            who: "Mara <b>".into(),
            did: "replied to you".into(),
            text: "a < b & c".into(),
            open: open.into(),
            answer: String::new(),
            at: 0,
        }
    }

    #[test]
    fn it_says_who_and_only_says_what_when_asked() {
        let a = alert("reply", "ab");
        assert_eq!(lines(&a, false), ("Mara <b>".into(), "replied to you".into()));
        assert_eq!(lines(&a, true), ("Mara <b> replied to you".into(), "a &lt; b &amp; c".into()));
        assert_eq!(link(&a), "thread:ab");
        assert_eq!(link(&alert("message", "")), "messages");
        assert_eq!(link(&alert("message", "ab")), "dm:ab");
        assert_eq!(link(&alert("reaction", "")), "notifications");
    }

    #[test]
    fn settings_start_as_agreed_and_older_ones_still_read() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, Settings::default());
        assert!(s.wants.messages && s.wants.replies && s.wants.mentions && s.wants.zaps);
        assert!(!s.wants.reactions && !s.wants.reposts && !s.text);
        let s: Settings = serde_json::from_str(r#"{"zaps":false,"text":true}"#).unwrap();
        assert!(!s.wants.zaps && s.text && s.wants.replies);
    }
}
