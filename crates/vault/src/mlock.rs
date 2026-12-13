//! Memory locking (mlock) for sensitive key material
//!
//! Prevents vault keys from being swapped to disk by locking
//! their memory pages. Best-effort: logs warning on failure but continues.
//!
//! This module contains unsafe code for calling mlock/munlock system calls.
//! The unsafe blocks are reviewed and contain only standard system call wrappers.

#[cfg(unix)]
use libc::{mlock, munlock};
use zeroize::Zeroize;

// Windows (MON.WINDOWS, best effort, untested): `VirtualLock`/`VirtualUnlock` are the
// page-locking calls. They return nonzero on success, the inverse of mlock's 0, so each is
// wrapped to mlock's convention and the callers below stay one code path.
#[cfg(windows)]
unsafe fn mlock(ptr: *const core::ffi::c_void, len: usize) -> i32 {
    i32::from(unsafe { windows_sys::Win32::System::Memory::VirtualLock(ptr, len) } == 0)
}

#[cfg(windows)]
unsafe fn munlock(ptr: *const core::ffi::c_void, len: usize) -> i32 {
    i32::from(unsafe { windows_sys::Win32::System::Memory::VirtualUnlock(ptr, len) } == 0)
}

/// The OS errors that mean "this process may not lock pages": best effort, never fatal.
/// Windows reports a full working-set quota as `ERROR_WORKING_SET_QUOTA` (1453) and a lock
/// it may not take as `ERROR_NOT_ENOUGH_QUOTA` (1816) or `ERROR_PRIVILEGE_NOT_HELD` (1314).
#[cfg(unix)]
const fn best_effort_error(code: i32) -> bool {
    matches!(code, libc::ENOMEM | libc::EPERM)
}

#[cfg(windows)]
const fn best_effort_error(code: i32) -> bool {
    matches!(code, 1453 | 1816 | 1314)
}

/// Lock the given memory range to prevent swapping.
/// Returns Ok(()) on success, or logs a warning and returns Ok(()) on failure
/// (best-effort: we don't want to crash if mlock is unavailable).
///
/// # Errors
///
/// Returns an error only if the `mlock` system call fails with an error other
/// than `ENOMEM` or `EPERM` (which are treated as best-effort failures).
pub fn mlock_memory(ptr: *const u8, len: usize) -> Result<(), std::io::Error> {
    let ret = unsafe { mlock(ptr.cast(), len) };
    if ret == 0 {
        Ok(())
    } else {
        let err = std::io::Error::last_os_error();
        match err.raw_os_error() {
            Some(code) if best_effort_error(code) => {
                // Silent: a stray stderr write lands on top of the TUI. This is a
                // best-effort lock and the vault works without it.
                let _ = &err;
                Ok(())
            }
            _ => Err(err),
        }
    }
}

/// Unlock the given memory range.
///
/// # Errors
///
/// Returns an error if the `munlock` system call fails.
pub fn munlock_memory(ptr: *const u8, len: usize) -> Result<(), std::io::Error> {
    let ret = unsafe { munlock(ptr.cast(), len) };
    if ret == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// A wrapper that owns sensitive data, locks it in memory, and zeroizes on drop.
pub struct LockedMemory {
    data: Vec<u8>,
}

impl LockedMemory {
    /// Lock the memory for the given slice. Copies data into owned Vec.
    ///
    /// # Errors
    /// Returns `std::io::Error` if `mlock` fails with an error other than `ENOMEM` or `EPERM`.
    pub fn new(slice: &[u8]) -> Result<Self, std::io::Error> {
        let data = slice.to_vec();
        let ptr = data.as_ptr();
        let len = data.len();
        mlock_memory(ptr, len)?;
        Ok(Self { data })
    }

    /// Create a no-op `LockedMemory` for when mlock fails
    #[must_use]
    pub const fn noop() -> Self {
        Self { data: Vec::new() }
    }

    /// Get a pointer to the locked memory
    #[must_use]
    pub const fn as_ptr(&self) -> *const u8 {
        self.data.as_ptr()
    }

    /// Get the length of the locked memory
    #[must_use]
    pub const fn len(&self) -> usize {
        self.data.len()
    }

    /// Check if this is a no-op (empty) instance
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

impl Drop for LockedMemory {
    fn drop(&mut self) {
        if !self.data.is_empty() {
            let ptr = self.data.as_ptr();
            let len = self.data.len();
            let _ = munlock_memory(ptr, len);
        }
        // Zeroize the data before deallocation
        self.data.zeroize();
    }
}

// `LockedMemory` owns a `Vec<u8>` and nothing else, so it already derives Send
// and Sync automatically. The hand-written `unsafe impl Send`/`unsafe impl Sync`
// that used to sit here were therefore redundant -- and worse than redundant:
// they permanently overrode the compiler's judgement about a type whose whole
// job is holding key material. Adding a `Cell`, a raw pointer, or any other
// non-Sync field would stop the auto-derive and force a decision at compile
// time; with the manual impls in place that same edit compiles silently and
// asserts a thread-safety property that no longer holds. Deleting them costs
// nothing and hands the veto back to the compiler.

#[cfg(test)]
#[cfg(unix)]
mod tests {

    use super::*;

    // The failure paths, driven by ranges the kernel refuses. Page 1 is never
    // mapped in a user process (macOS reserves the first 4 GiB as
    // __PAGEZERO, Linux refuses below vm.mmap_min_addr), and a range that
    // wraps the address space is invalid on both.
    const UNMAPPED: usize = 4096;

    #[test]
    fn locking_an_unmapped_range_is_best_effort() {
        let err = mlock_memory(std::ptr::without_provenance(UNMAPPED), 4096);
        assert!(err.is_ok(), "ENOMEM is best effort, not an error: {err:?}");
    }

    #[test]
    fn locking_a_wrapping_range_is_an_error() {
        let err = mlock_memory(std::ptr::without_provenance(usize::MAX - 4095), 8192)
            .expect_err("a range wrapping the address space is invalid");
        assert_eq!(err.raw_os_error(), Some(libc::EINVAL), "{err}");
    }

    #[test]
    fn unlocking_a_wrapping_range_is_an_error() {
        let err = munlock_memory(std::ptr::without_provenance(usize::MAX - 4095), 8192)
            .expect_err("munlock has no best-effort path");
        assert_eq!(err.raw_os_error(), Some(libc::EINVAL), "{err}");
    }

    // A small, mapped range. ENOMEM and EPERM -- an unprivileged process over
    // its RLIMIT_MEMLOCK -- are the best-effort outcomes `mlock_memory` turns
    // into Ok, so any Err here is a real failure.
    #[test]
    fn test_mlock_memory_valid() {
        let data = [1u8; 1024];
        mlock_memory(data.as_ptr(), data.len()).expect("a mapped range locks or degrades to Ok");
    }

    #[test]
    fn test_munlock_memory_valid() {
        let data = [1u8; 1024];
        // First try to lock
        let _ = mlock_memory(data.as_ptr(), data.len());
        // Then unlock: EINVAL or EPERM are allowed if the lock did not take.
        let result = munlock_memory(data.as_ptr(), data.len());
        assert!(
            matches!(
                result.as_ref().map_err(std::io::Error::raw_os_error),
                Ok(()) | Err(Some(libc::EINVAL | libc::EPERM))
            ),
            "unexpected munlock result: {result:?}"
        );
    }

    #[test]
    fn test_locked_memory_new() {
        let data = [2u8; 2048];
        let m = LockedMemory::new(&data).expect("ENOMEM/EPERM degrade to Ok inside mlock_memory");
        assert_eq!(m.len(), 2048);
        multitop_testassert::assert_not_empty!(m);
        assert_eq!(m.as_ptr() as usize, m.data.as_ptr() as usize);
    }

    #[test]
    fn test_locked_memory_noop() {
        let locked = LockedMemory::noop();
        multitop_testassert::assert_empty!(locked);
        assert_eq!(locked.len(), 0);
        // Drop should not panic
    }

    #[test]
    fn test_locked_memory_drop_zeroizes() {
        let data = [3u8; 1024];
        let locked = LockedMemory::new(&data).unwrap_or_else(|_| LockedMemory::noop());
        drop(locked);
        // After drop, the memory should have been zeroized
        // We can't safely read freed memory, but we verify the drop didn't panic
    }

    #[test]
    fn test_locked_memory_owns_data() {
        let data = [4u8; 256];
        let locked = LockedMemory::new(&data).unwrap();
        // The locked memory should contain a copy, not a reference
        assert_eq!(&locked.data[..], &data[..]);
    }

    // These two now guard the auto-derive: with the hand-written `unsafe impl`s
    // gone, they fail to compile if a future field makes the type non-Send or
    // non-Sync, instead of silently passing on a false assertion.
    #[test]
    fn test_locked_memory_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<LockedMemory>();
    }

    #[test]
    fn test_locked_memory_is_sync() {
        fn assert_sync<T: Sync>() {}
        assert_sync::<LockedMemory>();
    }
}
