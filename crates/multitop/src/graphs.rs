//! The `G` view: CPU, memory and network drawn as braille area graphs.
//!
//! Braille gives four times the vertical resolution and twice the horizontal
//! resolution of block characters, in one cell, in a font every terminal
//! already has. A pane four rows tall becomes a graph sixteen steps deep,
//! which is the difference between a shape and a staircase.
//!
//! The graphs are drawn from `history::History`, which every panel fills from
//! the Monitor packets it is already receiving. Nothing here talks to the
//! agent.

use std::time::SystemTime;

use multitop_agent::fmt::NOT_MEASURED;
use multitop_agent::palette_view::PaletteView;

use crate::history::{History, Sample};

/// Dot columns per braille cell, and dot rows per braille cell.
const DOT_COLS: usize = 2;
const DOT_ROWS: usize = 4;

/// The braille block starts here; the low eight bits of the offset are the
/// dots.
const BRAILLE_BASE: u32 = 0x2800;

/// Where a clock reads better in gigahertz than in megahertz.
const GHZ_IN_MHZ: f64 = 1000.0;

/// The 30 minutes the alert view looks back, in columns of one interval each.
pub const ALERT_HISTORY_WINDOW_COLUMNS: usize = 900;

#[derive(Clone, Copy, Default)]
pub struct AlertConfig {
    pub cpu: Option<u8>,
    pub mem: Option<u8>,
    pub disk: Option<u8>,
    pub vault_locked: bool,
}

/// Bit for each dot, indexed `[column][row]`.
///
/// Braille numbers its dots 1-6 down the two columns and adds 7 and 8 at the
/// bottom afterwards, which is why the fourth row is not `0x08` and `0x80` is
/// not where the pattern suggests. Writing the table out is the only way this
/// reads correctly.
const DOT_BITS: [[u8; DOT_ROWS]; DOT_COLS] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

/// How many dots tall a bar is, for `value` against a full scale of `max`.
///
/// A sample that was taken gets at least one dot, a zero too: a graph that
/// draws nothing for an idle machine is indistinguishable from one that has
/// lost its connection, and those are very different things. Only a figure
/// that was not taken draws nothing.
#[must_use]
pub fn dots_for(value: Option<f64>, max: f64, dot_rows: usize) -> usize {
    let Some(value) = value.filter(|v| v.is_finite() && dot_rows > 0) else {
        return 0;
    };
    if max <= 0.0 {
        return 1;
    }
    let scaled = multitop_agent::conv::whole_usize(
        ((value / max) * multitop_agent::conv::count(dot_rows)).ceil(),
    );
    scaled.clamp(1, dot_rows)
}

/// An area graph as `height` rows of braille, `width` cells wide.
///
/// The newest sample is at the right, which is the direction every other
/// history display in this program runs. Fewer samples than the graph is wide
/// leaves the left end blank rather than stretching what there is: a stretched
/// graph claims history the panel does not have. A sample that was not taken
/// is an empty column, never a zero.
#[must_use]
pub fn braille_rows(samples: &[Option<f64>], max: f64, width: usize, height: usize) -> Vec<String> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let dot_rows = height * DOT_ROWS;
    let dot_cols = width * DOT_COLS;
    let shown = &samples[samples.len().saturating_sub(dot_cols)..];
    // Right-aligned: the blank is on the left, where the past would be.
    let pad = dot_cols - shown.len();

    // `[row][cell]` of dot bits, filled from the bottom up.
    let mut cells = vec![vec![0u8; width]; height];
    for (i, value) in shown.iter().enumerate() {
        let dot_col = pad + i;
        let filled = dots_for(*value, max, dot_rows);
        for d in 0..filled {
            // `d` counts up from the bottom of the graph; rows count down from
            // the top, so the two have to be turned around here exactly once.
            let from_top = dot_rows - 1 - d;
            let (row, dot_row) = (from_top / DOT_ROWS, from_top % DOT_ROWS);
            let (cell, dot) = (dot_col / DOT_COLS, dot_col % DOT_COLS);
            if let Some(slot) = cells.get_mut(row).and_then(|r| r.get_mut(cell)) {
                *slot |= DOT_BITS[dot][dot_row];
            }
        }
    }

    cells
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|bits| char::from_u32(BRAILLE_BASE + u32::from(bits)).unwrap_or(' '))
                .collect()
        })
        .collect()
}

/// One labelled graph.
struct Plot<'a> {
    /// What is being measured, and the scale if it is not a percentage.
    heading: &'a str,
    /// The newest value, in words.
    reading: &'a str,
    samples: &'a [Option<f64>],
    /// The value a full-height bar stands for.
    max: f64,
    colour: &'a str,
}

/// A heading with the current reading, then the plot underneath it.
fn plot(spec: &Plot<'_>, cols: usize, rows: usize, pal: &PaletteView) -> Vec<String> {
    let Plot {
        heading,
        reading,
        samples,
        max,
        colour,
    } = *spec;
    let mut out = Vec::with_capacity(rows);
    let said = if reading == NOT_MEASURED {
        pal.muted()
    } else {
        colour
    };
    out.push(format!(
        "{}{heading}{} {said}{reading}{}",
        pal.muted(),
        pal.reset,
        pal.reset
    ));
    let plot_rows = rows.saturating_sub(1);
    if plot_rows == 0 {
        return out;
    }
    if samples.is_empty() {
        // Rule: an empty state says why, and does not look like data.
        out.push(format!(
            "{}(waiting for the first sample){}",
            pal.muted(),
            pal.reset
        ));
        return out;
    }
    for line in braille_rows(samples, max, cols, plot_rows) {
        out.push(format!("{colour}{line}{}", pal.reset));
    }
    out
}

/// The whole graph view for one panel.
///
/// The first line is a placeholder. Row 0 of every pane is the banner, composed
/// in `ui::draw` from the host name and the scroll badge and written over
/// whatever the renderer put there -- which is why the CPU heading vanished the
/// first time round. Every other renderer emits a throwaway first line for the
/// same reason; this one now says so out loud.
#[must_use]
pub fn render_graphs(
    history: &History,
    cols: usize,
    rows: usize,
    pal: &PaletteView,
    zoom: u8,
    now: SystemTime,
) -> Vec<String> {
    let mut out = vec![String::new()];
    if history.is_empty() {
        out.push(format!(
            "{}\u{2192} Graphs: no samples yet -- the first arrives with the next refresh{}",
            pal.meter_mid(),
            pal.reset
        ));
        return out;
    }
    let body = rows.saturating_sub(1);
    if body == 0 {
        return out;
    }

    let window = cols * DOT_COLS * zoom.max(1) as usize;
    let columns = history.columns(window, now);
    let cpu = figures(&columns, |s| s.cpu);
    let mem = figures(&columns, |s| s.mem);
    let rx = figures(&columns, |s| s.rx);
    let tx = figures(&columns, |s| s.tx);

    // Four plots: CPU, memory, and each direction of the link on its own. One
    // combined line could not say which way the traffic was going, which is the
    // first thing anyone wants to know about a busy host.
    let each = body / 4;
    let mhz = columns.last().copied().flatten().and_then(|s| s.mhz);
    let mut cpu_reading = format!("{} {}", pct(latest(&cpu)), clock(mhz));
    // A part-empty graph says how much past it has: the blank on the left is
    // "not watched yet", not a gap.
    if columns.len() < window {
        cpu_reading.push_str(", ");
        let taken = columns.iter().flatten().count();
        cpu_reading.push_str(&crate::fmt::counted(taken, "sample"));
    }
    if each < 2 {
        // No room for four. One graph drawn properly beats four headings with
        // nothing under them.
        return with_head(
            out,
            plot(&cpu_plot(&cpu, &cpu_reading, pal), cols, body, pal),
        );
    }
    // The remainder goes to CPU, which is the one people look at.
    let cpu_rows = body - each * 3;

    // One scale for both directions, so a link where transmit dwarfs receive
    // reads as exactly that rather than as two equally busy graphs.
    let net_peak = rx.iter().chain(&tx).flatten().copied().fold(0.0, f64::max);

    let mut lines = plot(&cpu_plot(&cpu, &cpu_reading, pal), cols, cpu_rows, pal);
    let mem_reading = pct(latest(&mem));
    lines.extend(plot(
        &Plot {
            heading: "MEM",
            reading: &mem_reading,
            samples: &mem,
            max: 100.0,
            colour: colour_of(latest(&mem), pal),
        },
        cols,
        each,
        pal,
    ));
    // The heading names the scale, because an autoscaled graph with no number
    // on it is a shape that could mean a kilobyte or a gigabit. Both directions
    // name the same scale, which is what makes them comparable by eye.
    let scale = format!("peak {}", rate(Some(net_peak)));
    let down_reading = rate(latest(&rx));
    lines.extend(plot(
        &Plot {
            heading: &format!("NET \u{2193} down, {scale}"),
            reading: &down_reading,
            samples: &rx,
            max: net_peak,
            colour: pal.primary(),
        },
        cols,
        each,
        pal,
    ));
    let up_reading = rate(latest(&tx));
    lines.extend(plot(
        &Plot {
            heading: &format!("NET \u{2191} up, {scale}"),
            reading: &up_reading,
            samples: &tx,
            max: net_peak,
            colour: pal.secondary(),
        },
        cols,
        each,
        pal,
    ));
    with_head(out, lines)
}

/// `H` view: last 30 m breach sparkline.
///
/// Reuses `History` and per-metric thresholds, not new agent fields. Each
/// sample becomes 100 (breaching) or 0 (healthy) against `alert_cpu/mem/disk`
/// and `vault_locked`; the graph is the 30 m history of "is this host
/// unhealthy". Right-aligned at `now`. A column with no figure in it was not
/// judged: it is empty, and is not in the count either.
#[must_use]
pub fn render_alerts(
    history: &History,
    cols: usize,
    rows: usize,
    pal: &PaletteView,
    cfg: AlertConfig,
    now: SystemTime,
) -> Vec<String> {
    let mut out = vec![String::new()];
    if history.is_empty() {
        out.push(format!(
            "{}\u{2192} Alerts: no samples yet -- waiting for first Monitor packet{}",
            pal.muted(),
            pal.reset
        ));
        return out;
    }
    let body = rows.saturating_sub(1);
    if body == 0 {
        return out;
    }

    let cpu_alert = f64::from(cfg.cpu.unwrap_or(80));
    let mem_alert = f64::from(cfg.mem.unwrap_or(85));
    let disk_alert = f64::from(cfg.disk.unwrap_or(90));
    let columns = history.columns(ALERT_HISTORY_WINDOW_COLUMNS, now);
    let samples = figures(&columns, |s| {
        let judged = [(s.cpu, cpu_alert), (s.mem, mem_alert), (s.disk, disk_alert)];
        let measured = judged.iter().any(|(value, _)| value.is_some());
        let over = |(value, alert): &(Option<f64>, f64)| value.is_some_and(|v| v >= *alert);
        let breaching = cfg.vault_locked || judged.iter().any(over);
        measured.then_some(if breaching { 100.0 } else { 0.0 })
    });
    let n = samples.iter().flatten().count();
    let breaching_count = samples.iter().flatten().filter(|v| **v > 0.0).count();
    let newest = latest(&samples);
    let breaching_now = cfg.vault_locked || newest.is_some_and(|v| v > 0.0);
    let reading = if breaching_now {
        format!("breaching {breaching_count}/{n}")
    } else if newest.is_none() {
        format!("{NOT_MEASURED} {breaching_count}/{n} breaching")
    } else {
        format!("ok {breaching_count}/{n} breaching")
    };
    let colour = if breaching_now {
        pal.meter_high()
    } else if newest.is_none() {
        pal.muted()
    } else {
        pal.meter_low()
    };
    out.extend(plot(
        &Plot {
            heading: "ALERTS 30m",
            reading: &reading,
            samples: &samples,
            max: 100.0,
            colour,
        },
        cols,
        body,
        pal,
    ));
    out
}

/// The CPU plot, named once because both layouts draw it.
///
/// `reading` is owned by the caller: this is on the redraw path, so building a
/// `String` here and handing out a reference to it means either a lifetime the
/// caller cannot satisfy or a leak on every refresh tick.
fn cpu_plot<'a>(samples: &'a [Option<f64>], reading: &'a str, pal: &'a PaletteView) -> Plot<'a> {
    Plot {
        heading: "CPU",
        reading,
        samples,
        max: 100.0,
        colour: colour_of(latest(samples), pal),
    }
}

fn with_head(mut head: Vec<String>, body: Vec<String>) -> Vec<String> {
    head.extend(body);
    head
}

/// One figure of each column. A gap, and a figure not taken, are both `None`.
fn figures(
    columns: &[Option<Sample>],
    figure: impl Fn(&Sample) -> Option<f64>,
) -> Vec<Option<f64>> {
    let of = |column: &Option<Sample>| column.as_ref().and_then(&figure);
    columns.iter().map(of).collect()
}

/// The figure now: the newest column's, and none while there is a gap.
fn latest(samples: &[Option<f64>]) -> Option<f64> {
    samples.last().copied().flatten()
}

fn pct(value: Option<f64>) -> String {
    value.map_or_else(|| NOT_MEASURED.to_string(), |v| format!("{v:.0}%"))
}

/// The colour of a percent's graph, by its newest reading. With none the past
/// it still draws is not graded.
fn colour_of(value: Option<f64>, pal: &PaletteView) -> &str {
    value.map_or_else(|| pal.muted(), |v| pal.cpu_bar(v))
}

/// The current core clock, or a dash.
///
/// A dash rather than a zero or an omission: Apple Silicon publishes no
/// current-frequency reading at all, and "not measured" and "idling at nothing"
/// must not look the same.
fn clock(mhz: Option<f64>) -> String {
    let Some(mhz) = mhz else {
        return "-- MHz".to_string();
    };
    if mhz >= GHZ_IN_MHZ {
        format!("{:.2} GHz", mhz / GHZ_IN_MHZ)
    } else {
        format!("{mhz:.0} MHz")
    }
}

fn rate(bytes_per_sec: Option<f64>) -> String {
    bytes_per_sec.map_or_else(
        || NOT_MEASURED.to_string(),
        |rate| format!("{}/s", multitop_agent::fmt::fmt_rate(rate)),
    )
}
