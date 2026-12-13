//! The signal half of [`super`]: SIGUSR1/SIGUSR2 ask for a dump on Unix; Windows has neither
//! (MON.WINDOWS, best effort, untested) and says so instead.

use super::{report, Diag};
#[cfg(unix)]
use std::sync::atomic::Ordering;

/// The deeper dump's signal. Windows has no SIGUSR2 (MON.WINDOWS, best effort, untested): no
/// signal number matches -1, so nothing there is named USR2, and nothing sends one either.
#[cfg(unix)]
pub(super) const SIGUSR2: i32 = signal_hook::consts::SIGUSR2;
#[cfg(windows)]
pub(super) const SIGUSR2: i32 = -1;

/// Windows: no SIGUSR1/SIGUSR2 to subscribe to, so the signal-driven dump is unavailable
/// there; it says so once, through [`report`](super::report), instead of waiting on signals that cannot come.
#[cfg(windows)]
pub(super) fn thread(_diag: &Diag) {
    report("diag: no SIGUSR1/SIGUSR2 on Windows; the signal-driven dump is unavailable");
}

#[cfg(unix)]
pub(super) fn thread(diag: &Diag) {
    use signal_hook::consts::SIGUSR1;
    let mut sigs = match signal_hook::iterator::Signals::new([SIGUSR1, SIGUSR2]) {
        Ok(s) => s,
        Err(e) => {
            report(&format!(
                "diag: could not subscribe to SIGUSR1/SIGUSR2: {e}"
            ));
            return;
        }
    };
    diag.ready.store(true, Ordering::Relaxed);
    for sig in sigs.forever() {
        let name = Diag::sig_name(sig);
        diag.note_signal(sig);
        let seq = diag.requested_seq.load(Ordering::Relaxed);
        match diag.write_signal_tier(seq, name) {
            Some(path) => report(&format!("diag: {name}: wrote {}", path.display())),
            None => report(&format!(
                "diag: {name}: dump requested but could not be written"
            )),
        }
    }
}
