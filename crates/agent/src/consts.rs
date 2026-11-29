//! Centralized constants for multitop-agent.

/// Frame marker on the wire.
pub const FRAME_MARKER: &str = "===MONITOR===";

/// Agent binary version (set from Cargo.toml at compile time).
pub const AGENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Default refresh interval in seconds.
pub const DEFAULT_INTERVAL: f64 = 2.0;

/// Process table layout dimensions.
pub const PID_W: usize = 7;
pub const CPU_W: usize = 5;
pub const GAP: usize = 2;
pub const COL_SEP_W: usize = 3;
pub const INDENT: usize = 1;

pub const TWO_COLUMN_MIN_COLS: usize = 72;
pub const NAME_W_MIN: usize = 12;
pub const NAME_W_MAX: usize = 20;
pub const NAME_W_MIN_SPLIT: usize = 4;

/// Docker view layout dimensions.
pub const DOCKER_NAME_W: usize = 20;
pub const DOCKER_STATUS_W: usize = 16;
pub const DOCKER_CPU_W: usize = 7;
pub const DOCKER_CHROME_ROWS: usize = 4;

/// Thermal paths for Linux system monitoring.
pub const HWMON_GLOB: &str = "/sys/class/hwmon/hwmon*/temp*_input";
pub const THERMAL_ZONE_GLOB: &str = "/sys/class/thermal/thermal_zone*/temp";

/// Meter colour thresholds, as percentages.
///
/// Each meter has its own pair because "hot" means something different for a CPU than for a disk: a disk
/// at 70% is fine, a disk at 90% is about to stop being fine.
pub const CPU_HIGH_PCT: f64 = 80.0;
pub const CPU_MID_PCT: f64 = 50.0;
pub const MEM_HIGH_PCT: f64 = 85.0;
pub const MEM_MID_PCT: f64 = 50.0;
pub const DISK_HIGH_PCT: f64 = 90.0;
pub const DISK_MID_PCT: f64 = 70.0;

/// A container's CPU share, as a percentage, above which its row is coloured.
pub const DOCKER_CPU_HIGH_PCT: f64 = 80.0;
pub const DOCKER_CPU_MID_PCT: f64 = 20.0;

/// A process is worth colouring once it is using this much of one core.
pub const PROC_BUSY_PCT: f64 = 10.0;
/// Per-core temperature thresholds, in degrees Celsius.
pub const CORE_TEMP_HIGH_C: f64 = 75.0;
pub const CORE_TEMP_WARM_C: f64 = 55.0;
/// Network traffic below this many bytes per second is not worth a row.
pub const NET_VISIBLE_BYTES_PER_SEC: f64 = 1024.0;

/// The longest line `proc_read::for_each_line` can hold.
///
/// A size for the whole file is not a constant at all -- the host decides it, and a buffer sized
/// for one host truncated another (roadmap M2). A row a sampler reads is under
/// 200 bytes; one longer than this is passed over.
pub const PROC_LINE_BUF: usize = 4096;
pub const PROC_CHUNK_BUF: usize = 1024;
pub const PROC_LINE_CAPACITY: usize = 512;
/// `sysctl` string replies: names, models and kernel versions all fit.
pub const SYSCTL_BUF: usize = 256;

/// Columns of `/proc/<pid>/stat`, counted from the field after `comm`. Reading
/// the wrong index is silent: a plausible number, attributed to the wrong
/// thing.
pub const PROC_STAT_UTIME_FIELD: usize = 11;
pub const PROC_STAT_STARTTIME_FIELD: usize = 6;
/// Columns of one `/proc/net/dev` row between the receive and transmit byte
/// counters.
pub const NET_DEV_TX_OFFSET: usize = 7;
/// A `/proc/stat` cpu line without idle and iowait cannot yield a busy
/// percentage, so this many columns is the minimum usable row.
pub const PROC_STAT_MIN_FIELDS: usize = 5;

/// A `/proc/<pid>/...` path built on the stack: `/proc/` plus ten digits of
/// PID plus the longest suffix this agent asks for.
pub const PROC_PATH_BUF: usize = 48;
/// Decimal digits a `u32` PID can take, with room to spare.
pub const PID_DIGITS_BUF: usize = 16;
/// `/proc/<pid>/comm` holds a truncated command name.
pub const PROC_COMM_BUF: usize = 64;
/// The longest process name a kernel hands out: macOS's `proc_name` returns up
/// to `2 * MAXCOMLEN`, and Linux truncates `comm` to 15 bytes. Held inline in
/// a `ProcName`, so it must stay below `u8::MAX`.
pub const PROC_NAME_CAP: usize = 32;
/// One `/proc/<pid>/stat` line.
pub const PROC_PID_STAT_BUF: usize = 512;
/// Processes to reserve room for before the first scan. A busy host has more,
/// and the vectors grow; a quiet one has fewer, and this costs nothing.
pub const PROC_SCAN_CAPACITY: usize = 64;
/// One HTTP response from the Docker daemon, and one repainted terminal frame.
pub const HTTP_RESPONSE_CAPACITY: usize = 8192;
pub const FRAME_BUF_CAPACITY: usize = 8192;
/// One encoded protocol packet, and one rendered process row.
pub const PACKET_CAPACITY: usize = 512;
pub const PROC_ROW_CAPACITY: usize = 96;
/// Lines a rendered frame starts out able to hold.
pub const FRAME_LINE_CAPACITY: usize = 16;
/// Bytes read from stdin at a time while watching for the reader to hang up.
pub const STDIN_WATCH_BUF: usize = 64;

/// A per-core bar narrower than this is unreadable, so the bars are dropped
/// and the grid shows figures alone.
pub const MIN_READABLE_BAR_W: usize = 5;
/// `IOKit` sensor plumbing: the HID page for thermal events, and the buffer a
/// sensor name is copied into.
pub const HID_TEMPERATURE_PAGE: u32 = 15;
pub const IOKIT_NAME_BUF: usize = 128;
/// Sensors reachable at once on a Mac, before the vector grows.
pub const IOKIT_SENSOR_CAPACITY: usize = 256;
/// One `hwmon` temperature reading, as text.
pub const HWMON_READING_BUF: usize = 32;
/// A `/sys` path a sampler builds per tick, on the stack.
///
/// Sized to Linux's `PATH_MAX`, not to the live root's 54-byte longest
/// (`/sys/devices/system/cpu/cpu31/cpufreq/scaling_cur_freq`): the sampler
/// takes any root, and a root that did not fit read as "no clock" (a test tree
/// under a 70-byte TMPDIR did, MON.PUSHRED1120).
pub const SYSFS_PATH_BUF: usize = 4096;
/// `hwmon` reports millidegrees; a value above this is millidegrees rather
/// than degrees, and dividing is what makes the two agree.
pub const HWMON_MILLIDEGREE_THRESHOLD: f64 = 1000.0;

/// How many cores to read a `cpufreq` value from before averaging.
///
/// The loop stops at the first core that has no file, so this is only a ceiling
/// for a machine with a very large core count -- reading 512 sysfs files every
/// tick to average a number displayed to four significant figures is not worth
/// the syscalls.
pub const CPUFREQ_PROBE_CORES: usize = 32;

/// How many distinct process names a snapshot will carry for the filter.
///
/// The filter finds a panel by this list, so a name past the cap is a process
/// `/` cannot find. It was 512, and a Mac desktop runs 778 distinct names
/// (2026-11-01, roadmap M2) while the busiest server runs 409. 2,048 clears
/// the desktop by more than half again, and at the 17 bytes a Linux name costs
/// on the wire (two of length, fifteen of name) it is 35 KB of a 64 KiB
/// packet. The packet's own bound is the encoder's: a name that would not fit
/// is dropped whole.
pub const MAX_FILTER_NAMES: usize = 2048;

/// Columns a pty is given when nobody has said how wide it is.
///
/// The fallback, and nothing more: the client knows its pane's width and puts
/// it in the request frame, so this only decides what a hand-run
/// `multitop-agent exec` with no positional arguments gets. Eighty is the
/// classic terminal and what `ssh` itself assumes.
///
/// It used to be written in three places -- here, in `pty::spawn`'s winsize
/// fallback, and in `serve`'s argument fallback -- and the client's own exec
/// callers carried a fourth pair that no amount of care here would have
/// reached. One name, so the three that remain cannot drift.
pub const DEFAULT_PTY_COLS: u16 = 80;
/// [`DEFAULT_PTY_COLS`] as the `usize` the agent's own argument parser carries.
///
/// Two types for one policy is a small thing, and worth naming rather than
/// casting at three call sites: `Args` holds `usize` because it is parsed from
/// `argv`, while a `winsize` field is a `u16`, and `DEFAULT_PTY_COLS as usize`
/// written at each would be a fourth place to get it wrong.
pub const DEFAULT_PTY_COLS_USIZE: usize = DEFAULT_PTY_COLS as usize;
/// Rows a pty is given when nobody has said how tall it is. See
/// [`DEFAULT_PTY_COLS`].
pub const DEFAULT_PTY_ROWS: u16 = 24;
/// [`DEFAULT_PTY_ROWS`] as the `usize` the agent's own argument parser carries.
/// See [`DEFAULT_PTY_COLS_USIZE`].
pub const DEFAULT_PTY_ROWS_USIZE: usize = DEFAULT_PTY_ROWS as usize;
