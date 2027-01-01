use cxx_qt_build::{CxxQtBuilder, QResource, QResources, QmlFile, QmlModule};
use qt_build_utils::QResourceFile;

const QML: &[&str] = &[
    "qml/Main.qml",
    "qml/Unlock.qml",
    "qml/components/Avatar.qml",
    "qml/components/Chip.qml",
    "qml/components/Caret.qml",
    "qml/components/ColumnBuilder.qml",
    "qml/components/CommandPalette.qml",
    "qml/components/ConfirmDialog.qml",
    "qml/components/SignConfirmDialog.qml",
    "qml/components/RefineDialog.qml",
    "qml/components/JsonDialog.qml",
    "qml/components/WelcomePrompt.qml",
    "qml/components/Composer.qml",
    "qml/components/DeckColumn.qml",
    "qml/components/DetailColumn.qml",
    "qml/components/Field.qml",
    "qml/components/GlowField.qml",
    "qml/components/Icon.qml",
    "qml/components/IconButton.qml",
    "qml/components/StatButton.qml",
    "qml/components/MentionPopup.qml",
    "qml/components/EmojiPicker.qml",
    "qml/components/EmojiGrid.qml",
    "qml/components/DeckFace.qml",
    "qml/components/DeckIconPicker.qml",
    "qml/components/ImageViewer.qml",
    "qml/components/MediaStrip.qml",
    "qml/components/PictureGrid.qml",
    "qml/components/NoteCard.qml",
    "qml/components/PeopleList.qml",
    "qml/components/Notice.qml",
    "qml/components/NoticeBar.qml",
    "qml/components/NoticeCard.qml",
    "qml/components/Rail.qml",
    "qml/components/SendIndicator.qml",
    "qml/components/ProgressRing.qml",
    "qml/components/ProfileAbout.qml",
    "qml/components/PromptDialog.qml",
    "qml/components/LinkCard.qml",
    "qml/components/InvoiceCard.qml",
    "qml/components/LenoreColumn.qml",
    "qml/components/Stepper.qml",
    "qml/components/PopMenu.qml",
    "qml/components/PopItem.qml",
    "qml/components/PopSeparator.qml",
    "qml/components/GifPicker.qml",
    "qml/components/ContextNote.qml",
    "qml/components/ArticleView.qml",
    "qml/components/MessagesView.qml",
    "qml/components/ConversationView.qml",
    "qml/components/KindCard.qml",
    "qml/components/ArticleEditor.qml",
    "qml/components/DraftList.qml",
    "qml/components/AssistantView.qml",
    "qml/components/LiveView.qml",
    "qml/components/NestPanel.qml",
    "qml/components/StartRoomDialog.qml",
    "qml/components/WidgetView.qml",
    "qml/components/ConstellationPicture.qml",
    "qml/components/ConstellationShare.qml",
    "qml/components/ConstellationSheet.qml",
    "qml/components/ConstellationView.qml",
    "qml/components/ProfileEditor.qml",
    "qml/components/ProfileHeader.qml",
    "qml/components/ArticleCard.qml",
    "qml/components/QuoteCard.qml",
    "qml/components/NotePreview.qml",
    "qml/components/WeekChart.qml",
    "qml/components/SpellCheck.qml",
    "qml/components/RavenMark.qml",
    "qml/components/ReportDialog.qml",
    "qml/components/SearchBox.qml",
    "qml/components/SettingsPanel.qml",
    "qml/components/ShareDialog.qml",
    "qml/components/SignIn.qml",
    "qml/components/VouchDialog.qml",
    "qml/components/Toggle.qml",
    "qml/components/VideoPlayer.qml",
    "qml/components/WorkspaceBar.qml",
    "qml/components/ZapDialog.qml",
];

const SINGLETONS: &[&str] =
    &["qml/Skin.qml", "qml/components/Icons.qml", "qml/components/MediaPrefs.qml", "qml/components/Widgets.qml"];

const FONTS: &[&str] = &[
    "IMFellDWPica-Regular.ttf",
    "IMFellDWPica-Italic.ttf",
    "Spectral-Regular.ttf",
    "Spectral-Italic.ttf",
    "Spectral-Medium.ttf",
    "Spectral-SemiBold.ttf",
    "Unbounded-Variable.ttf",
    "Manrope-Variable.ttf",
    "IBMPlexSans-Variable.ttf",
];

/// Build info for Settings › About: the commit the binary was built from
/// (with "-modified" if there were uncommitted changes) and the build date.
/// Packagers without git can set NEVERMORE_BUILD instead.
fn build_info() {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let commit = std::env::var("NEVERMORE_BUILD").ok().or_else(|| {
        git(&["rev-parse", "--short=10", "HEAD"]).map(|c| {
            let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
            if dirty { format!("{c}-modified") } else { c }
        })
    });
    println!("cargo:rustc-env=NEVERMORE_COMMIT={}", commit.unwrap_or_else(|| "unknown".into()));
    let date = std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%d"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=NEVERMORE_BUILD_DATE={date}");
    // Rebuild the info when the commit changes.
    if let Some(dir) = git(&["rev-parse", "--git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/index");
    }
    println!("cargo:rerun-if-env-changed=NEVERMORE_BUILD");
}

fn main() {
    build_info();
    let mut module = QmlModule::new("app.nevermore").depend("QtQuick");
    for f in QML {
        module = module.qml_file(*f);
    }
    for f in SINGLETONS {
        module = module.qml_file(QmlFile::from(*f).singleton(true));
    }

    let fonts = QResource::new()
        .prefix("/nevermore")
        .files(FONTS.iter().map(|f| QResourceFile::new(format!("assets/fonts/{f}")).alias(format!("fonts/{f}"))));

    // libmpv, when installed, as an optional player for live streams.
    println!("cargo:rerun-if-env-changed=NEVERMORE_NO_MPV");
    let mpv = std::env::var_os("NEVERMORE_NO_MPV").is_none()
        && std::process::Command::new("pkg-config").args(["--exists", "mpv"]).status().is_ok_and(|s| s.success());
    let mut builder = CxxQtBuilder::new_qml_module(module)
        .qt_module("Quick")
        .qt_module("QuickControls2")
        .qt_module("Multimedia")
        .qt_module("Network")
        .cpp_file("cpp/media_cache.cpp")
        .cpp_file("cpp/clipboard.cpp")
        .cpp_file("cpp/rich_editor.cpp")
        .cpp_file("cpp/rich_editor.h")
        .cpp_file("cpp/mpv_video.cpp");
    if mpv {
        let flags = std::process::Command::new("pkg-config").args(["--cflags", "mpv"]).output().ok();
        let flags: Vec<String> = flags
            .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().map(str::to_string).collect())
            .unwrap_or_default();
        builder = builder.qt_module("OpenGL").cpp_file("cpp/mpv_video_item.h");
        // SAFETY: only adds a define and include flags to the C++ build.
        builder = unsafe {
            builder.cc_builder(move |cc| {
                cc.define("NEVERMORE_MPV", None);
                for f in &flags {
                    cc.flag(f);
                }
            })
        };
        println!("cargo:rustc-link-lib=mpv");
    }
    builder
        .files([
            "src/actions.rs",
            "src/decks.rs",
            "src/links.rs",
            "src/open_link.rs",
            "src/alerts.rs",
            "src/article.rs",
            "src/messages.rs",
            "src/poll.rs",
            "src/writer.rs",
            "src/note_drafts.rs",
            "src/assistant.rs",
            "src/live.rs",
            "src/rsvp.rs",
            "src/migration.rs",
            "src/nest.rs",
            "src/widget.rs",
            "src/omarchy_theme.rs",
            "src/profile.rs",
            "src/session.rs",
            "src/timeline.rs",
            "src/media_cache.rs",
            "src/clipboard.rs",
            "src/editor.rs",
            "src/vault.rs",
            "src/confirm.rs",
            "src/constellation.rs",
            "src/spell.rs",
        ])
        .qrc_resources(QResources::new().resource(fonts))
        .build();
}
