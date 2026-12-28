//! Disk usage: the root filesystem, asked through `statvfs`.
//!
//! Split out of `proc` for length, along one of that module's real seams --
//! this is the only part of it that calls `statvfs` rather than parsing a
//! `/proc` pseudofile. It once read all of `/proc/self/mountinfo` every tick
//! to find the row mounted at `/` and then asked about `/` -- the answer was
//! the question (90 KB a tick on host-a), so it asks about `/`. The names stay reachable as `proc::*` (re-exported
//! there) because that is the path every caller and test already uses.

use crate::proc::Usage;

/// The one filesystem that is read, by its mount.
pub const DISK_MOUNT: &str = "/";
const DISK_PATH: &std::ffi::CStr = c"/";

/// `(total, available)` bytes of the filesystem holding `path`. A `CStr`, so
/// asking costs no allocation: the root is asked every tick.
#[cfg(unix)]
#[must_use]
pub fn statvfs_bytes(path: &std::ffi::CStr) -> Option<(u64, u64)> {
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(path.as_ptr(), &raw mut st) != 0 {
            return None;
        }
        let frsize = st.f_frsize as u64;
        // `fsblkcnt_t` is u32 on macOS and u64 on Linux: widened on one,
        // taken as-is on the other.
        #[cfg(target_os = "macos")]
        let (blocks, bavail) = (u64::from(st.f_blocks), u64::from(st.f_bavail));
        #[cfg(not(target_os = "macos"))]
        let (blocks, bavail) = (st.f_blocks, st.f_bavail);
        Some((blocks * frsize, bavail * frsize))
    }
}

/// Windows (MON.WINDOWS, best effort, untested): no `statvfs`; the agent never samples a
/// Windows host, so "unknown" is the honest answer.
#[cfg(windows)]
#[must_use]
pub const fn statvfs_bytes(_path: &std::ffi::CStr) -> Option<(u64, u64)> {
    None
}

#[must_use]
pub fn get_disk() -> Usage {
    if let Some((total, free)) = statvfs_bytes(DISK_PATH) {
        Usage::new(total, total.saturating_sub(free))
    } else {
        Usage::default()
    }
}
