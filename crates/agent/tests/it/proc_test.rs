// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.
use multitop_agent::proc::*;

#[test]
fn read_proc_missing_is_empty() {
    assert_eq!(read_proc("/nonexistent/path/xyz"), "");
}

#[test]
fn read_proc_empty_file_is_empty() {
    assert_eq!(read_proc("/dev/null"), "");
}

#[test]
fn proc_stat_empty() {
    let stat = parse_proc_stat("");
    assert_eq!(stat.aggregate, CpuTimes::default());
    multitop_testassert::assert_empty!(stat.cores);
}

#[test]
fn proc_stat_aggregate_only() {
    let stat = parse_proc_stat("cpu  100 20 30 40 50 60 70 80 90 100");
    assert_eq!(
        stat.aggregate.total,
        100 + 20 + 30 + 40 + 50 + 60 + 70 + 80 + 90 + 100
    );
    assert_eq!(stat.aggregate.idle, 90);
    multitop_testassert::assert_empty!(stat.cores);
}

#[test]
fn proc_stat_with_cores() {
    let data = "cpu  100 20 30 40 50 60 70\n\
                cpu0 80 10 20 30 0 0 0\n\
                cpu1 60 15 10 20 0 0 0\n";
    let stat = parse_proc_stat(data);
    assert_eq!(stat.cores.len(), 2);
    assert_eq!(stat.core(0).unwrap().total, 80 + 10 + 20 + 30);
    assert_eq!(stat.core(0).unwrap().idle, 30);
    assert_eq!(stat.core(1).unwrap().total, 60 + 15 + 10 + 20);
    assert_eq!(stat.core(1).unwrap().idle, 20);
}

#[test]
fn proc_stat_ignores_non_cpu_lines() {
    let data = "cpu  100 20 30 40 50 60 70 80 90 100\n\
                intr 100 200 300\n\
                ctxt 5000\n";
    let stat = parse_proc_stat(data);
    multitop_testassert::assert_empty!(stat.cores);
    assert!(stat.aggregate.total > 0);
}

#[test]
fn proc_stat_ignores_short_and_garbage_lines() {
    let stat = parse_proc_stat("cpu 1 2 3\ncpu0 a b c d e\ncpufreq 1 2 3 4 5\n");
    assert_eq!(stat.aggregate, CpuTimes::default());
    multitop_testassert::assert_empty!(stat.cores);
}

#[test]
fn proc_stat_sorts_cores_by_index() {
    let stat = parse_proc_stat("cpu10 1 1 1 1 1\ncpu2 1 1 1 1 1\ncpu1 1 1 1 1 1\n");
    let idx: Vec<usize> = stat.cores.iter().map(|(i, _)| *i).collect();
    assert_eq!(idx, vec![1, 2, 10]);
}

#[test]
fn cpu_pct_from_deltas() {
    let prev = CpuTimes {
        total: 1000,
        idle: 800,
    };
    let curr = CpuTimes {
        total: 2000,
        idle: 1400,
    };
    assert!((curr.pct_since(&prev).unwrap() - 40.0).abs() < 1e-9);
}

#[test]
fn two_equal_samples_measured_no_cpu_percent() {
    let t = CpuTimes {
        total: 100,
        idle: 50,
    };
    assert_eq!(t.pct_since(&t), None);
    // An idle window is a reading: the counters moved, all of it idle.
    let idle = CpuTimes {
        total: 200,
        idle: 150,
    };
    assert_eq!(idle.pct_since(&t), Some(0.0));
}

#[test]
fn a_cpu_counter_that_went_back_measured_no_percent() {
    let prev = CpuTimes {
        total: 5000,
        idle: 4000,
    };
    let curr = CpuTimes {
        total: 100,
        idle: 50,
    };
    assert_eq!(curr.pct_since(&prev), None);
}

#[test]
fn meminfo_basic() {
    let data = "MemTotal: 8000000 kB\n\
                MemFree: 2000000 kB\n\
                Buffers: 500000 kB\n\
                Cached: 3000000 kB\n";
    let u = parse_meminfo(data).unwrap();
    assert_eq!(u.total, 8_000_000 * 1024);
    assert_eq!(u.used, (8_000_000 - 2_000_000 - 500_000 - 3_000_000) * 1024);
    assert!(u.pct.unwrap() > 0.0);
}

#[test]
fn meminfo_empty() {
    assert_eq!(parse_meminfo(""), None);
}

#[test]
fn meminfo_skips_lines_without_colon() {
    let u = parse_meminfo(
        "MemTotal: 4000000 kB\nsome junk line\nMemFree: 2000000 kB\nBuffers: 0 kB\nCached: 0 kB\n",
    );
    assert_eq!(u.unwrap().total, 4_000_000 * 1024);
}

#[test]
fn meminfo_never_underflows() {
    let u = parse_meminfo("MemTotal: 100 kB\nMemFree: 500 kB\nBuffers: 0 kB\nCached: 0 kB\n");
    let u = u.unwrap();
    assert_eq!(u.used, 0);
    assert_eq!(u.pct, Some(0.0));
}

#[test]
fn net_dev_sums_non_loopback() {
    let data = "Inter-|   Receive\n\
                face |bytes    packets\n\
                eth0: 1000000 1000 0 0 0 0 0 0 2000000 2000\n\
                lo: 500000 500 0 0 0 0 0 0 500000 500\n";
    let n = parse_net_dev(data);
    assert_eq!(n.rx, 1_000_000);
    assert_eq!(n.tx, 2_000_000);
}

#[test]
fn net_dev_ignores_loopback_only() {
    let data = "h1\nh2\n  lo: 999999 500 0 0 0 0 0 0 999999 500\n";
    assert_eq!(parse_net_dev(data), NetTotals::default());
}

#[test]
fn net_dev_empty() {
    assert_eq!(parse_net_dev(""), NetTotals::default());
}

#[test]
fn net_dev_sums_multiple_interfaces() {
    let data = "h1\nh2\n\
                eth0: 100 1 0 0 0 0 0 0 200 2\n\
                wlan0: 300 3 0 0 0 0 0 0 400 4\n";
    let n = parse_net_dev(data);
    assert_eq!(n.rx, 400);
    assert_eq!(n.tx, 600);
}

#[test]
fn net_dev_handles_glued_name_and_counter() {
    let data = "h1\nh2\nenp0s31f6:12345678 1 0 0 0 0 0 0 87654321 2\n";
    let n = parse_net_dev(data);
    assert_eq!(n.rx, 12_345_678);
    assert_eq!(n.tx, 87_654_321);
}

#[test]
fn net_dev_only_skips_exact_loopback() {
    let data = "h1\nh2\nloom: 10 1 0 0 0 0 0 0 20 2\n";
    let n = parse_net_dev(data);
    assert_eq!(n.rx, 10);
    assert_eq!(n.tx, 20);
}

#[test]
fn net_dev_skips_truncated_rows() {
    assert_eq!(parse_net_dev("h1\nh2\neth0: 1 2 3\n"), NetTotals::default());
}

fn stat_line(pid: u32, comm: &str, utime: u64, stime: u64, start: u64, rss: u64) -> String {
    let mut t = vec!["0".to_string(); 22];
    t[0] = "S".into();
    t[11] = utime.to_string();
    t[12] = stime.to_string();
    t[19] = start.to_string();
    t[21] = rss.to_string();
    format!("{pid} ({comm}) {}", t.join(" "))
}

#[test]
fn pid_stat_field_offsets_match_proc5() {
    let fields: Vec<String> = (4..=30).map(|n| n.to_string()).collect();
    let line = format!("1234 (bash) S {}", fields.join(" "));
    let s = parse_pid_stat(&line).unwrap();
    assert_eq!(s.pid, 1234);
    assert_eq!(s.comm, "bash");
    assert_eq!(s.ticks, 14 + 15, "utime is field 14, stime is field 15");
    assert_eq!(s.starttime, 22, "starttime is field 22");
    assert_eq!(s.rss_pages, 24, "rss is field 24");
}

#[test]
fn pid_stat_basic() {
    let s = parse_pid_stat(&stat_line(1234, "python3", 100, 50, 900, 256)).unwrap();
    assert_eq!(s.pid, 1234);
    assert_eq!(s.comm, "python3");
    assert_eq!(s.ticks, 150);
    assert_eq!(s.starttime, 900);
    assert_eq!(s.rss_pages, 256);
}

#[test]
fn pid_stat_comm_with_parens_and_spaces() {
    let s = parse_pid_stat(&stat_line(7, "my (weird) proc", 1, 2, 3, 4)).unwrap();
    assert_eq!(s.comm, "my (weird) proc");
    assert_eq!(s.ticks, 3);
    assert_eq!(s.rss_pages, 4);
}

#[test]
fn pid_stat_rejects_malformed() {
    assert!(parse_pid_stat("").is_none());
    assert!(parse_pid_stat("1234 no-parens S 0 0").is_none());
    assert!(parse_pid_stat("1234 (short) S 1 2 3").is_none());
    assert!(parse_pid_stat("notapid (x) S 0 0").is_none());
}

#[test]
fn pid_stat_empty_comm() {
    let s = parse_pid_stat(&stat_line(9, "", 5, 5, 1, 1)).unwrap();
    assert_eq!(s.comm, "");
    assert_eq!(s.ticks, 10);
}

#[test]
fn host_info_uses_supplied_ip() {
    let r = host_info(Some("198.51.100.5"));
    assert!(r.contains("198.51.100.5"), "{r}");
    assert!(r.ends_with(')'), "{r}");
}

#[test]
fn host_info_ignores_empty_ip() {
    assert!(!host_info(Some("")).contains("()"));
}

#[test]
fn hostname_is_non_empty() {
    multitop_testassert::assert_not_empty!(hostname());
}

#[test]
fn pid_stat_rejects_close_paren_before_open() {
    // `rfind(')')` lands before `find('(')`: no name can be cut from that.
    assert!(parse_pid_stat("12 x) (y S 0 0").is_none());
}

#[test]
fn pid_of_reads_only_process_directories() {
    assert_eq!(pid_of(b"1"), Some(1));
    assert_eq!(pid_of(b"4294967295"), Some(u32::MAX));
    assert_eq!(pid_of(b"4294967296"), None, "past u32 is no pid");
    assert_eq!(pid_of(b"self"), None);
    assert_eq!(pid_of(b""), None);
    assert_eq!(pid_of(b"12ab"), None, "a digit first is not enough");
    assert_eq!(pid_of(b"1\xff"), None, "not UTF-8");
}

#[test]
fn proc_paths_spell_every_pid() {
    let mut out = [0u8; multitop_agent::consts::PROC_PATH_BUF];
    assert_eq!(fmt_proc_stat_path(0, &mut out), "/proc/0/stat");
    assert_eq!(fmt_proc_stat_path(7, &mut out), "/proc/7/stat");
    assert_eq!(fmt_proc_stat_path(1234, &mut out), "/proc/1234/stat");
    assert_eq!(fmt_proc_comm_path(1234, &mut out), "/proc/1234/comm");
    assert_eq!(
        fmt_proc_comm_path(u32::MAX, &mut out),
        "/proc/4294967295/comm"
    );
    assert_eq!(fmt_proc_path(10, b"/status", &mut out), "/proc/10/status");
}

#[test]
fn proc_path_too_long_for_the_buffer_is_empty_not_cut() {
    let mut out = [0u8; multitop_agent::consts::PROC_PATH_BUF];
    let room = multitop_agent::consts::PROC_PATH_BUF - "/proc/1".len();
    let fits = vec![b'x'; room];
    assert_eq!(
        fmt_proc_path(1, &fits, &mut out).len(),
        multitop_agent::consts::PROC_PATH_BUF
    );
    let over = vec![b'x'; room + 1];
    assert_eq!(fmt_proc_path(1, &over, &mut out), "");
}

#[test]
fn read_comm_of_a_missing_process_is_unknown() {
    // No process holds pid u32::MAX (Linux caps pids at 2^22); on macOS there
    // is no /proc at all. Either way the read comes back empty.
    assert_eq!(read_comm(u32::MAX), "unknown");
}
