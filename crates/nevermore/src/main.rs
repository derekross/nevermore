//! Nevermore desktop entry point.

mod actions;
mod app;
mod article;
mod content;
mod decks;
mod kinds;
mod links;
mod markdown;
mod messages;
mod omarchy;
mod omarchy_theme;
mod poll;
mod profile;
mod qr;
mod rows;
mod session;
mod timeline;
mod writer;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

fn main() {
    nm_core::install_tls_provider();
    // Logs go to stderr; set RUST_LOG=nm_core=debug for detail. Secrets are never logged.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,nostr_sdk::relay=off".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    app::init();

    let mut gui = QGuiApplication::new();
    if let Some(mut app) = gui.as_mut() {
        // Used by QSettings for the config path: ~/.config/nevermore/nevermore.conf
        app.as_mut().set_organization_name(&QString::from("nevermore"));
        app.as_mut().set_organization_domain(&QString::from("nevermore.app"));
        app.as_mut().set_application_name(&QString::from("nevermore"));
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
        engine.load(&QUrl::from("qrc:/qt/qml/app/nevermore/qml/Main.qml"));
    }

    if let Some(app) = gui.as_mut() {
        app.exec();
    }
}
