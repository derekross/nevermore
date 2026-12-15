//! Interface size (Settings › Appearance) and restarting to apply it.
//!
//! Qt reads `QT_SCALE_FACTOR` once, while the application object is made, so
//! the saved size is put there at startup and taken out again right after:
//! apps Nevermore opens (the browser, the assistant, a restarted Nevermore)
//! never inherit it. A `QT_SCALE_FACTOR` you set yourself wins over the
//! setting and is left alone.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

const ENV: &str = "QT_SCALE_FACTOR";
/// Set on a restarted Nevermore: wait for the old one to close first.
const RESTART_ENV: &str = "NEVERMORE_RESTARTED";
pub const MIN: f64 = 0.75;
pub const MAX: f64 = 2.0;

struct Launch {
    /// The size in effect for this run (1 = normal).
    scale: f64,
    /// `QT_SCALE_FACTOR` came from outside, so the setting doesn't apply.
    from_env: bool,
    /// Nevermore set the variable and must clear it once Qt has read it.
    set_by_us: bool,
}

static LAUNCH: OnceLock<Launch> = OnceLock::new();

/// Before any thread starts: wait for the Nevermore being restarted to close,
/// then put the saved size where Qt will read it.
pub fn before_qt(ephemeral: bool) {
    let restarted = std::env::var_os(RESTART_ENV).is_some();
    let outside = std::env::var(ENV).ok().filter(|v| !v.trim().is_empty());
    let saved = config_file(ephemeral).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| saved_scale(&t));
    let launch = match outside {
        Some(v) => Launch { scale: v.trim().parse().unwrap_or(1.0), from_env: true, set_by_us: false },
        None => match saved.filter(|s| (s - 1.0).abs() > 0.001) {
            Some(s) => Launch { scale: s, from_env: false, set_by_us: true },
            None => Launch { scale: 1.0, from_env: false, set_by_us: false },
        },
    };
    // SAFETY: called first thing in main, before any other thread exists.
    unsafe {
        std::env::remove_var(RESTART_ENV);
        if launch.set_by_us {
            std::env::set_var(ENV, format!("{}", launch.scale));
        }
    }
    let _ = LAUNCH.set(launch);
    if restarted {
        wait_for_old_instance();
    }
}

/// Once the application object exists: Qt has read the size, so stop it
/// reaching the apps Nevermore starts.
pub fn after_qt() {
    if LAUNCH.get().is_some_and(|l| l.set_by_us) {
        // SAFETY: the variable is ours, and Qt has finished reading it; no
        // other code reads it.
        unsafe { std::env::remove_var(ENV) };
    }
}

pub fn launch_scale() -> f64 {
    LAUNCH.get().map_or(1.0, |l| l.scale)
}

pub fn from_env() -> bool {
    LAUNCH.get().is_some_and(|l| l.from_env)
}

/// Start a new Nevermore with the same arguments. It waits until this one has
/// closed (its stdin reaches end of file when this process exits), so the
/// two never share the database. The caller then quits.
pub fn spawn_replacement() -> std::io::Result<()> {
    let exe = current_exe()?;
    let mut child = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env(RESTART_ENV, "1")
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    // Keep the pipe open until this process exits; that is the signal.
    std::mem::forget(child.stdin.take());
    Ok(())
}

/// After an upgrade the running binary has been replaced on disk, and Linux
/// names it "/usr/bin/nevermore (deleted)": start the new one at that path.
fn current_exe() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    if exe.exists() {
        return Ok(exe);
    }
    let s = exe.to_string_lossy();
    match s.strip_suffix(" (deleted)") {
        Some(p) if Path::new(p).exists() => Ok(PathBuf::from(p)),
        _ => Ok(exe),
    }
}

fn wait_for_old_instance() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut sink = [0u8; 64];
        let mut stdin = std::io::stdin();
        while matches!(stdin.read(&mut sink), Ok(n) if n > 0) {}
        let _ = tx.send(());
    });
    // Don't hang if the old one never closes.
    let _ = rx.recv_timeout(Duration::from_secs(20));
}

/// Where QSettings keeps the preferences: ~/.config/nevermore/nevermore.conf.
fn config_file(ephemeral: bool) -> Option<PathBuf> {
    let name = if ephemeral { "nevermore-ephemeral.conf" } else { "nevermore.conf" };
    Some(dirs::config_dir()?.join("nevermore").join(name))
}

/// `uiScale` from the `[appearance]` group of a QSettings INI file, kept
/// within MIN..=MAX.
fn saved_scale(ini: &str) -> Option<f64> {
    let mut in_appearance = false;
    for line in ini.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_appearance = line == "[appearance]";
        } else if in_appearance && let Some((k, v)) = line.split_once('=') {
            if k.trim() == "uiScale" {
                let v: f64 = v.trim().trim_matches('"').parse().ok()?;
                return v.is_finite().then(|| v.clamp(MIN, MAX));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::saved_scale;

    #[test]
    fn reads_the_appearance_group_only() {
        assert_eq!(saved_scale("[appearance]\nskin=gothic\nuiScale=1.25\n"), Some(1.25));
        assert_eq!(saved_scale("[media]\nuiScale=1.5\n[appearance]\nskin=neon\n"), None);
        assert_eq!(saved_scale("[appearance]\nuiScale=1.5\n[media]\nuiScale=2\n"), Some(1.5));
        assert_eq!(saved_scale(""), None);
    }

    #[test]
    fn keeps_it_in_range() {
        assert_eq!(saved_scale("[appearance]\nuiScale=9\n"), Some(2.0));
        assert_eq!(saved_scale("[appearance]\nuiScale=0.1\n"), Some(0.75));
        assert_eq!(saved_scale("[appearance]\nuiScale=abc\n"), None);
        assert_eq!(saved_scale("[appearance]\nuiScale=NaN\n"), None);
    }
}
