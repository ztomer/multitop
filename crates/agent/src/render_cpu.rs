//! The processor's rows of a frame: its cores, its load and its temperature.

use std::fmt::Write as _;

use crate::color::strip_ansi;
use crate::fmt::{core_bar, make_bar, NOT_MEASURED};
use crate::palette_view::PaletteView;
use crate::render::{not_measured_row, Snapshot, TempUnit};
use crate::render_layout::{Chrome, CoreGrid};

/// A temperature with the space before it, or nothing for one that was not
/// measured.
fn temperature(temp: Option<f64>, unit: TempUnit, pal: &PaletteView) -> String {
    let Some(c) = temp else {
        return String::new();
    };
    let tc = if c >= crate::consts::CORE_TEMP_HIGH_C {
        pal.meter_high()
    } else if c >= crate::consts::CORE_TEMP_WARM_C {
        pal.meter_mid()
    } else {
        pal.meter_low()
    };
    match unit {
        TempUnit::F => format!(" {}{:.0}°F{}", tc, c.mul_add(1.8, 32.0), pal.reset),
        TempUnit::C => format!(" {}{:.0}°C{}", tc, c, pal.reset),
    }
}

fn push_core_rows(
    out: &mut Vec<String>,
    cores: &[(usize, Option<f64>, Option<f64>)],
    unit: TempUnit,
    cols: usize,
    bar_len: usize,
    pal: &PaletteView,
) {
    const LABEL_W: usize = " CPU ".len();
    let max_idx = cores.iter().map(|(i, _, _)| *i).max().unwrap_or(0);
    let has_temps = cores.iter().any(|(_, _, t)| t.is_some());
    let grid = CoreGrid::new(max_idx, cores.len(), cols, bar_len, has_temps);

    let segs: Vec<String> = cores
        .iter()
        .map(|&(idx, cp, temp)| {
            let temp_str = temperature(temp, unit, pal);
            // No bar for a core that was not measured: an empty one is a reading.
            let bar = match cp {
                _ if !grid.show_bars => String::new(),
                Some(cp) => core_bar(cp, grid.bar_len, pal),
                None => " ".repeat(grid.bar_len),
            };
            let pct = cp.map_or_else(
                || format!("{}{NOT_MEASURED:>4}{}", pal.muted(), pal.reset),
                |cp| format!("{cp:3.0}%"),
            );
            format!("{idx:>w$}:{bar}{pct}{temp_str}", w = grid.idx_w)
        })
        .collect();

    let mut i = 0;
    while i < cores.len() {
        let mut row = if i == 0 {
            format!(" {}{}CPU{} ", pal.primary(), pal.bold, pal.reset)
        } else {
            " ".repeat(LABEL_W)
        };
        for seg in &segs[i..(i + grid.num_cols).min(cores.len())] {
            // Pad by the raw length so the *visible* width lands on cell_w.
            let overhead = seg.chars().count() - strip_ansi(seg).chars().count();
            let _ = write!(row, "{:<pad$}", seg, pad = grid.cell_w + overhead);
        }
        out.push(row.trim_end().to_string());
        i += grid.num_cols;
    }
}

/// The processor: a grid of its cores where the pane has room for one, or one
/// row for them all.
pub(crate) fn push_cpu_rows(
    out: &mut Vec<String>,
    snap: &Snapshot,
    chrome: &Chrome,
    bar_len: usize,
    pal: &PaletteView,
) {
    let temp = temperature(snap.cpu_temp, snap.temp_unit, pal);
    if chrome.num_cores >= 2 {
        push_core_rows(out, &snap.cores, snap.temp_unit, chrome.cols, bar_len, pal);
        // The grid has a place for each core and none for them all.
        if chrome.temp {
            out.push(format!(
                " {}{}TMP{}{temp}",
                pal.primary(),
                pal.bold,
                pal.reset
            ));
        }
    } else if let Some(pct) = snap.cpu_pct {
        let bc = pal.cpu_bar(pct);
        out.push(format!(
            " {}{}CPU{} {} {}{:.0}%{}{temp}",
            pal.primary(),
            pal.bold,
            pal.reset,
            make_bar(pct, bar_len, bc, pal.reset),
            bc,
            pct,
            pal.reset,
        ));
    } else {
        let row = not_measured_row("CPU", pal.primary(), pal);
        out.push(format!("{row}{temp}"));
    }
}
