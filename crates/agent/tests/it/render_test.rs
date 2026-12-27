// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.
use multitop_agent::color::{strip_ansi, ANSI};
use multitop_agent::conv::count;
use multitop_agent::proc::{Proc, Usage};
use multitop_agent::render::*;

/// The palette to draw with in these tests.
///
/// A view over the theme's own stated background, so the escapes are the
/// theme's own and an assertion naming a colour is asserting what the theme
/// says. `for_theme` rather than a chosen background on purpose: a test that
/// picks its own background is testing a palette the product never builds.
fn pal() -> multitop_agent::palette_view::PaletteView {
    multitop_agent::palette_view::PaletteView::for_theme(&ANSI)
}

const fn usage(total: u64, used: u64, pct: f64) -> Usage {
    Usage {
        total,
        used,
        pct: Some(pct),
    }
}

fn proc(pid: u32, name: &str, cpu: f64, mem: u64) -> Proc {
    Proc {
        pid,
        name: name.into(),
        cpu,
        mem,
    }
}

fn snap() -> Snapshot {
    Snapshot {
        host: "h".into(),
        ..Default::default()
    }
}

fn find(out: &[String], needle: &str) -> Vec<String> {
    out.iter().filter(|l| l.contains(needle)).cloned().collect()
}

fn labeled(out: &[String], label: &str) -> Vec<String> {
    let tag = format!("{}{}{}", ANSI.bold, label, ANSI.reset);
    out.iter().filter(|l| l.contains(&tag)).cloned().collect()
}

#[test]
fn host_line_is_fullwidth() {
    assert!(render(&snap(), 80, 0, 50, &pal())[0].contains('\u{ff48}'));
}

#[test]
fn host_line_never_overflows_narrow_panel() {
    let s = Snapshot {
        host: "a-very-long-hostname (192.0.2.1)".into(),
        ..snap()
    };
    assert!(strip_ansi(&render(&s, 20, 0, 4, &pal())[0]).contains('\u{ff41}'));
}

#[test]
fn single_core_uses_aggregate_bar() {
    let s = Snapshot {
        cpu_pct: Some(42.0),
        cpu_mhz: Some(3600.0),
        proc_names: Vec::new(),
        ..snap()
    };
    let out = render(&s, 80, 0, 50, &pal());
    assert!(out[1].contains("CPU") && out[1].contains("42%") && out[1].contains('['));
}

#[test]
fn dual_core_shows_per_core_cells() {
    let s = Snapshot {
        cores: vec![(0, Some(75.0), None), (1, Some(25.0), None)],
        ..snap()
    };
    let out = render(&s, 80, 0, 50, &pal());
    for want in ["CPU", "0:", "1:", "75%", "25%"] {
        assert!(out[1].contains(want), "missing {want} in {:?}", out[1]);
    }
}

#[test]
fn many_cores_wrap_to_multiple_rows() {
    let s = Snapshot {
        cores: (0..8).map(|i| (i, Some(count(i) * 10.0), None)).collect(),
        ..snap()
    };
    let out = render(&s, 40, 0, 20, &pal());
    assert!(
        out.iter()
            .filter(|l| l.contains(':') && l.contains('%'))
            .count()
            >= 2
    );
}

#[test]
fn mem_shown_when_total_present() {
    let s = Snapshot {
        mem: usage(1 << 31, 1 << 30, 50.0),
        ..snap()
    };
    let rows = labeled(&render(&s, 80, 0, 50, &pal()), "MEM");
    assert_eq!(rows.len(), 1);
    assert!(rows[0].contains("50%") && rows[0].contains("GiB"));
}

#[test]
fn a_figure_not_measured_keeps_its_row_without_a_bar() {
    let read = Snapshot {
        cpu_pct: Some(42.0),
        mem: usage(1 << 31, 1 << 30, 50.0),
        disk: usage(1 << 40, 1 << 38, 80.0),
        ..snap()
    };
    let height = render(&read, 80, 0, 50, &pal()).len();
    for (label, s) in [
        (
            "CPU",
            Snapshot {
                cpu_pct: None,
                ..read.clone()
            },
        ),
        (
            "MEM",
            Snapshot {
                mem: Usage::default(),
                ..read.clone()
            },
        ),
        (
            "DSK",
            Snapshot {
                disk: Usage::default(),
                ..read.clone()
            },
        ),
    ] {
        let out = render(&s, 80, 0, 50, &pal());
        let rows = labeled(&out, label);
        assert_eq!(rows.len(), 1, "{label}: {out:?}");
        assert_eq!(strip_ansi(&rows[0]), format!(" {label} --"));
        assert_eq!(out.len(), height, "{label}: the other rows keep theirs");
    }
}

#[test]
fn the_smallest_size_says_which_figure_was_not_measured() {
    let s = Snapshot {
        cpu_pct: Some(42.0),
        disk: usage(1 << 40, 1 << 38, 80.0),
        ..snap()
    };
    assert_eq!(
        strip_ansi(&render(&s, 80, 3, 50, &pal())[1]),
        " CPU 42%  MEM --  DSK 80%"
    );
}

#[test]
fn a_core_not_measured_keeps_its_cell_and_the_width_of_it() {
    for cols in [80usize, 40] {
        let cells = |second: Option<f64>| {
            let s = Snapshot {
                cores: vec![
                    (0, Some(75.0), None),
                    (1, second, None),
                    (2, Some(5.0), None),
                ],
                ..snap()
            };
            strip_ansi(&render(&s, cols, 0, bar_len_for(cols), &pal())[1])
        };
        let (read, unread) = (cells(Some(25.0)), cells(None));
        assert!(unread.contains(" --"), "{unread:?}");
        assert!(!unread.contains("0%"), "{unread:?}");
        assert_eq!(read.find("2:"), unread.find("2:"), "{read:?} {unread:?}");
    }
}

#[test]
fn disk_shown_when_total_present() {
    let s = Snapshot {
        disk: usage(1 << 40, 1 << 38, 80.0),
        ..snap()
    };
    let rows = labeled(&render(&s, 80, 0, 50, &pal()), "DSK");
    assert_eq!(rows.len(), 1);
    assert!(rows[0].contains("80%") && rows[0].contains("TiB"));
}

#[test]
fn net_shown_when_traffic() {
    let s = Snapshot {
        rx_rate: 2e6,
        tx_rate: 3e6,
        ..snap()
    };
    let rows = find(&render(&s, 80, 0, 50, &pal()), "NET");
    assert_eq!(rows.len(), 1);
    assert!(rows[0].contains('\u{2191}') && rows[0].contains('\u{2193}'));
}

#[test]
fn net_omitted_when_idle() {
    let s = Snapshot {
        rx_rate: 500.0,
        tx_rate: 500.0,
        ..snap()
    };
    multitop_testassert::assert_empty!(find(&render(&s, 80, 0, 50, &pal()), "NET"));
}

#[test]
fn net_threshold_is_strictly_above_1k() {
    assert!(!shows_net(1024.0, 1024.0));
    assert!(shows_net(1025.0, 0.0));
    assert!(shows_net(0.0, 1025.0));
}

#[test]
fn procs_are_listed_with_header() {
    let s = Snapshot {
        procs: vec![
            proc(100, "python3", 2.5, 45_000),
            proc(200, "bash", 0.5, 12_000),
        ],
        ..snap()
    };
    let all = render(&s, 80, 0, 50, &pal()).join("\n");
    assert!(all.contains("python3") && all.contains("bash") && all.contains("PID"));
}

#[test]
fn empty_proc_list_draws_no_table() {
    let out = render(&snap(), 80, 0, 50, &pal());
    assert!(!out.iter().any(|l| l.contains("PID")));
}

#[test]
fn long_proc_name_is_truncated() {
    let s = Snapshot {
        procs: vec![proc(1, "verylongprocessnameishere", 1.0, 1000)],
        ..snap()
    };
    assert!(render(&s, 80, 0, 50, &pal()).join("\n").contains("..."));
}

#[test]
fn truncated_name_fits_exactly() {
    assert_eq!(truncate_name("abcdefghij", 6), "abc...");
    assert_eq!(truncate_name("abc", 6), "abc");
    assert_eq!(truncate_name("abcdef", 6), "abc...");
    assert_eq!(truncate_name("abcde", 6), "abcde");
}

#[test]
fn truncate_name_is_char_safe() {
    assert_eq!(
        truncate_name("\u{4f60}\u{597d}\u{4e16}\u{754c}\u{ff01}", 4),
        "\u{4f60}..."
    );
}

#[test]
fn hot_proc_is_highlighted() {
    let s = Snapshot {
        procs: vec![proc(1, "hungry", 95.0, 1000)],
        ..snap()
    };
    let view = pal();
    let out = render(&s, 80, 0, 50, &view);
    assert!(out
        .iter()
        .find(|l| l.contains("hungry"))
        .unwrap()
        .contains(view.meter_mid()));
}

#[test]
fn highlight_threshold_is_ten_percent() {
    // The view's mid band, for the reason the other colour assertions here name:
    // the view is adapted, so the palette's raw `yellow` is not the escape the
    // renderer emits. What this test is about is the THRESHOLD -- 9.9 is not
    // highlighted, 10.0 is -- and that is independent of which exact escape the
    // band carries.
    let view = pal();
    for (cpu, hot) in [(9.9, false), (10.0, true)] {
        let s = Snapshot {
            procs: vec![proc(1, "solo", cpu, 0)],
            ..snap()
        };
        let out = render(&s, 80, 0, 50, &view);
        let line = out.iter().find(|l| l.contains("solo")).unwrap();
        assert_eq!(line.contains(view.meter_mid()), hot, "cpu={cpu}");
    }
}

#[test]
fn mem_and_dsk_rows_have_constant_width() {
    let a = Snapshot {
        mem: usage(1 << 31, 1 << 30, 50.0),
        ..snap()
    };
    let b = Snapshot {
        mem: usage(1 << 30, 1 << 20, 12.5),
        ..snap()
    };
    let wa = strip_ansi(&labeled(&render(&a, 80, 0, 48, &pal()), "MEM")[0])
        .chars()
        .count();
    let wb = strip_ansi(&labeled(&render(&b, 80, 0, 48, &pal()), "MEM")[0])
        .chars()
        .count();
    assert_eq!(wa, wb);
}

#[test]
fn mem_and_dsk_rows_match_each_other() {
    let s = Snapshot {
        mem: usage(1 << 31, 1 << 30, 50.0),
        disk: usage(1 << 40, 1 << 38, 80.0),
        ..snap()
    };
    let out = render(&s, 80, 0, 48, &pal());
    assert_eq!(
        strip_ansi(&labeled(&out, "MEM")[0]).chars().count(),
        strip_ansi(&labeled(&out, "DSK")[0]).chars().count()
    );
}

#[test]
fn percentage_is_right_aligned() {
    let s = Snapshot {
        mem: usage(1 << 31, 1 << 30, 50.0),
        ..snap()
    };
    assert!(strip_ansi(&labeled(&render(&s, 80, 0, 48, &pal()), "MEM")[0]).contains("  50%"));
}

#[test]
fn proc_rows_stay_aligned_across_all_size_magnitudes() {
    let sizes = [
        0u64,
        999,
        1024,
        1000 * 1024,
        1023 * 1024 + 1023,
        1024 * 1024,
        1005 * 1024 * 1024,
        1 << 30,
        1023 * (1 << 30),
        1 << 40,
    ];
    let procs: Vec<Proc> = sizes
        .iter()
        .enumerate()
        .map(|(i, &m)| {
            proc(
                u32::try_from(i).expect("a small index") + 1,
                "proc",
                count(i),
                m,
            )
        })
        .collect();
    let s = Snapshot { procs, ..snap() };

    for cols in [60usize, 80, 120] {
        let out = render(&s, cols, 0, bar_len_for(cols), &pal());
        let widths: Vec<usize> = out
            .iter()
            .skip_while(|l| !l.contains("PID"))
            .skip(1)
            .map(|l| strip_ansi(l).chars().count())
            .collect();
        assert!(widths.len() >= 5);
        assert!(
            widths.windows(2).all(|w| w[0] == w[1]),
            "cols={cols} widths={widths:?}"
        );
    }
}
