//! Nevermore desktop entry point.

// Release builds on Windows open no console window (a parent that pipes
// stdio, like an assistant using --mcp-bridge, still gets it).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// Rows, note text and cards are worked out in nm-view, shared with the
// Android app.
use nm_view::{content, kinds, markdown, rows};

mod actions;
mod alerts;
mod app;
mod article;
mod assistant;
mod clipboard;
mod confirm;
mod constellation;
mod decks;
mod editor;
#[cfg(test)]
mod fuzz;
mod links;
mod live;
mod media_cache;
mod messages;
mod migration;
mod nest;
mod note_drafts;
mod omarchy;
mod omarchy_theme;
mod open_link;
mod poll;
mod profile;
mod qr;
mod rsvp;
mod session;
mod spell;
mod timeline;
mod ui_scale;
mod vault;
mod widget;
mod writer;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

/// A crash must not write this process's memory (the database key, opened
/// messages, signer connections) to disk: the core size limit is zero. The
/// crash itself is still logged, with where it happened (checked with
/// systemd-coredump: "Storage: none"). Set NEVERMORE_CORE_DUMPS=1 to keep
/// whole core dumps, to diagnose a crash.
#[cfg(unix)]
fn no_core_dumps() {
    if std::env::var_os("NEVERMORE_CORE_DUMPS").is_some_and(|v| v == "1") {
        return;
    }
    let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: setrlimit reads one plain struct and changes only this limit.
    unsafe {
        libc::setrlimit(libc::RLIMIT_CORE, &none);
    }
}
#[cfg(not(unix))]
fn no_core_dumps() {}

/// Tell Qt's media library which video hardware to try, in place of letting
/// it find out. Left to itself it tests every kind the first time anything
/// plays or records (creating a Vulkan device among them), on the interface
/// thread: about 0.7 s on an NVIDIA card, and the composer's voice player
/// made that part of every launch. Named, each is tried when a video first
/// needs it. Yours, if you've set them, are kept.
#[cfg(target_os = "linux")]
fn name_video_hardware() {
    for name in ["QT_FFMPEG_DECODING_HW_DEVICE_TYPES", "QT_FFMPEG_ENCODING_HW_DEVICE_TYPES"] {
        if std::env::var_os(name).is_none() {
            // SAFETY: called at the top of main, before any other thread exists.
            unsafe { std::env::set_var(name, "cuda,vaapi") };
        }
    }
}
#[cfg(not(target_os = "linux"))]
fn name_video_hardware() {}

fn main() {
    no_core_dumps();
    // Started by the assistant (Claude Code / OpenCode) as its MCP server:
    // forward tool calls to the running app, then exit. stdout is the
    // protocol, so nothing else may print there.
    if std::env::args().nth(1).as_deref() == Some("--mcp-bridge") {
        std::process::exit(mcp_bridge());
    }
    // Print Nevermore's unsigned NIP-89 handler event for an npub, to sign
    // and publish with your own signer (e.g. `nak event --sec <bunker>`).
    if std::env::args().nth(1).as_deref() == Some("--handler-event") {
        let Some(pk) = std::env::args().nth(2).and_then(|a| nm_core::nostr_sdk::prelude::PublicKey::parse(&a).ok())
        else {
            eprintln!("usage: nevermore --handler-event <npub of the key that publishes Nevermore>");
            std::process::exit(2);
        };
        println!("{}", nm_core::client_tag::handler_event(pk).as_json());
        return;
    }
    // Started for a link while Nevermore is open: that one opens it.
    if open_link::handed_over() {
        return;
    }
    // First, while Nevermore is still one thread: the interface size, and
    // after a restart, waiting for the old window to close.
    ui_scale::before_qt(std::env::args().any(|a| a == "--ephemeral"));
    name_video_hardware();
    nm_core::install_tls_provider();
    // Logs go to stderr; set RUST_LOG=nm_core=debug for detail. Secrets are never logged.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                // A relay that is down, or answers a lookup with an error,
                // is ordinary: not worth a line each. Once a minute
                // `nm_core::relays` says how the relays are doing.
                .unwrap_or_else(|_| {
                    "warn,nostr_sdk::relay=off,nostr_sdk::client::api::fetch_events=off,nm_core::relays=info".into()
                }),
        )
        .with_writer(std::io::stderr)
        .init();
    // How long each part of starting up takes: RUST_LOG=startup=info.
    let began = std::time::Instant::now();
    app::init();
    tracing::info!(target: "startup", "core ready after {} ms", began.elapsed().as_millis());

    let mut gui = QGuiApplication::new();
    ui_scale::after_qt();
    if let Some(mut app) = gui.as_mut() {
        // Used by QSettings for the config path: ~/.config/nevermore/nevermore.conf.
        // Test runs (--ephemeral) keep their own file, so they never change
        // your real preferences.
        app.as_mut().set_organization_name(&QString::from("nevermore"));
        app.as_mut().set_organization_domain(&QString::from("nevermore.app"));
        let name = if app::get().ephemeral { "nevermore-ephemeral" } else { "nevermore" };
        app.as_mut().set_application_name(&QString::from(name));
        app.as_mut().set_application_display_name(&QString::from("Nevermore"));
    }
    QGuiApplication::set_desktop_file_name(&QString::from("nevermore"));
    let mut engine = QQmlApplicationEngine::new();

    if let Some(mut engine) = engine.as_mut() {
        // A broken QML file otherwise leaves a running process with no window
        // and no message. Say so and stop.
        engine
            .as_mut()
            .on_object_creation_failed(|_, url| {
                eprintln!(
                    "Nevermore's interface failed to load ({}). Run with QT_FORCE_STDERR_LOGGING=1 for the QML error.",
                    url
                );
                std::process::exit(1);
            })
            .release();
        // Pictures are kept on disk between launches (Settings › Media),
        // and go through the proxy if one is set. (With a passphrase vault
        // the core, and so the proxy setting, comes once it's unlocked.)
        if let Some(dir) = app::get().data_dir.clone() {
            media_cache::install(engine.as_mut(), &dir);
        }
        if let Some(core) = app::core() {
            media_cache::apply_proxy(core.network_running());
        }
        media_cache::register_mpv();
        editor::register();
        // Without a system keyring, the vault is unlocked first; its window
        // opens the main one.
        let first = if app::get().vault.is_some() { "Unlock.qml" } else { "Main.qml" };
        let loading = std::time::Instant::now();
        engine.load(&QUrl::from(format!("qrc:/qt/qml/app/nevermore/qml/{first}").as_str()));
        tracing::info!(
            target: "startup",
            "window built in {} ms ({} ms since launch)",
            loading.elapsed().as_millis(),
            began.elapsed().as_millis()
        );
    }

    if let Some(app) = gui.as_mut() {
        app.exec();
    }
}

fn mcp_bridge() -> i32 {
    let (Some(socket), Some(token)) =
        (std::env::var_os(nm_core::mcp::SOCKET_ENV), std::env::var(nm_core::mcp::TOKEN_ENV).ok())
    else {
        eprintln!("--mcp-bridge is started by Nevermore's assistant, not by hand");
        return 2;
    };
    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    match rt.block_on(nm_core::mcp::bridge(
        tokio::io::stdin(),
        tokio::io::stdout(),
        std::path::Path::new(&socket),
        &token,
    )) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("bridge: {e}");
            1
        }
    }
}
