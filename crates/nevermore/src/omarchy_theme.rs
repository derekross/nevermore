//! `OmarchyTheme`: a QML singleton exposing the live Omarchy theme.
//!
//! Colours are hex strings; an empty string means "not set", and the QML
//! skin falls back to its own value. A watcher thread reloads the theme when
//! Omarchy switches themes and pushes the update onto the Qt thread.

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
        #[qproperty(bool, available, READ, NOTIFY = changed)]
        #[qproperty(bool, dark_mode, cxx_name = "darkMode", READ, NOTIFY = changed)]
        #[qproperty(QString, theme_name, cxx_name = "themeName", READ, NOTIFY = changed)]
        #[qproperty(QString, background, READ, NOTIFY = changed)]
        #[qproperty(QString, dark_background, cxx_name = "darkBackground", READ, NOTIFY = changed)]
        #[qproperty(QString, darker_background, cxx_name = "darkerBackground", READ, NOTIFY = changed)]
        #[qproperty(QString, lighter_background, cxx_name = "lighterBackground", READ, NOTIFY = changed)]
        #[qproperty(QString, foreground, READ, NOTIFY = changed)]
        #[qproperty(QString, light_foreground, cxx_name = "lightForeground", READ, NOTIFY = changed)]
        #[qproperty(QString, bright_foreground, cxx_name = "brightForeground", READ, NOTIFY = changed)]
        #[qproperty(QString, accent, READ, NOTIFY = changed)]
        #[qproperty(QString, selection, READ, NOTIFY = changed)]
        #[qproperty(QString, muted, READ, NOTIFY = changed)]
        #[qproperty(QString, red, READ, NOTIFY = changed)]
        #[qproperty(QString, yellow, READ, NOTIFY = changed)]
        #[qproperty(QString, green, READ, NOTIFY = changed)]
        #[qproperty(QString, active_border, cxx_name = "activeBorder", READ, NOTIFY = changed)]
        #[qproperty(QString, mono_family, cxx_name = "monoFamily", READ, NOTIFY = changed)]
        #[qproperty(i32, font_base_size, cxx_name = "fontBaseSize", READ, NOTIFY = changed)]
        type OmarchyTheme = super::OmarchyThemeRust;

        #[qsignal]
        fn changed(self: Pin<&mut OmarchyTheme>);
    }

    impl cxx_qt::Threading for OmarchyTheme {}
    impl cxx_qt::Initialize for OmarchyTheme {}
}

use crate::omarchy::{self, OmarchyPalette};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::time::Duration;

pub struct OmarchyThemeRust {
    available: bool,
    dark_mode: bool,
    theme_name: QString,
    background: QString,
    dark_background: QString,
    darker_background: QString,
    lighter_background: QString,
    foreground: QString,
    light_foreground: QString,
    bright_foreground: QString,
    accent: QString,
    selection: QString,
    muted: QString,
    red: QString,
    yellow: QString,
    green: QString,
    active_border: QString,
    mono_family: QString,
    font_base_size: i32,
}

impl Default for OmarchyThemeRust {
    fn default() -> Self {
        Self {
            available: false,
            dark_mode: true,
            theme_name: QString::default(),
            background: QString::default(),
            dark_background: QString::default(),
            darker_background: QString::default(),
            lighter_background: QString::default(),
            foreground: QString::default(),
            light_foreground: QString::default(),
            bright_foreground: QString::default(),
            accent: QString::default(),
            selection: QString::default(),
            muted: QString::default(),
            red: QString::default(),
            yellow: QString::default(),
            green: QString::default(),
            active_border: QString::default(),
            mono_family: QString::default(),
            font_base_size: 12,
        }
    }
}

fn q(v: &Option<String>) -> QString {
    QString::from(v.as_deref().unwrap_or(""))
}

/// The system monospace family, as fontconfig resolves it (Omarchy sets this).
fn system_mono_family() -> Option<String> {
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "monospace"])
        .output()
        .ok()?;
    let name = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!name.is_empty() && name.len() < 128).then_some(name)
}

impl qobject::OmarchyTheme {
    fn apply(mut self: Pin<&mut Self>, palette: Option<OmarchyPalette>, mono: Option<String>) {
        {
            let mut r = self.as_mut().rust_mut();
            match palette {
                Some(p) => {
                    r.available = true;
                    r.dark_mode = p.dark_mode;
                    r.theme_name = QString::from(p.name.as_str());
                    r.background = q(&p.background);
                    r.dark_background = q(&p.dark_background);
                    r.darker_background = q(&p.darker_background);
                    r.lighter_background = q(&p.lighter_background);
                    r.foreground = q(&p.foreground);
                    r.light_foreground = q(&p.light_foreground);
                    r.bright_foreground = q(&p.bright_foreground);
                    r.accent = q(&p.accent);
                    r.selection = q(&p.selection);
                    r.muted = q(&p.muted);
                    r.red = q(&p.red);
                    r.yellow = q(&p.yellow);
                    r.green = q(&p.green);
                    r.active_border = q(&p.active_border);
                    r.font_base_size = p.font_base_size.unwrap_or(12);
                }
                None => r.available = false,
            }
            r.mono_family = q(&mono);
        }
        self.changed();
    }
}

impl cxx_qt::Initialize for qobject::OmarchyTheme {
    fn initialize(mut self: Pin<&mut Self>) {
        let Some(dir) = omarchy::state_dir() else {
            // Not Omarchy (or not set up): the skin stays hidden.
            return;
        };
        let mono = system_mono_family();
        self.as_mut().apply(omarchy::load(&dir), mono.clone());

        let qt_thread = self.qt_thread();
        std::thread::Builder::new()
            .name("omarchy-theme-watch".into())
            .spawn(move || {
                use notify::{RecursiveMode, Watcher};
                let (tx, rx) = std::sync::mpsc::channel();
                let Ok(mut watcher) = notify::recommended_watcher(tx) else { return };
                if watcher.watch(&dir, RecursiveMode::Recursive).is_err() {
                    return;
                }
                while rx.recv().is_ok() {
                    // Omarchy rewrites several files per switch; settle first.
                    std::thread::sleep(Duration::from_millis(250));
                    while rx.try_recv().is_ok() {}
                    let palette = omarchy::load(&dir);
                    let mono = system_mono_family();
                    if qt_thread.queue(move |this| this.apply(palette, mono)).is_err() {
                        break; // the QObject is gone
                    }
                }
            })
            .ok();
    }
}
