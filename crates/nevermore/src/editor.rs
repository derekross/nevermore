//! The article editor's visual mode (see cpp/rich_editor.cpp): `RichEditor`,
//! a QML type that sets headings, lists, quotes and links on a TextArea's
//! document, which reads back as Markdown.

#[cxx_qt::bridge(namespace = "nevermore")]
mod ffi {
    unsafe extern "C++" {
        include!("nevermore/cpp/rich_editor.h");
        fn register_rich_editor();
    }
}

/// Make `RichEditor` available to QML (`import app.nevermore.editor`).
pub fn register() {
    ffi::register_rich_editor();
}
