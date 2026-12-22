//! Links from outside: `nevermore nostr:…` (what the system runs when you
//! click a `nostr:` link in a browser) or an njump address. If Nevermore is
//! already open the link is handed to it, through a socket in the data
//! folder; otherwise it's opened once this one is signed in.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        type LinkInbox = super::LinkInboxRust;

        /// A link to open.
        #[qsignal]
        fn arrived(self: Pin<&mut LinkInbox>, link: &QString);
        /// Start listening (once the main window is ready for links).
        #[qinvokable]
        fn start(self: Pin<&mut LinkInbox>);
    }

    impl cxx_qt::Threading for LinkInbox {}
}

use std::path::PathBuf;
use std::pin::Pin;

use cxx_qt::Threading;
use cxx_qt_lib::QString;

#[derive(Default)]
pub struct LinkInboxRust {}

/// Longer than any real link; anything more isn't read.
#[cfg(unix)]
const MOST: u64 = 4096;

/// The link this was started with, if any.
fn from_arguments() -> Option<String> {
    std::env::args().skip(1).find(|a| nm_core::nostr_code(a).is_some())
}

/// Tests point both copies at a socket of their own; a test run otherwise
/// never touches the real app's.
fn socket() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("NEVERMORE_TEST_LINKS") {
        return Some(path.into());
    }
    if std::env::args().any(|a| a == "--ephemeral") {
        return None;
    }
    Some(nm_core::Paths::default_for_user()?.data.join("links.sock"))
}

/// Give the link to the Nevermore that's already open. False if there's no
/// link, or nobody took it.
#[cfg(unix)]
pub fn handed_over() -> bool {
    let (Some(link), Some(socket)) = (from_arguments(), socket()) else { return false };
    hand_over(&socket, &link).is_ok()
}

#[cfg(unix)]
fn hand_over(socket: &std::path::Path, link: &str) -> std::io::Result<()> {
    use std::io::{Read, Write};
    let mut there = std::os::unix::net::UnixStream::connect(socket)?;
    there.set_read_timeout(Some(std::time::Duration::from_secs(3)))?;
    there.set_write_timeout(Some(std::time::Duration::from_secs(3)))?;
    there.write_all(link.as_bytes())?;
    there.shutdown(std::net::Shutdown::Write)?;
    let mut taken = [0u8; 2];
    there.read_exact(&mut taken)
}

/// Listen for links, giving each to `open`. Does nothing if another copy is
/// already listening.
#[cfg(unix)]
fn listen(socket: &std::path::Path, open: impl Fn(String) -> bool + Send + 'static) -> std::io::Result<()> {
    use std::io::{Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    if UnixStream::connect(socket).is_ok() {
        return Ok(());
    }
    // Left behind by one that's gone.
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    std::thread::Builder::new().name("links".into()).spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(1)));
            let mut link = String::new();
            if (&stream).take(MOST).read_to_string(&mut link).is_err() || nm_core::nostr_code(&link).is_none() {
                continue;
            }
            if !open(link) {
                break;
            }
            let _ = stream.write_all(b"ok");
        }
    })?;
    Ok(())
}

/// Nothing hands Nevermore links on Windows yet: it opens its own window.
#[cfg(not(unix))]
pub fn handed_over() -> bool {
    false
}

impl qobject::LinkInbox {
    pub fn start(self: Pin<&mut Self>) {
        #[cfg(unix)]
        if let Some(socket) = socket() {
            let qt = self.qt_thread();
            let open = move |link: String| qt.queue(move |this| this.arrived(&QString::from(link.as_str()))).is_ok();
            if let Err(e) = listen(&socket, open) {
                tracing::warn!("links from other apps won't reach this window: {e}");
            }
        }
        if let Some(link) = from_arguments() {
            self.arrived(&QString::from(link.as_str()));
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_link_reaches_the_copy_that_is_open() {
        let dir = std::env::temp_dir().join(format!("nm-links-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("links.sock");
        let link = "nostr:npub1abc";
        assert!(hand_over(&socket, link).is_err(), "nobody is there");
        // A socket left by a copy that crashed doesn't get in the way.
        drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        listen(&socket, move |l| tx.send(l).is_ok()).unwrap();
        hand_over(&socket, link).unwrap();
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap(), link);
        // Anything that isn't a Nostr link is refused.
        assert!(hand_over(&socket, "https://example.com/").is_err());
        assert!(rx.try_recv().is_err());
        // A second copy leaves the first one listening.
        listen(&socket, |_| panic!("the first one has it")).unwrap();
        hand_over(&socket, link).unwrap();
        assert!(rx.recv_timeout(std::time::Duration::from_secs(2)).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
