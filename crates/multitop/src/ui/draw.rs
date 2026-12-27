use crate::ansi;
use crate::app::{App, Overlay};
use crate::modals::Waiting;
use crate::ui::keybar::{badge_span, is_keys, keybar_content};
use crate::ui::layout::{regions, SIDE_MARGIN};
use crate::ui::notices;
use crate::ui::windowing::pane_lines;
use multitop_agent::palette_view::PaletteView;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Padding, Paragraph};
use ratatui::Frame;

/// The filter hides every host: say so, and the way back.
fn draw_no_matches(f: &mut Frame, app: &App, theme: &PaletteView, body: Rect) {
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("  No host matches \"{}\".", app.filter_query),
            Style::default().fg(crate::ui::ink(theme.page.warn)),
        )),
        Line::from(Span::styled(
            format!("  {} configured; Esc clears the filter.", app.panels.len()),
            Style::default().fg(crate::ui::ink(theme.page.muted)),
        )),
    ];
    f.render_widget(Paragraph::new(lines), body);
}

/// Whatever modal is on top of everything else, if any.
///
/// Split out because Server Settings needs it too. It used to be reachable only
/// from the main view, so saving a password there had to *close* the panel to
/// show the vault-creation prompt -- the user pressed Enter on a row and landed
/// back on the stats screen.
///
/// Answers whether there is one: it may cover a notice, which is then not read.
fn draw_modals(f: &mut Frame, app: &mut App) -> bool {
    match app.overlay {
        Overlay::Help { .. } => {
            crate::modals::draw_help(f, &app.current_theme());
            return true;
        }
        Overlay::CommandPalette => {
            crate::modals::draw_command_palette(f, app);
            return true;
        }
        Overlay::Notices { top } => {
            let (read, top) = notices::draw_list(f, app, top);
            app.notices.mark_read(&read);
            app.overlay = Overlay::Notices { top };
            return true;
        }
        Overlay::None => {}
    }
    let waiting = if app.vault_create_in_flight() {
        Some(Waiting::Creating)
    } else if app.vault_verifying() {
        Some(Waiting::Verifying)
    } else if app.vault_awaiting_biometric() {
        Some(Waiting::Biometric)
    } else {
        None
    };
    if let Some(waiting) = waiting {
        crate::modals::draw_vault_awaiting_biometric(f, waiting, &app.current_theme());
    } else if app.show_vault_password_prompt() || app.vault_creating() {
        crate::modals::draw_vault_password_prompt(f, app);
    } else {
        return false;
    }
    true
}

/// Draw one frame.
///
/// Takes `&mut App` for one reason: the scroll offset is bounded here and
/// nowhere else. `App::scroll_up` cannot know a pane's height *or* its composed
/// length, and its own clamp -- `pane_len - 1` -- was wrong in both directions:
/// looser than the real limit by the height of the pane, so scrolling to the top
/// stored an offset far past anything the view could use and the next dozen
/// presses the other way moved nothing; and tighter than it by every wrapped
/// notice, so `Home` stopped short of the very lines a notice is written to
/// deliver. That clamp is gone. The effective offset computed for the frame is
/// written back, so what is stored is always what is shown.
pub fn draw(f: &mut Frame, app: &mut App) {
    if app.password_manager.is_some() {
        let read = crate::config_ui::draw(f, app);
        if !draw_modals(f, app) {
            app.notices.mark_read(&read);
        }
        return;
    }
    // Filtering hides panels rather than dimming them: the point of narrowing to
    // one host is to give that host the whole screen. `shown` maps a layout slot
    // back to the real panel index -- everything downstream (sparklines, the
    // selected panel, task generations) is keyed by the real index, and mixing
    // the two up is how a panel ends up wearing another host's data.
    let shown = app.filtered_indices();
    let theme = app.current_theme();
    let theme = &*theme;
    let area = f.area();
    // What is about the app goes under the panels, once, on the bar's own fill.
    let strip = notices::strip(app, area.as_size());
    let taken = u16::try_from(strip.len()).unwrap_or(area.height);
    let above = Rect {
        height: area.height.saturating_sub(taken),
        ..area
    };
    let (panel_areas, keybar) = regions(above, shown.len());
    if shown.is_empty() {
        draw_no_matches(
            f,
            app,
            theme,
            Rect {
                height: above.height.saturating_sub(keybar.height),
                ..area
            },
        );
    }

    // Collected rather than written in the loop, which holds `app` immutably.
    let mut effective_offsets: Vec<(usize, usize)> = Vec::with_capacity(shown.len());
    for (&idx, area) in shown.iter().zip(&panel_areas) {
        let panel = &app.panels[idx];
        let inner = Rect {
            x: area.x + SIDE_MARGIN,
            y: area.y,
            width: area.width.saturating_sub(SIDE_MARGIN * 2),
            height: area.height,
        };
        if inner.width == 0 || inner.height == 0 {
            continue;
        }
        let (mut lines, badge_offset) = pane_lines(
            app,
            idx,
            inner.height as usize,
            inner.width as usize,
            panel.scroll_offset,
        );
        effective_offsets.push((idx, badge_offset));
        if let Some(first) = lines.first_mut() {
            *first = banner_row(app, panel, theme, inner.width, badge_offset);
        }
        f.render_widget(Paragraph::new(ansi::to_text(&lines)), inner);
    }
    // What is stored becomes what was shown. Without this the offset kept
    // whatever `App::scroll_up` allowed, which is the pane's height further
    // back than the view can go, and every press in the other direction was
    // spent walking back through that gap with nothing moving on screen.
    for (idx, offset) in effective_offsets {
        if let Some(p) = app.panels.get_mut(idx) {
            p.scroll_offset = offset;
        }
    }
    draw_bar(f, app, theme, strip, keybar);
    draw_modals(f, app);
}

/// The app's notices and, under them, the keys.
fn draw_bar(f: &mut Frame, app: &App, theme: &PaletteView, strip: Vec<notices::Row>, keybar: Rect) {
    let fill = Style::default().bg(crate::ui::ink(theme.bar.bg));
    let rows = Rect {
        height: u16::try_from(strip.len()).unwrap_or(0),
        ..keybar
    };
    let keys = Rect {
        y: keybar.y + rows.height,
        ..keybar
    };
    let active_mode = app
        .panels
        .get(app.selected_panel)
        .or_else(|| app.panels.first())
        .map_or(crate::app::Mode::Monitor, |p| p.mode);
    // A screen too low for the strip gives the count the keys' row, unless that
    // row asks or answers something.
    let count = if strip.is_empty() && is_keys(app) {
        notices::count_row(app, f.area().as_size())
    } else {
        None
    };
    let line = count.map_or_else(
        || keybar_content(app, theme, keys.width, active_mode),
        |row| row.line(&theme.bar),
    );
    let inset = Block::default().padding(Padding::horizontal(SIDE_MARGIN));
    let strip: Vec<Line> = strip.into_iter().map(|row| row.line(&theme.bar)).collect();
    f.render_widget(Paragraph::new(strip).block(inset).style(fill), rows);
    f.render_widget(Paragraph::new(line).style(fill), keys);
}

/// Row 0 of a pane, composed once from everything that belongs on it: the
/// banner (user@host fitted to the width, tinted when an alert is breaching)
/// and the scroll badge.
fn banner_row(
    app: &App,
    panel: &crate::panel::Panel,
    theme: &PaletteView,
    width: u16,
    badge_offset: usize,
) -> String {
    let host_name = panel
        .last_monitor
        .as_ref()
        .and_then(|p| match p {
            multitop_agent::proto::Payload::Monitor(snap) => Some(snap.host.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panel.server.host.clone());

    // Row 0 is composed here, once, from everything that belongs on it:
    // the banner and the scroll badge. `visible` used to write the badge
    // here too and lose.
    let badge = if badge_offset > 0 {
        format!(" [\u{2191} -{badge_offset} lines] ")
    } else {
        String::new()
    };
    let badge_w = badge.chars().count();
    let total_w = usize::from(width).saturating_sub(badge_w);
    // Plain ASCII, fitted to the room there is. This was mapped into
    // fullwidth codepoints, which doubled the cell cost and clipped the
    // digits -- the only part that differs between hosts -- off the
    // right, and drew the one label that must never be wrong in a
    // fallback CJK font.
    // The fitter reports the cells it drew. Measuring the returned
    // string here would be a second width calculation beside the one
    // that produced it, and the two disagree by a factor of two the
    // moment the style changes -- which is how the rule either side of
    // the name ends up computed against a width the name does not have.
    let (server_target, disp_w) = crate::layout::fit_banner_styled(
        &panel.server.user,
        &host_name,
        total_w.saturating_sub(2),
        app.banner_style,
    );
    let space_needed = disp_w + 2;

    // Alerts as panels -- tint the banner amber -> red when breaching.
    let alert_color = panel.last_monitor.as_ref().and_then(|p| match p {
        multitop_agent::proto::Payload::Monitor(snap) => alert_tint(app, snap),
        _ => None,
    });

    if total_w >= space_needed {
        let rem = total_w - space_needed;
        let left_rule_len = rem / 2;
        let right_rule_len = rem - left_rule_len;

        let fw = &server_target;
        let (name_open, name_close) = header_name_color(alert_color, theme);

        // A space either side of the name. `space_needed` has always
        // budgeted two and only one was emitted, so the rule was a
        // character longer on the left than the right -- invisible while
        // the name was a wall of fullwidth glyphs, obvious once it is
        // ordinary text.
        return format!(
            "{}{}{} {}{}{} {}{}{}{}",
            theme.secondary(),
            "\u{2500}".repeat(left_rule_len),
            theme.reset,
            name_open,
            fw,
            name_close,
            theme.secondary(),
            "\u{2500}".repeat(right_rule_len),
            theme.reset,
            badge_span(&badge, theme),
        );
    }
    // Not `center_header`: that is the agent's own helper and maps
    // the name into fullwidth glyphs, which is the defect this
    // branch also had.
    let (name_open2, name_close2) = header_name_color(alert_color, theme);
    format!(
        "{}{}{}{}{}",
        name_open2,
        server_target,
        name_close2,
        theme.reset,
        badge_span(&badge, theme)
    )
}

/// Amber, red, or nothing: the banner tint for a host whose health has fallen
/// below the alert thresholds.
/// How loudly a host's banner speaks: which palette role tints its name.
///
/// An enum, not a `Color`. This was `Option<Color>` holding `Color::Red` and
/// `Color::Yellow` as MARKERS that `header_name_color` matched back into the
/// palette's own roles -- terminal colours standing in for a severity, a
/// shape the named-colour gate cannot tell from one that is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlertTint {
    Breach,
    Warning,
}

fn alert_tint(app: &App, snap: &multitop_agent::render::Snapshot) -> Option<AlertTint> {
    let cfg = crate::config::Config {
        servers: vec![],
        theme: None,
        upgrade_history_lines: 5000,
        history_lines_raised_from: None,
        banner_style: crate::layout::BannerStyle::default(),
        plaintext_passwords: vec![],
        alert_cpu: app.alert_cpu,
        alert_mem: app.alert_mem,
        alert_disk: app.alert_disk,
        alerts: app.alert_targets.clone(),
    };
    let vault_locked =
        app.vault.is_some() && matches!(app.vault_state, crate::app::VaultState::Locked);
    let h = crate::health::health_with_vault(snap, &cfg, vault_locked)?;
    if h < crate::health::HEALTH_RED_BELOW {
        Some(AlertTint::Breach)
    } else if h < crate::health::HEALTH_YELLOW_BELOW {
        Some(AlertTint::Warning)
    } else {
        None
    }
}

fn header_name_color(alert_color: Option<AlertTint>, theme: &PaletteView) -> (String, String) {
    // The alert tint takes the palette's OWN alert colour, not a literal.
    //
    // These two were hard-coded, which is invisible on a dark terminal — the
    // literals ARE the theme's values — and invisible to the light-terminal work
    // for the same reason: a hard-coded escape does not go through the view, so
    // the adaptation never sees it. A capture of the real app on a white
    // terminal is what found it, measuring the rendered pixels: the alert red
    // came out at rgb(255,85,85), 3.14:1, the only one of eight rendered
    // colours under the bar. Every other one was adapted and cleared it.
    //
    // The two branches map to the roles the alert means: a breached alert is
    // `meter_high`, a warning is `meter_mid`.
    match alert_color {
        Some(AlertTint::Breach) => (
            format!("{}{}", theme.meter_high(), theme.bold),
            theme.reset.to_string(),
        ),
        Some(AlertTint::Warning) => (
            format!("{}{}", theme.meter_mid(), theme.bold),
            theme.reset.to_string(),
        ),
        _ => (
            format!("{}{}", theme.primary(), theme.bold),
            theme.reset.to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{header_name_color, AlertTint};
    use multitop_agent::palette_view::PaletteView;

    /// A breached alert names the host in the palette's own high colour, a
    /// warning in its mid colour, and no alert in the primary one: three
    /// different openings, each from the theme, never a literal.
    #[test]
    fn the_host_name_takes_the_alerts_role_from_the_palette() {
        let pal = PaletteView::for_theme(&multitop_agent::color::KARE);
        let breach = header_name_color(Some(AlertTint::Breach), &pal).0;
        let warning = header_name_color(Some(AlertTint::Warning), &pal).0;
        let calm = header_name_color(None, &pal).0;
        assert!(breach.starts_with(pal.meter_high()), "{breach:?}");
        assert!(warning.starts_with(pal.meter_mid()), "{warning:?}");
        assert!(calm.starts_with(pal.primary()), "{calm:?}");
        assert!(
            breach != warning && warning != calm,
            "{breach:?} {warning:?} {calm:?}"
        );
    }
}
