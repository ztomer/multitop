//! What a history keeps, and how a time without a sample is kept and drawn.

use super::*;
use multitop::history::Sample;
use multitop_agent::color::strip_ansi;
use multitop_agent::conv::count;
use std::time::UNIX_EPOCH;

/// The CPU figure of the last `n` columns at `now`.
fn cpu(h: &History, n: usize, now: SystemTime) -> Vec<Option<f64>> {
    let columns = h.columns(n, now);
    columns.iter().map(|c| c.and_then(|s| s.cpu)).collect()
}

/// A history with one sample of each CPU percent, an interval apart.
fn taken(percents: impl IntoIterator<Item = f64>) -> History {
    let mut h = History::default();
    for (i, percent) in percents.into_iter().enumerate() {
        h.record(&snapshot(percent, 50, 0.0, 0.0), at(i));
    }
    h
}

#[test]
fn a_history_keeps_the_newest_samples_and_drops_the_oldest() {
    multitop_testassert::assert_empty!(History::default());
    let h = taken((0..SAMPLES + 10).map(count));
    let kept = cpu(&h, SAMPLES + 10, at(SAMPLES + 9));
    assert_eq!(kept.len(), SAMPLES, "the ring changed size");
    assert_eq!(kept[0], Some(10.0), "the oldest was not the one evicted");
    assert_eq!(kept[SAMPLES - 1], Some(count(SAMPLES + 9)));
}

#[test]
fn a_figure_that_is_no_number_is_not_a_sample_and_cannot_poison_the_scale() {
    // A rate is two counters subtracted. Across a counter reset that arithmetic
    // produces a negative, and across a divide by a zero interval a NaN. Either
    // one reaching the peak would wreck the autoscale for every later sample.
    let mut h = History::default();
    for (i, bad) in [f64::NAN, -500.0, f64::INFINITY].into_iter().enumerate() {
        h.record(&snapshot(bad, 50, bad, bad), at(i));
    }
    h.record(&snapshot(10.0, 50, 1000.0, 1000.0), at(3));
    assert_eq!(cpu(&h, 4, at(3)), vec![None, None, None, Some(10.0)]);
    let columns = h.columns(4, at(3));
    let rates = |c: &Option<Sample>| c.map(|s| (s.rx, s.tx));
    assert_eq!(rates(&columns[0]), Some((None, None)));

    let text = render_graphs(&h, 20, 9, &plain(), 1, at(3)).join("\n");
    assert!(text.contains("peak 1000/s"), "{text}");
}

#[test]
fn the_time_before_the_first_sample_is_not_a_gap() {
    // Not padded: a graph drawn over invented columns reports on the minutes
    // before anyone was watching.
    let h = taken([1.0, 2.0]);
    assert_eq!(cpu(&h, 50, at(1)), vec![Some(1.0), Some(2.0)]);
    assert_eq!(History::default().columns(10, at(1)), vec![]);
}

#[test]
fn a_figure_not_measured_keeps_its_place_in_step_with_the_others() {
    let mut h = History::default();
    let mut second = snapshot(42.0, 25, 1000.0, 2000.0);
    h.record(&second, at(0));
    second.cpu_pct = None;
    second.mem = Usage::default();
    second.cpu_mhz = None;
    h.record(&second, at(1));
    h.record(&snapshot(44.0, 25, 1000.0, 2000.0), at(2));
    let columns = h.columns(8, at(2));
    let of = |figure: fn(&Sample) -> Option<f64>| -> Vec<Option<f64>> {
        columns
            .iter()
            .map(|c| c.as_ref().and_then(figure))
            .collect()
    };
    assert_eq!(of(|s| s.cpu), vec![Some(42.0), None, Some(44.0)]);
    assert_eq!(of(|s| s.mem), vec![Some(25.0), None, Some(25.0)]);
    assert_eq!(of(|s| s.mhz), vec![Some(3600.0), None, Some(3600.0)]);
    assert_eq!(of(|s| s.disk), vec![Some(10.0); 3]);
    assert_eq!(of(|s| s.rx), vec![Some(1000.0); 3]);
    assert_eq!(of(|s| s.tx), vec![Some(2000.0); 3]);
}

/// A lost minute is thirty columns, whether samples came after it or not.
#[test]
fn a_lost_link_is_a_gap_as_wide_as_the_time_it_lasted() {
    let mut h = taken([10.0, 20.0]);
    let gap = [None; 29];
    let before = [Some(10.0), Some(20.0)];
    assert_eq!(cpu(&h, 90, at(31)), [&before[..], &gap].concat());

    h.record(&snapshot(30.0, 50, 0.0, 0.0), at(31));
    let after = [Some(30.0)];
    assert_eq!(cpu(&h, 90, at(31)), [&before[..], &gap, &after].concat());
    // A gap wider than the view fills it and no more, and one the view ends in
    // is cut at its edge.
    assert_eq!(cpu(&h, 90, at(9_999)), vec![None; 90]);
    assert_eq!(cpu(&h, 3, at(31)), vec![None, None, Some(30.0)]);
}

#[test]
fn a_sample_a_little_late_is_no_gap_and_neither_is_a_clock_set_back() {
    let ms = Duration::from_millis;
    let late = |by: Duration| {
        let mut h = taken([10.0]);
        h.record(&snapshot(20.0, 50, 0.0, 0.0), at(0) + by);
        cpu(&h, 9, at(0) + by).len()
    };
    for by in [0, 300, 2_050, 3_999] {
        assert_eq!(late(ms(by)), 2, "{by} ms after the last");
    }
    assert_eq!(late(ms(4_000)), 3, "one did not come");

    let mut h = taken([10.0]);
    h.record(&snapshot(20.0, 50, 0.0, 0.0), at(0) - ms(3_600_000));
    let now = at(0) - ms(3_600_000);
    assert_eq!(cpu(&h, 9, now), vec![Some(10.0), Some(20.0)]);
}

/// What `/api/history` answers: the shape it had, `null` for what was not
/// taken, and the time of each sample beside it.
#[test]
fn the_history_as_json_breaks_the_line_where_the_link_was_lost() {
    let mut h = taken([10.0]);
    let mut unread = snapshot(0.0, 50, 7.0, 8.0);
    unread.cpu_pct = None;
    h.record(&unread, at(1));
    h.record(&snapshot(30.0, 50, 9.0, 0.0), at(31));
    let ms = |n| at(n).duration_since(UNIX_EPOCH).unwrap().as_millis();
    let json: serde_json::Value = h.json(at(31));
    let null = serde_json::Value::Null;
    let (first, second, lost, third) = (ms(0), ms(1), ms(2), ms(31));
    assert_eq!(json["at"], serde_json::json!([first, second, lost, third]));
    let samples = |name: &str| json[name]["samples"].clone();
    assert_eq!(samples("cpu"), serde_json::json!([10.0, null, null, 30.0]));
    assert_eq!(samples("rx"), serde_json::json!([0.0, 7.0, null, 9.0]));
    for name in ["mem", "disk", "tx", "mhz"] {
        assert_eq!(samples(name).as_array().unwrap().len(), 4, "{name}");
    }
    // A host that does not answer now ends in the break.
    let lost = h.json(at(40));
    assert_eq!(lost["at"][4], serde_json::json!(ms(32)));
    assert_eq!(lost["cpu"]["samples"][4], null);
}

/// The braille rows under the heading that holds `name`.
fn plot_under(frame: &[String], name: &str) -> Vec<String> {
    let at = frame.iter().position(|l| l.contains(name)).expect(name);
    let rows = frame[at + 1..].iter().map(|l| strip_ansi(l));
    rows.take_while(|l| l.chars().all(|c| ('\u{2800}'..='\u{28ff}').contains(&c)))
        .collect()
}

/// Ten busy samples, twenty seconds of nothing, ten samples of an idle host:
/// five cells drawn, five empty, five with a line of dots along the bottom.
#[test]
fn a_gap_is_empty_columns_and_an_idle_host_is_a_line() {
    let mut h = taken([50.0; 10]);
    for i in 20..30 {
        h.record(&snapshot(0.0, 0, 0.0, 0.0), at(i));
    }
    let frame = render_graphs(&h, 15, 9, &plain(), 1, at(29));
    let empty = "\u{2800}".repeat(5);
    let idle = "\u{28c0}".repeat(5);
    for (name, busy) in [
        ("CPU", "\u{28e4}"),
        ("MEM", "\u{28e4}"),
        ("down", "\u{28c0}"),
        ("up", "\u{28c0}"),
    ] {
        let rows = plot_under(&frame, name);
        let want = format!("{}{empty}{idle}", busy.repeat(5));
        assert_eq!(rows.last(), Some(&want), "{name}: {frame:#?}");
    }

    // The host stopped answering ten intervals ago: the gap stands at the
    // right, and no old figure is said to be the one now.
    let frame = render_graphs(&h, 20, 9, &plain(), 1, at(40));
    let rows = plot_under(&frame, "CPU");
    assert!(rows[0].ends_with(&format!("{idle}{empty}")), "{frame:#?}");
    let text = strip_ansi(&frame.join("\n"));
    for heading in ["CPU -- -- MHz", "MEM --", "peak 0/s --"] {
        assert!(text.contains(heading), "{heading}: {text}");
    }
    let muted = format!("{}--{}", plain().muted(), plain().reset);
    let said = frame.iter().filter(|l| l.ends_with(&muted)).count();
    assert_eq!(said, 3, "MEM and both ways of the link: {frame:#?}");
}

#[test]
fn the_alerts_draw_a_gap_empty_and_a_quiet_host_as_a_line() {
    let alerts = |h: &History, now| {
        let cfg = multitop::graphs::AlertConfig::default();
        multitop::graphs::render_alerts(h, 15, 3, &plain(), cfg, now)
    };
    let mut h = taken([99.0; 10]);
    for i in 20..30 {
        h.record(&snapshot(1.0, 1, 0.0, 0.0), at(i));
    }
    let frame = alerts(&h, at(29));
    let (full, empty, line) = ("\u{28ff}", "\u{2800}", "\u{28c0}");
    let want = [full, empty, line].map(|c| c.repeat(5)).concat();
    assert_eq!(plot_under(&frame, "ALERTS"), vec![want]);
    let text = strip_ansi(&frame.join("\n"));
    assert!(text.contains("ok 10/20 breaching"), "only samples: {text}");

    // Not known now, and not "ok".
    let text = strip_ansi(&alerts(&h, at(39)).join("\n"));
    assert!(text.contains("-- 10/20 breaching"), "{text}");

    // A sample with no figure in it was not judged. One with a single figure
    // was, by that one.
    let mut h = History::default();
    let none = Snapshot::default();
    h.record(&none, at(0));
    let full_disk = Snapshot {
        disk: Usage::new(100, 95),
        ..Snapshot::default()
    };
    h.record(&full_disk, at(1));
    let frame = alerts(&h, at(1));
    let text = strip_ansi(&frame.join("\n"));
    assert!(text.contains("breaching 1/1"), "{text}");
    let row = plot_under(&frame, "ALERTS").concat();
    assert!(row.ends_with('\u{28b8}'), "{row}");
}
