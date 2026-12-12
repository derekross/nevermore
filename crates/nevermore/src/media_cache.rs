//! The on-disk picture cache (see cpp/media_cache.cpp): avatars, custom
//! emoji and post images are kept between launches, in the app's data
//! folder, up to a size cap. Settings › Media shows its size and clears it.

use std::path::{Path, PathBuf};

#[cxx_qt::bridge(namespace = "nevermore")]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        include!("nevermore/cpp/media_cache.h");
        include!("nevermore/cpp/mpv_video.h");
        #[namespace = ""]
        type QString = cxx_qt_lib::QString;
        #[namespace = ""]
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;

        fn install_media_cache(engine: Pin<&mut QQmlApplicationEngine>, dir: &QString, max_bytes: i64);
        fn clear_media_cache();
        fn set_socks_proxy(host: &QString, port: i32);
        fn register_mpv_video() -> bool;
    }
}

/// The most the cache keeps; the oldest pictures go first past this.
pub const MAX_BYTES: i64 = 512 * 1024 * 1024;

/// Where the cache lives: `media-cache` in the data folder.
pub fn dir(data: &Path) -> PathBuf {
    data.join("media-cache")
}

pub fn install(engine: std::pin::Pin<&mut cxx_qt_lib::QQmlApplicationEngine>, data: &Path) {
    let dir = dir(data);
    let _ = std::fs::create_dir_all(&dir);
    ffi::install_media_cache(engine, &cxx_qt_lib::QString::from(dir.to_string_lossy().as_ref()), MAX_BYTES);
}

static MPV: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Register the libmpv video item if this build has it (and no proxy is
/// set, since mpv can't use one). Call after the proxy is applied and
/// before QML loads.
pub fn register_mpv() {
    MPV.store(ffi::register_mpv_video(), std::sync::atomic::Ordering::Relaxed);
}

/// Whether `MpvVideo` can be used.
pub fn mpv_available() -> bool {
    MPV.load(std::sync::atomic::Ordering::Relaxed)
}

/// Empty it (asynchronously, on the threads that own each cache).
pub fn clear() {
    ffi::clear_media_cache();
}

/// How much it holds now, in bytes.
pub fn size(data: &Path) -> u64 {
    fn walk(p: &Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(p) else { return 0 };
        entries
            .flatten()
            .map(|e| match e.file_type() {
                Ok(t) if t.is_dir() => walk(&e.path()),
                Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
                Err(_) => 0,
            })
            .sum()
    }
    walk(&dir(data))
}

/// Route Qt's picture loading through the SOCKS5 proxy when Settings ›
/// Relays › Proxy is set to "All".
pub fn apply_proxy(settings: &nm_core::network::NetworkSettings) {
    if settings.mode != nm_core::network::ProxyMode::All {
        return;
    }
    if let Some(addr) = settings.address() {
        ffi::set_socks_proxy(&cxx_qt_lib::QString::from(addr.ip().to_string().as_str()), i32::from(addr.port()));
    }
}
