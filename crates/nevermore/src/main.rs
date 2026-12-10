//! Nevermore desktop entry point.

mod feed_model;
mod omarchy;
mod omarchy_theme;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

fn main() {
    let mut app = QGuiApplication::new();
    if let Some(mut app) = app.as_mut() {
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

    if let Some(app) = app.as_mut() {
        app.exec();
    }
}
