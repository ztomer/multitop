// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.
use multitop_agent::color::{strip_ansi, ANSI};
use multitop_agent::docker::*;
use multitop_agent::fmt::SIZE_MAX;

/// The palette to draw with in these tests.
///
/// A view over the theme's own stated background, so the escapes are the
/// theme's own and an assertion naming a colour is asserting what the theme
/// says. `for_theme` rather than a chosen background on purpose: a test that
/// picks its own background is testing a palette the product never builds.
fn pal() -> multitop_agent::palette_view::PaletteView {
    multitop_agent::palette_view::PaletteView::for_theme(&ANSI)
}

fn row(name: &str, status: &str, cpu: f64) -> Row {
    Row {
        name: name.into(),
        status: status.into(),
        image: "nginx:latest".into(),
        cpu: format!("{cpu:.1}%"),
        cpu_pct: Some(cpu),
        mem: "1.0MiB/1.0GiB".into(),
        mem_bytes: Some(1024 * 1024),
    }
}

#[test]
fn container_list_parsed() {
    let json = r#"[
        {"Id":"abc123","Names":["/web"],"Status":"Up 3 hours","Image":"nginx"},
        {"Id":"def456","Names":["/db"],"Status":"Up 2 days","Image":"postgres"}
    ]"#;
    let c = parse_container_list(json).unwrap();
    assert_eq!(c.len(), 2);
    assert_eq!(c[0].name, "web", "leading slash must be stripped");
    assert_eq!(c[0].id, "abc123");
    assert_eq!(c[1].status, "Up 2 days");
}

#[test]
fn an_answer_that_is_not_a_list_is_not_an_empty_list() {
    for garbage in ["", "not json", "{}", r#"{"message":"starting"}"#] {
        assert_eq!(parse_container_list(garbage), None, "{garbage:?}");
    }
    assert_eq!(parse_container_list("[]"), Some(Vec::new()));
    // An entry without an id cannot be asked about; the list itself was read.
    assert_eq!(
        parse_container_list(r#"[{"Names":["/x"]}]"#),
        Some(Vec::new())
    );
}

#[test]
fn container_list_handles_missing_names() {
    let c = parse_container_list(r#"[{"Id":"a1"}]"#).unwrap();
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].name, "");
}

#[test]
fn stat_sample_parsed() {
    let json = r#"{
        "cpu_stats":{"cpu_usage":{"total_usage":1000},"system_cpu_usage":100000,"online_cpus":4},
        "memory_stats":{"usage":2000,"limit":8000,"stats":{"inactive_file":500}}
    }"#;
    let s = parse_stat_sample(json).unwrap();
    assert_eq!(s.cpu_total, Some(1000));
    assert_eq!(s.system_total, Some(100_000));
    assert_eq!(s.online_cpus, 4);
    assert_eq!(s.mem_used, Some(1500), "page cache is excluded");
    assert_eq!(s.mem_limit, Some(8000));
}

#[test]
fn stat_sample_falls_back_to_percpu_length() {
    let json = r#"{
        "cpu_stats":{"cpu_usage":{"total_usage":1,"percpu_usage":[1,2,3]},"system_cpu_usage":2},
        "memory_stats":{"usage":10,"limit":20}
    }"#;
    assert_eq!(parse_stat_sample(json).unwrap().online_cpus, 3);
}

#[test]
fn stat_sample_online_cpus_never_zero() {
    let json = r#"{"cpu_stats":{"online_cpus":0},"memory_stats":{}}"#;
    assert_eq!(parse_stat_sample(json).unwrap().online_cpus, 1);
}

#[test]
fn stat_sample_accepts_cgroup_v1_field_name() {
    let json =
        r#"{"cpu_stats":{},"memory_stats":{"usage":900,"stats":{"total_inactive_file":400}}}"#;
    assert_eq!(parse_stat_sample(json).unwrap().mem_used, Some(500));
}

#[test]
fn stat_sample_treats_unlimited_memory_as_no_limit() {
    let json = r#"{"cpu_stats":{},"memory_stats":{"usage":100,"limit":9223372036854771712}}"#;
    assert_eq!(parse_stat_sample(json).unwrap().mem_limit, None);

    let real = format!(
        r#"{{"cpu_stats":{{}},"memory_stats":{{"usage":100,"limit":{}}}}}"#,
        SIZE_MAX - 1
    );
    assert_eq!(
        parse_stat_sample(&real).unwrap().mem_limit,
        Some(SIZE_MAX - 1)
    );
}

#[test]
fn stat_sample_rejects_garbage() {
    assert!(parse_stat_sample("nope").is_none());
}

#[test]
fn a_counter_the_daemon_did_not_send_is_none_not_zero() {
    // What the daemon answers for a container that is just stopping.
    let s = parse_stat_sample(r#"{"cpu_stats":{},"memory_stats":{}}"#).unwrap();
    assert_eq!(s.cpu_total, None);
    assert_eq!(s.system_total, None);
    assert_eq!(s.mem_used, None);
    assert_eq!(s.mem_limit, None);
    // A limit of 0 is how a host without memory cgroups says there is none.
    let zero = parse_stat_sample(r#"{"memory_stats":{"usage":100,"limit":0}}"#).unwrap();
    assert_eq!((zero.mem_used, zero.mem_limit), (Some(100), None));
}

#[test]
fn cpu_pct_uses_docker_formula() {
    let prev = StatSample {
        cpu_total: Some(100),
        system_total: Some(1000),
        online_cpus: 4,
        ..Default::default()
    };
    let curr = StatSample {
        cpu_total: Some(200),
        system_total: Some(2000),
        online_cpus: 4,
        ..Default::default()
    };
    assert!((cpu_pct_between(&prev, &curr).unwrap() - 40.0).abs() < 1e-9);
}

#[test]
fn a_window_that_measured_nothing_has_no_cpu_percent() {
    let s = StatSample {
        cpu_total: Some(100),
        system_total: Some(1000),
        online_cpus: 2,
        ..Default::default()
    };
    assert_eq!(cpu_pct_between(&s, &s), None, "the system's did not move");
    for (what, missing) in [
        (
            "the container's",
            StatSample {
                cpu_total: None,
                ..s
            },
        ),
        (
            "the system's",
            StatSample {
                system_total: None,
                ..s
            },
        ),
    ] {
        let later = StatSample {
            cpu_total: Some(200),
            system_total: Some(2000),
            ..s
        };
        assert_eq!(cpu_pct_between(&missing, &later), None, "{what} before");
        let later = StatSample {
            cpu_total: missing.cpu_total.and(later.cpu_total),
            system_total: missing.system_total.and(later.system_total),
            ..s
        };
        assert_eq!(cpu_pct_between(&s, &later), None, "{what} after");
    }
}

#[test]
fn a_container_that_used_nothing_is_a_measured_zero() {
    let prev = StatSample {
        cpu_total: Some(100),
        system_total: Some(1000),
        online_cpus: 2,
        ..Default::default()
    };
    let curr = StatSample {
        system_total: Some(2000),
        ..prev
    };
    assert_eq!(cpu_pct_between(&prev, &curr), Some(0.0));
}

#[test]
fn a_counter_that_went_back_has_no_cpu_percent() {
    let prev = StatSample {
        cpu_total: Some(5000),
        system_total: Some(9000),
        online_cpus: 2,
        ..Default::default()
    };
    let curr = StatSample {
        cpu_total: Some(10),
        system_total: Some(20),
        online_cpus: 2,
        ..Default::default()
    };
    assert_eq!(cpu_pct_between(&prev, &curr), None);
    // The container restarted and the machine did not: only its own went back.
    let curr = StatSample {
        system_total: Some(10_000),
        ..curr
    };
    assert_eq!(cpu_pct_between(&prev, &curr), None);
}

#[test]
fn chunked_body_decoded() {
    let body = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
    assert_eq!(
        decode_chunked(body),
        b" world"
            .iter()
            .copied()
            .fold(b"hello".to_vec(), |mut v, c| {
                v.push(c);
                v
            })
    );
}

#[test]
fn chunked_body_handles_extensions_and_truncation() {
    assert_eq!(decode_chunked(b"3;x=1\r\nabc\r\n0\r\n\r\n"), b"abc");
    assert_eq!(decode_chunked(b"9\r\nabc"), b"abc");
    multitop_testassert::assert_empty!(decode_chunked(b""));
    multitop_testassert::assert_empty!(decode_chunked(b"zz\r\n"));
}

#[test]
fn cli_ps_parsed() {
    let text = "web\tUp 3 hours\tnginx\tabc123\ndb\tUp 2 days\tpostgres\tdef456\n";
    let c = parse_cli_ps(text);
    assert_eq!(c.len(), 2);
    assert_eq!(c[0].name, "web");
    assert_eq!(c[1].image, "postgres");
}

#[test]
fn cli_ps_skips_short_rows() {
    multitop_testassert::assert_empty!(parse_cli_ps(""));
    multitop_testassert::assert_empty!(parse_cli_ps("only\tone\n"));
    multitop_testassert::assert_empty!(parse_cli_ps("\ta\tb\n"));
}

#[test]
fn cli_stats_parsed() {
    let m = parse_cli_stats("web\t12.34%\t100MiB / 1GiB\n");
    assert_eq!(m["web"].0, "12.34%");
    assert_eq!(m["web"].1, "100MiB / 1GiB");
}

#[test]
fn cli_stats_skips_short_rows() {
    multitop_testassert::assert_empty!(parse_cli_stats("web\t1%\n"));
}

use multitop_agent::SortBy;

#[test]
fn render_empty_says_so() {
    let out = render("h", 80, 0, &[], &pal(), SortBy::Cpu);
    assert_eq!(out.len(), 2);
    assert!(out[1].contains("No running containers"));
}

#[test]
fn render_host_header_is_fullwidth() {
    assert!(render("h", 80, 0, &[], &pal(), SortBy::Cpu)[0].contains('\u{ff48}'));
}

#[test]
fn render_lists_containers() {
    let rows = vec![row("web", "Up 3 hours", 5.0), row("db", "Exited (0)", 70.0)];
    let out = render("h", 80, 0, &rows, &pal(), SortBy::Cpu);
    let all = out.join("\n");
    assert!(all.contains("web"));
    assert!(all.contains("db"));
    assert!(all.contains("NAME"));
    assert!(all.contains("STATUS"));
}

#[test]
fn render_colors_by_status() {
    // Against the view's own bands, not the palette's raw fields. The view is
    // adapted -- `for_theme` is the identity only where the palette already
    // clears the floor, and it does not everywhere -- so `ANSI.green` is not
    // always the escape drawn. The subject of this test is WHICH BAND a status
    // lands in, so that is what it asserts.
    let view = pal();
    let rows = vec![row("up", "Up 1 hour", 1.0), row("gone", "Exited (0)", 1.0)];
    let out = render("h", 80, 0, &rows, &view, SortBy::Cpu);
    assert!(out
        .iter()
        .find(|l| l.contains("up "))
        .unwrap()
        .contains(view.meter_low()));
    assert!(out
        .iter()
        .find(|l| l.contains("gone"))
        .unwrap()
        .contains(view.meter_mid()));
}

#[test]
fn render_flags_busy_containers() {
    let view = pal();
    let out = render("h", 80, 0, &[row("busy", "Up", 75.0)], &view, SortBy::Cpu);
    assert!(out
        .iter()
        .find(|l| l.contains("busy"))
        .unwrap()
        .contains(view.meter_mid()));
    let out = render("h", 80, 0, &[row("calm", "Up", 5.0)], &view, SortBy::Cpu);
    assert!(out
        .iter()
        .find(|l| l.contains("calm"))
        .unwrap()
        .contains(view.meter_low()));
}

#[test]
fn render_truncates_long_fields() {
    let rows = vec![row(
        "a-really-long-container-name",
        "Up 3 hours and counting",
        1.0,
    )];
    let out = strip_ansi(&render("h", 80, 0, &rows, &pal(), SortBy::Cpu).join("\n"));
    assert!(out.contains("..."));
}

#[test]
fn render_rows_are_aligned() {
    let rows = vec![
        row("a", "Up 1 second", 1.0),
        row("a-much-longer-name", "Exited (137) 4 weeks ago", 99.0),
        Row {
            name: "firefly-db".into(),
            status: "Up 2 hours (healthy)".into(),
            image: "nginx:latest".into(),
            cpu: "1.8%".into(),
            cpu_pct: Some(1.8),
            mem: Stats {
                cpu_pct: Some(0.0),
                mem_used: Some(29 * 1024 * 1024),
                mem_limit: Some(26_700_000_000),
            }
            .mem_string(),
            mem_bytes: Some(29 * 1024 * 1024),
        },
        Row {
            name: "jellyfin".into(),
            status: "Up 2 hours (healthy)".into(),
            image: "nginx:latest".into(),
            cpu: "640.0%".into(),
            cpu_pct: Some(640.0),
            mem: Stats {
                cpu_pct: Some(0.0),
                mem_used: Some(1023 * 1024),
                mem_limit: Some(1023 * (1 << 30)),
            }
            .mem_string(),
            mem_bytes: Some(1023 * 1024),
        },
        Row {
            name: "no-limit".into(),
            status: "Up".into(),
            image: "nginx:latest".into(),
            cpu: "0.0%".into(),
            cpu_pct: Some(0.0),
            mem: "-".into(),
            mem_bytes: Some(0),
        },
    ];

    for cols in [80usize, 100, 118, 200] {
        let out = render("h", cols, 0, &rows, &pal(), SortBy::Cpu);
        let widths: Vec<usize> = out[1..out.len() - 1]
            .iter()
            .filter(|l| !l.contains('\u{2500}'))
            .map(|l| strip_ansi(l).chars().count())
            .collect();
        assert_eq!(widths.len(), rows.len() + 1, "header plus every row");
        assert!(
            widths.windows(2).all(|w| w[0] == w[1]),
            "cols={cols} widths={widths:?}\n{}",
            out.iter()
                .map(|l| strip_ansi(l))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

#[test]
fn truncate_is_char_safe() {
    assert_eq!(
        truncate("\u{4f60}\u{597d}\u{4e16}\u{754c}", 4),
        "\u{4f60}..."
    );
    assert_eq!(truncate("ab", 4), "ab");
}

#[test]
fn mem_string_formats_both_sides() {
    let s = Stats {
        cpu_pct: Some(0.0),
        mem_used: Some(1024 * 1024),
        mem_limit: Some(1024 * 1024 * 1024),
    };
    assert_eq!(s.mem_string(), "1.0MiB/1.0GiB");
}

#[test]
fn render_survives_narrow_panel() {
    let out = render("h", 4, 0, &[row("x", "Up", 1.0)], &pal(), SortBy::Cpu);
    multitop_testassert::assert_not_empty!(out);
}

#[test]
fn render_respects_max_rows_budget() {
    let rows: Vec<_> = (0..10).map(|i| row(&format!("c{i}"), "Up", 1.0)).collect();
    let out = render("h", 80, 6, &rows, &pal(), SortBy::Cpu);
    assert_eq!(out.len(), 6);
    assert!(out
        .iter()
        .any(|l| l.contains("…+9 more") || l.contains("...+9 more")));
}

#[test]
fn render_by_memory_puts_the_biggest_first_then_cpu_then_name() {
    let big = Row {
        mem_bytes: Some(3 * 1024 * 1024),
        ..row("big", "Up", 1.0)
    };
    let rows = vec![
        row("bee", "Up", 50.0),
        row("ant", "Up", 50.0),
        row("cat", "Up", 90.0),
        big,
    ];
    let out = strip_ansi(&render("h", 80, 0, &rows, &pal(), SortBy::Mem).join("\n"));
    let at = |n: &str| out.find(n).unwrap_or(usize::MAX);
    assert!(at("big") < at("cat"), "{out}");
    assert!(at("cat") < at("ant"), "{out}");
    assert!(at("ant") < at("bee"), "{out}");
}
