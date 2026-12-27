use super::*;
use multitop_agent::conv::count;

// ------------------------------------------------------------------- braille

#[test]
fn a_full_column_is_all_eight_dots() {
    // One sample at full scale, in a one-cell graph: the sample is right
    // aligned, so it fills the right-hand dot column and leaves the left blank.
    // Right column, all four rows = dots 4,5,6,8 = 0x08|0x10|0x20|0x80 = 0xB8.
    assert_eq!(braille_rows(&[Some(100.0)], 100.0, 1, 1), vec!["\u{28b8}"]);
}

#[test]
fn two_samples_fill_the_two_dot_columns_of_one_cell() {
    // Left column at half scale is its bottom two dots (7 and 3 = 0x40|0x04);
    // the right column is full (0xB8). Together 0xFC.
    assert_eq!(
        braille_rows(&[Some(50.0), Some(100.0)], 100.0, 1, 1),
        vec!["\u{28fc}"]
    );
}

#[test]
fn a_sample_not_taken_draws_nothing_and_a_zero_draws_a_dot() {
    // U+2800 is a braille cell with no dots: dots 7 and 8 are the bottom row.
    let cell = |samples: &[Option<f64>]| braille_rows(samples, 100.0, 1, 1).concat();
    assert_eq!(cell(&[None, None]), "\u{2800}");
    assert_eq!(cell(&[Some(0.0), Some(0.0)]), "\u{28c0}");
    assert_eq!(cell(&[Some(0.0), None]), "\u{2840}");
}

#[test]
fn the_newest_sample_is_at_the_right_and_the_gap_is_on_the_left() {
    // Two cells, one sample: three of the four dot columns are empty, and the
    // one that is not is the last.
    let rows = braille_rows(&[Some(100.0)], 100.0, 2, 1);
    assert_eq!(rows, vec!["\u{2800}\u{28b8}"]);
}

#[test]
fn a_graph_taller_than_one_cell_fills_upward_from_the_bottom() {
    // Two cells tall is eight dot rows. Half scale is four of them, which is
    // exactly the lower cell -- the upper one must be untouched.
    let rows = braille_rows(&[Some(50.0)], 100.0, 1, 2);
    assert_eq!(rows, vec!["\u{2800}", "\u{28b8}"]);
}

#[test]
fn a_machine_doing_nothing_still_draws_one_dot() {
    // The distinction that matters: a machine doing nothing looks different
    // from a machine that has stopped reporting.
    assert_eq!(dots_for(Some(0.01), 100.0, 8), 1);
    assert_eq!(dots_for(Some(0.0), 100.0, 8), 1);
    assert_eq!(
        dots_for(Some(0.0), 0.0, 8),
        1,
        "a link that never had traffic"
    );
    assert_eq!(dots_for(None, 100.0, 8), 0);
}

#[test]
fn a_value_over_the_scale_is_clamped_rather_than_overflowing_the_cell() {
    assert_eq!(dots_for(Some(500.0), 100.0, 4), 4);
    // And the degenerate scales cannot divide by zero or index off the grid.
    assert_eq!(dots_for(Some(5.0), 0.0, 4), 1);
    assert_eq!(dots_for(Some(5.0), 100.0, 0), 0);
    assert_eq!(dots_for(Some(f64::NAN), 100.0, 4), 0);
}

#[test]
fn a_graph_with_no_room_draws_nothing_rather_than_panicking() {
    assert_eq!(
        braille_rows(&[Some(50.0)], 100.0, 0, 3),
        Vec::<String>::new()
    );
    assert_eq!(
        braille_rows(&[Some(50.0)], 100.0, 3, 0),
        Vec::<String>::new()
    );
    // More samples than dot columns: the oldest fall off the left.
    let rows = braille_rows(&[Some(100.0), Some(0.0), Some(0.0), Some(0.0)], 100.0, 1, 1);
    assert_eq!(rows, vec!["\u{28c0}"], "an old sample was still drawn");
}

// ------------------------------------------------------------------ the view

#[test]
fn a_panel_with_no_samples_says_so_instead_of_drawing_a_flat_line() {
    let out = render_graphs(&History::default(), 40, 9, &plain(), 1, at(0));
    let text = out.join("\n");
    assert!(
        text.contains("no samples yet"),
        "an empty history drew something that looks like data:\n{text}"
    );
}

#[test]
fn a_part_empty_graph_says_how_many_samples_it_has() {
    let text = |n: usize| {
        let mut h = History::default();
        for i in 0..n {
            let mut snap = snapshot(5.0, 50, 0.0, 0.0);
            snap.cpu_mhz = None;
            h.record(&snap, at(i));
        }
        render_graphs(&h, 40, 9, &plain(), 1, at(n - 1)).join("\n")
    };
    assert!(text(1).contains("-- MHz, 1 sample"), "{}", text(1));
    // Two samples a cell: 79 leave one dot column blank, 80 fill the graph.
    assert!(text(79).contains("79 samples"), "{}", text(79));
    assert!(!text(80).contains(" samples"), "{}", text(80));
}

#[test]
fn the_history_folder_older_versions_wrote_is_deleted() {
    let home = tempfile::tempdir().expect("tempdir");
    let cache = home.path().join(".cache/multitop");
    std::fs::create_dir_all(cache.join("history")).expect("plant");
    std::fs::write(cache.join("history/alpha.zst"), "old").expect("plant");
    std::fs::write(cache.join("other"), "kept").expect("plant");
    let at = || Some(home.path().as_os_str().to_owned());

    delete_saved(true, at()).expect("the mock is on");
    assert!(
        cache.join("history/alpha.zst").exists(),
        "a test run reached it"
    );
    delete_saved(false, at()).expect("deleted");
    assert!(!cache.join("history").exists());
    assert!(cache.join("other").exists(), "only the history goes");
    delete_saved(false, at()).expect("already gone is not a fault");
    delete_saved(false, None).expect("no home, nothing to delete");

    std::fs::write(cache.join("history"), "a file, not a folder").expect("plant");
    delete_saved(false, at()).expect_err("what cannot be deleted is reported");
}

#[test]
fn the_four_graphs_carry_headings_and_the_current_readings() {
    let mut h = History::default();
    h.record(&snapshot(75.0, 50, 1024.0, 4096.0), at(0));
    let text = render_graphs(&h, 40, 20, &plain(), 1, at(0)).join("\n");

    assert!(text.contains("CPU"), "{text}");
    assert!(
        text.contains("75%"),
        "the current CPU reading is missing:\n{text}"
    );
    assert!(text.contains("MEM"), "{text}");
    assert!(
        text.contains("50%"),
        "the current MEM reading is missing:\n{text}"
    );
    // Each direction of the link on its own. One combined line could not say
    // which way the traffic was going.
    assert!(
        text.contains("NET \u{2193} down"),
        "no download graph:\n{text}"
    );
    assert!(text.contains("NET \u{2191} up"), "no upload graph:\n{text}");
    // An autoscaled graph with no number on it is a shape that could mean a
    // kilobyte or a gigabit, so the scale is named.
    assert!(
        text.contains("peak"),
        "the net graphs did not say their scale:\n{text}"
    );
}

#[test]
fn the_first_line_is_left_for_the_banner_to_overwrite() {
    // Row 0 of every pane is composed in `ui::draw` from the host name and the
    // scroll badge, over whatever the renderer put there. The CPU heading was
    // on that line and invisible because of it.
    let mut h = History::default();
    h.record(&snapshot(75.0, 50, 0.0, 0.0), at(0));

    for rows in [1usize, 2, 4, 9, 20] {
        let out = render_graphs(&h, 40, rows, &plain(), 1, at(0));
        assert_eq!(
            out.first().map(String::as_str),
            Some(""),
            "at {rows} rows the first line was not left for the banner: {out:?}"
        );
        assert!(
            !out.first().unwrap().contains("CPU"),
            "the CPU heading is on the row the banner overwrites"
        );
    }
}

#[test]
fn the_cpu_heading_carries_the_current_clock() {
    let mut h = History::default();
    let mut snap = snapshot(40.0, 50, 0.0, 0.0);
    snap.cpu_mhz = Some(3600.0);
    h.record(&snap, at(0));
    let text = render_graphs(&h, 40, 20, &plain(), 1, at(0)).join("\n");
    assert!(
        text.contains("3.60 GHz"),
        "no clock on the CPU heading:\n{text}"
    );

    // Under a gigahertz it reads in megahertz rather than as `0.80 GHz`.
    let mut slow = History::default();
    let mut snap = snapshot(40.0, 50, 0.0, 0.0);
    snap.cpu_mhz = Some(800.0);
    slow.record(&snap, at(0));
    assert!(render_graphs(&slow, 40, 20, &plain(), 1, at(0))
        .join("\n")
        .contains("800 MHz"));
}

#[test]
fn a_machine_that_publishes_no_clock_says_so_rather_than_showing_zero() {
    // Apple Silicon exposes no current-frequency reading at all. "Not measured"
    // and "idling at nothing" must not look the same.
    let mut h = History::default();
    let mut snap = snapshot(40.0, 50, 0.0, 0.0);
    snap.cpu_mhz = None;
    h.record(&snap, at(0));

    let text = render_graphs(&h, 40, 20, &plain(), 1, at(0)).join("\n");
    assert!(
        text.contains("-- MHz"),
        "an absent clock was not marked:\n{text}"
    );
    assert!(
        !text.contains("0 MHz"),
        "an absent clock was drawn as zero:\n{text}"
    );
}

#[test]
fn both_directions_of_the_link_share_one_scale() {
    // A link where download dwarfs upload must read as exactly that. Scaling
    // each graph to its own peak would draw them the same height.
    let mut h = History::default();
    h.record(&snapshot(10.0, 10, 1_000_000.0, 1_000.0), at(0));
    let out = render_graphs(&h, 20, 20, &plain(), 1, at(0));

    let dots = |from: usize| -> usize {
        out[from + 1..]
            .iter()
            .take_while(|l| !l.contains("NET") && !l.contains("MEM"))
            .map(|l| {
                l.chars()
                    .filter(|c| ('\u{2801}'..='\u{28ff}').contains(c))
                    .count()
            })
            .sum()
    };
    let down_at = out.iter().position(|l| l.contains("down")).expect("down");
    let up_at = out.iter().position(|l| l.contains("up")).expect("up");
    assert!(
        dots(down_at) > dots(up_at),
        "upload was drawn as busy as download:\n{}",
        out.join("\n")
    );
}

#[test]
fn the_graphs_fill_the_rows_they_are_given() {
    let mut h = History::default();
    for i in 0..20 {
        h.record(&snapshot(count(i) * 5.0, 10, 0.0, 0.0), at(i));
    }
    for rows in 3..=20usize {
        let out = render_graphs(&h, 30, rows, &plain(), 1, at(19));
        assert!(
            out.len() <= rows,
            "at {rows} rows the graphs drew {} lines and would be clipped",
            out.len()
        );
    }
}

#[test]
fn a_pane_with_room_for_only_one_graph_draws_cpu_properly() {
    // Three headings and nothing else would be three labels and no graph. One
    // real graph beats three useless ones.
    let mut h = History::default();
    h.record(&snapshot(60.0, 10, 0.0, 0.0), at(0));
    let out = render_graphs(&h, 30, 4, &plain(), 1, at(0));
    let text = out.join("\n");
    assert!(text.contains("CPU"), "{text}");
    assert!(
        !text.contains("MEM"),
        "three graphs were squeezed in:\n{text}"
    );
    assert!(
        out.len() > 1,
        "the one graph it kept was a heading with no plot:\n{text}"
    );
}

#[test]
fn a_single_row_pane_is_a_heading_and_no_plot() {
    let mut h = History::default();
    h.record(&snapshot(60.0, 10, 0.0, 0.0), at(0));
    assert_eq!(render_graphs(&h, 30, 1, &plain(), 1, at(0)).len(), 1);
}

#[test]
fn render_alerts_empty_and_active() {
    let empty_h = History::default();
    let res = multitop::graphs::render_alerts(
        &empty_h,
        40,
        10,
        &plain(),
        multitop::graphs::AlertConfig::default(),
        at(0),
    );
    assert!(res.join("\n").contains("waiting for first Monitor packet"));

    assert_eq!(
        multitop::graphs::render_alerts(
            &empty_h,
            40,
            0,
            &plain(),
            multitop::graphs::AlertConfig::default(),
            at(0),
        )
        .len(),
        2
    );

    let mut h = History::default();
    for i in 0..15 {
        h.record(&snapshot(count(i) * 5.0, 20, 0.0, 0.0), at(i));
    }
    let res = multitop::graphs::render_alerts(
        &h,
        40,
        10,
        &plain(),
        multitop::graphs::AlertConfig {
            cpu: Some(50),
            mem: Some(85),
            disk: Some(90),
            vault_locked: false,
        },
        at(14),
    );
    let text = res.join("\n");
    assert!(text.contains("ALERTS 30m"), "{text}");
    assert!(text.contains("breaching"), "{text}");

    let res = multitop::graphs::render_alerts(
        &h,
        40,
        10,
        &plain(),
        multitop::graphs::AlertConfig {
            cpu: Some(99),
            mem: Some(99),
            disk: Some(99),
            vault_locked: false,
        },
        at(14),
    );
    let text2 = res.join("\n");
    assert!(text2.contains("ok"), "{text2}");

    let res = multitop::graphs::render_alerts(
        &h,
        40,
        10,
        &plain(),
        multitop::graphs::AlertConfig {
            cpu: Some(99),
            mem: Some(99),
            disk: Some(99),
            vault_locked: true,
        },
        at(14),
    );
    let text3 = res.join("\n");
    assert!(text3.contains("breaching"), "{text3}");
}
