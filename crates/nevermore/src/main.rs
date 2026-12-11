//! Nevermore desktop entry point.

mod actions;
mod app;
mod content;
mod omarchy;
mod omarchy_theme;
mod profile;
mod qr;
mod rows;
mod session;
mod timeline;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

fn main() {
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

    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/app/nevermore/qml/Main.qml"));
    }

    if let Some(app) = gui.as_mut() {
        app.exec();
    }
}
