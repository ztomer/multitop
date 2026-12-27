//! Processor temperature sensing.
//!
//! Split out of `sys` because it is not what that module is: `sys` is the
//! non-Linux *sampling fallback*, while temperatures are their own concern and
//! are read on BOTH platforms -- through IOKit/HID on macOS and [`crate::hwmon`]
//! on Linux. Keeping them together also kept `sys` over the file-length cap.

#[cfg(target_os = "macos")]
use crate::conv::count;
use crate::hwmon::Temps;

#[cfg(target_os = "macos")]
#[link(name = "IOKit", kind = "framework")]
extern "C" {}

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn IOHIDEventSystemClientCreate(allocator: *const std::ffi::c_void) -> *mut std::ffi::c_void;
    fn IOHIDEventSystemClientCopyServices(client: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn IOHIDServiceClientCopyProperty(
        service: *mut std::ffi::c_void,
        key: *const std::ffi::c_void,
    ) -> *const std::ffi::c_void;
    fn IOHIDServiceClientCopyEvent(
        service: *mut std::ffi::c_void,
        event_type: i64,
        v0: u32,
        v1: u64,
    ) -> *mut std::ffi::c_void;
    fn IOHIDEventGetFloatValue(event: *mut std::ffi::c_void, field: u32) -> f64;
    fn CFArrayGetCount(array: *const std::ffi::c_void) -> isize;
    fn CFArrayGetValueAtIndex(
        array: *const std::ffi::c_void,
        index: isize,
    ) -> *const std::ffi::c_void;
    fn CFStringGetCString(
        cf: *const std::ffi::c_void,
        buffer: *mut u8,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
    fn CFStringCreateWithCString(
        allocator: *const std::ffi::c_void,
        c_str: *const std::ffi::c_char,
        encoding: u32,
    ) -> *const std::ffi::c_void;
    fn CFRelease(cf: *const std::ffi::c_void);
}

/// The processor's temperature sensors.
///
/// Apple silicon has a score of sensors named `PMU tdie1` and up, and none is
/// a core's: an M4 Max has ten such names, each on two sensors, for sixteen
/// cores. So their mean is the package's figure, and no core has one.
#[cfg(target_os = "macos")]
pub struct CpuTemps;

#[cfg(target_os = "macos")]
impl CpuTemps {
    #[must_use]
    pub const fn find() -> Self {
        Self
    }

    pub fn read(&self, temps: &mut Temps) {
        temps.cores.clear();
        temps.package = mean_of_the_dies();
    }
}

/// The dies' mean, added up as they are read: no collection of its own, so a
/// warm tick does no heap work here.
#[cfg(target_os = "macos")]
fn mean_of_the_dies() -> Option<f64> {
    let (mut tdie_sum, mut tdie_n) = (0.0, 0usize);

    unsafe {
        let client = IOHIDEventSystemClientCreate(std::ptr::null());
        let client = std::ptr::NonNull::new(client)?.as_ptr();
        let p_key = CFStringCreateWithCString(std::ptr::null(), c"Product".as_ptr(), 0x0800_0100);
        let services = IOHIDEventSystemClientCopyServices(client);
        if !services.is_null() {
            let count = CFArrayGetCount(services);
            for i in 0..count {
                let service = CFArrayGetValueAtIndex(services, i);
                let event = IOHIDServiceClientCopyEvent(service.cast_mut(), 15, 0, 0);
                if !event.is_null() {
                    let temp =
                        IOHIDEventGetFloatValue(event, crate::consts::HID_TEMPERATURE_PAGE << 16);
                    if (10.0..=120.0).contains(&temp) {
                        let prop = IOHIDServiceClientCopyProperty(service.cast_mut(), p_key);
                        if !prop.is_null() {
                            let mut buf = [0u8; crate::consts::IOKIT_NAME_BUF];
                            if CFStringGetCString(
                                prop,
                                buf.as_mut_ptr(),
                                isize::try_from(crate::consts::IOKIT_NAME_BUF)
                                    .unwrap_or(isize::MAX),
                                0x0800_0100,
                            ) {
                                let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                                let name = String::from_utf8_lossy(&buf[..len]);
                                if name.contains("tdie") {
                                    tdie_sum += temp;
                                    tdie_n += 1;
                                }
                            }
                            CFRelease(prop);
                        }
                    }
                    CFRelease(event);
                }
            }
            CFRelease(services);
        }
        if !p_key.is_null() {
            CFRelease(p_key);
        }
        CFRelease(client);
    }

    (tdie_n > 0).then(|| tdie_sum / count(tdie_n))
}

/// The processor's temperature sensors, found when the agent starts.
#[cfg(not(target_os = "macos"))]
pub struct CpuTemps(crate::hwmon::Sensors);

#[cfg(not(target_os = "macos"))]
impl CpuTemps {
    #[must_use]
    pub fn find() -> Self {
        Self(crate::hwmon::Sensors::find(std::path::Path::new("/sys")))
    }

    pub fn read(&self, temps: &mut Temps) {
        self.0.read(temps);
    }
}
