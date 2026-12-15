//! Pasting pictures into a post (see cpp/clipboard.cpp): copied files, or a
//! copied image saved as a PNG first. Saved pastes live in `pasted` in the
//! data folder and are removed after a day.

use std::path::Path;
use std::time::Duration;

#[cxx_qt::bridge(namespace = "nevermore")]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        include!("nevermore/cpp/clipboard.h");
        #[namespace = ""]
        type QString = cxx_qt_lib::QString;

        fn clipboard_media(dir: &QString) -> QString;
    }
}

/// Files a paste would attach, as a JSON array of paths ("[]" for none).
pub fn media(data: &Path) -> String {
    let dir = data.join("pasted");
    forget_old(&dir);
    ffi::clipboard_media(&cxx_qt_lib::QString::from(dir.to_string_lossy().as_ref())).to_string()
}

/// At start: pastes from earlier days go (they're pictures in the clear,
/// beside an encrypted database).
pub fn tidy(data: &Path) {
    forget_old(&data.join("pasted"));
}

/// Saved pastes older than a day are done with (uploaded or dropped).
fn forget_old(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if old.is_some_and(|age| age > Duration::from_secs(24 * 3600)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
