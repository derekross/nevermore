//! The core's log lines, in the phone's own log: `adb logcat -s Nevermore`.
//! Without this they go nowhere on Android, and a slow post or a failed
//! connection leaves nothing to look at. Info and up from Nevermore's own
//! code, warnings from everything else; what the core logs is diagnosis
//! (timings, relay addresses), never what a note says.

use std::ffi::{CString, c_char, c_int};
use std::io;

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

struct Line;

impl io::Write for Line {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text: Vec<u8> = buf.iter().copied().filter(|b| *b != 0).collect();
        if let (Ok(tag), Ok(text)) = (CString::new("Nevermore"), CString::new(text)) {
            // 4 is ANDROID_LOG_INFO: the line itself says its level.
            unsafe { __android_log_write(4, tag.as_ptr(), text.as_ptr()) };
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Once per process; later calls do nothing.
pub fn install() {
    let filter = tracing_subscriber::EnvFilter::new(
        "warn,nostr_sdk::relay=off,nostr_sdk::client::api::fetch_events=off,nm_core=info,nm_mobile=info,nm_signer=info",
    );
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .without_time()
        .with_writer(|| Line)
        .try_init();
}
