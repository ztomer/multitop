use crate::app::App;
use crate::refit::refit_line;

fn pane_window(
    total: usize,
    height: usize,
    pinned: usize,
    scroll_offset: usize,
) -> (usize, usize, usize, usize) {
    let pinned = pinned
        .min(total)
        .min((height / 2).max(1))
        .min(height.saturating_sub(1));
    let body_budget = height.saturating_sub(pinned.max(1));
    if pinned > 0 && total > pinned {
        let body_len = total - pinned;
        let max_offset = body_len.saturating_sub(body_budget);
        let eff = scroll_offset.min(max_offset);
        let end = body_len.saturating_sub(eff);
        let start = end.saturating_sub(body_budget);
        (pinned, pinned + start, pinned + end, eff)
    } else {
        let max_offset = total.saturating_sub(height);
        let eff = scroll_offset.min(max_offset);
        let end = total.saturating_sub(eff);
        let start = end.saturating_sub(height);
        // `eff`, not 0. This branch scrolls the window by `eff` and used to
        // report no scroll at all -- and `draw` writes the reported value back
        // as the pane's offset, so the frame that scrolled also reset itself.
        // Reachable only with no pinned block, which today means a one-row pane,
        // where the one row is the banner and nothing was visibly wrong. It is
        // still one quantity computed and a different one returned, in the
        // function this round has now changed twice.
        (0, start, end, eff)
    }
}

/// Show the tail when there is more content than room, optionally pinning
/// the header (line 0) so the server name stays visible. Supports scrolling via `scroll_offset`.
///
/// Returns the rows to draw and **how far back the view is scrolled**, for the
/// caller to render as a badge.
///
/// # Row 0 has one owner
///
/// This used to compose the scroll badge onto `out[0]` itself. `draw` then
/// overwrote `lines[0]` with the host banner, unconditionally, on every frame --
/// so the badge was built and destroyed within one frame and the scroll-position
/// indicator has never once been on screen. Two pieces of code believed they
/// owned that row and the later one silently won.
///
/// Handing the offset back as a value, rather than as text already baked into a
/// row somebody else is about to overwrite, is what makes that unrepresentable.
#[must_use]
pub fn visible(
    lines: &[String],
    height: usize,
    pinned: usize,
    target_cols: usize,
    scroll_offset: usize,
) -> (Vec<String>, usize) {
    if height == 0 || lines.is_empty() {
        return (Vec::new(), 0);
    }
    let total = lines.len();
    let (pinned, start, end, badge) = pane_window(total, height, pinned, scroll_offset);
    let mut out = Vec::with_capacity(height.min(total));
    if pinned > 0 {
        out.extend_from_slice(&lines[..pinned]);
    }
    out.extend_from_slice(&lines[start..end]);
    if !out.is_empty() && target_cols > 0 {
        for line in &mut out {
            *line = refit_line(line, target_cols);
        }
    }
    (out, badge)
}

/// Window a pinned header over a `RingLines` body and a trailing block, like
/// `visible` for the Upgrade pane.
///
/// The pane is composed at draw time from the ring rather than mirrored into
/// `view`, so this is the one path that must not materialise the whole log to
/// show it: the window takes at most `height` lines from any source, and the
/// ring's slots are borrowed, not cloned. The windowing rule itself is
/// `pane_window`, shared with `visible`.
///
/// `tail` is the pane's notices, already wrapped. The whole header is pinned.
#[must_use]
pub fn visible_upgrade(
    header: &[String],
    body: &crate::panel::RingLines,
    tail: &[String],
    height: usize,
    target_cols: usize,
    scroll_offset: usize,
) -> (Vec<String>, usize) {
    if height == 0 {
        return (Vec::new(), 0);
    }
    let total = header.len() + body.len() + tail.len();
    if total == 0 {
        return (Vec::new(), 0);
    }
    let (pinned, start, end, badge) = pane_window(total, height, header.len(), scroll_offset);
    // `height` is the caller's; a caller asking for a height larger than the
    // content must not make this reserve it.
    let mut out = Vec::with_capacity(height.min(total));
    if pinned > 0 {
        out.extend_from_slice(&header[..pinned]);
    }
    // The window may straddle any of the three boundaries (a header taller than
    // the pinned clamp scrolls into the body; the body's tail runs into the
    // notices). Take whatever part of it falls in each source.
    let header_end = header.len();
    let body_end = header_end + body.len();
    let h_hi = end.min(header_end);
    if start < h_hi {
        out.extend_from_slice(&header[start..h_hi]);
    }
    let b_lo = start.max(header_end).min(body_end);
    let b_hi = end.min(body_end);
    if b_hi > b_lo {
        out.extend(body.slice(b_lo - header_end, b_hi - b_lo).cloned());
    }
    let t_lo = start.max(body_end);
    if end > t_lo {
        out.extend_from_slice(&tail[t_lo - body_end..end - body_end]);
    }
    if !out.is_empty() && target_cols > 0 {
        for line in &mut out {
            *line = refit_line(line, target_cols);
        }
    }
    (out, badge)
}

/// Rows an ordinary pane pins: row 0, which the host banner owns.
///
/// This was `Panel::pinned_lines`, a field stamped on every view switch. It was
/// 1 at every site that read it -- the only writes that set anything else were
/// made on the way *into* the Upgrade view, which is the one pane that does not
/// read the field, because `visible_upgrade` is given the header it just built
/// and measures that. A stored copy of a number the renderer recomputes anyway,
/// with a doc comment claiming it was what pinned the header. Deleted, and the
/// constant says what the rule actually is.
const ORDINARY_PINNED: usize = 1;

/// The lines one panel's pane shows, windowed to `height` and fitted to
/// `target_cols`, plus the scroll-badge offset.
///
/// **The single entry point to "what is in that pane".** There are two pane
/// sources -- `view` for the ordinary modes, and the status header composed
/// over the `last_upgrade` ring for the Upgrade pane -- and which one applies
/// is decided here and nowhere else. `draw` calls it, and so does every test
/// that wants the text a user would see; a test reading `panel.view` directly
/// is reading a buffer the Upgrade pane does not draw.
#[must_use]
pub fn pane_lines(
    app: &App,
    panel: usize,
    height: usize,
    target_cols: usize,
    scroll_offset: usize,
) -> (Vec<String>, usize) {
    let Some(p) = app.panels.get(panel) else {
        return (Vec::new(), 0);
    };
    // The run's pinned status line -- apt's progress bar -- takes the bottom
    // row and keeps it however the log scrolls, as it does on a terminal: the
    // tool drew it outside the scroll region precisely so it would stay put.
    // Keyed by the run that drew it; a stale key is not drawn.
    let status = if p.mode == crate::app::Mode::Upgrade {
        p.upgrade_status
            .as_ref()
            .filter(|(g, _)| *g == p.upgrade_gen)
    } else {
        p.view_status.as_ref().filter(|(g, _)| *g == p.gen)
    }
    .map(|(_, s)| s);
    match status {
        Some(status) if height > 1 => {
            // Padded so the status sits on the bottom row even under a short
            // log. Callers that want "everything" pass `usize::MAX`; no
            // terminal is taller than `u16::MAX` rows, so that is the most
            // padding that can ever be drawn.
            let body = height.min(usize::from(u16::MAX)) - 1;
            let (mut lines, badge) = pane_body(app, p, panel, body, target_cols, scroll_offset);
            lines.resize(body, String::new());
            lines.push(if target_cols > 0 {
                refit_line(status, target_cols)
            } else {
                status.clone()
            });
            (lines, badge)
        }
        _ => pane_body(app, p, panel, height, target_cols, scroll_offset),
    }
}

/// The pane's scrolling part: `pane_lines` without the pinned status row.
fn pane_body(
    app: &App,
    p: &crate::panel::Panel,
    panel: usize,
    height: usize,
    target_cols: usize,
    scroll_offset: usize,
) -> (Vec<String>, usize) {
    // At the pane's end, whatever the view, and made here: only a frame knows
    // the pane's width and height.
    let notices = super::notices::pane_rows(app, panel, height, target_cols);
    if p.mode == crate::app::Mode::Upgrade {
        let header = app.upgrade_pane_header(panel);
        visible_upgrade(
            &header,
            &p.last_upgrade,
            &notices,
            height,
            target_cols,
            scroll_offset,
        )
    } else if p.view_kind == crate::panel::Body::Prose && target_cols > 0 {
        // App prose -- a reason, a status -- wraps to the pane rather than
        // losing its end at the right edge (MON.PANELERRWRAP). Row 0 is the
        // banner's and is kept as it is.
        let mut view = p.view.iter();
        let mut body: Vec<String> = view.next().cloned().into_iter().collect();
        body.extend(view.flat_map(|line| crate::prose::wrap_styled(line, target_cols)));
        body.extend(notices);
        visible(&body, height, ORDINARY_PINNED, target_cols, scroll_offset)
    } else if notices.is_empty() {
        visible(&p.view, height, ORDINARY_PINNED, target_cols, scroll_offset)
    } else {
        // The clone is paid only when a notice exists, which is rare.
        let body = [p.view.as_slice(), &notices].concat();
        visible(&body, height, ORDINARY_PINNED, target_cols, scroll_offset)
    }
}
