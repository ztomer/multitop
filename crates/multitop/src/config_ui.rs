//! Rendering for the full-screen configuration panel.

use crate::layout::wrap_words;
use crate::notices::About;
use crate::passwords::PasswordEdit;
use crate::ui::ink;
use crate::ui::notices::fit;
use multitop_agent::chrome::Chrome;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::app::App;

/// Cells that never shrink: the credential state, and the port.
///
/// The state is the whole reason this screen exists, and a port is five digits
/// or it is wrong.
const STATE_W: usize = 8; // "\u{2713} Stored"
const PORT_W: usize = 5;
/// The marker column plus one space between each of the five cells.
const GAPS: usize = 6;

/// Cut a cell's text to the width its column has.
///
/// `{:<26}` pads but never truncates, so a longer upgrade command simply pushed
/// the Password column off to the right and the row stopped lining up with the
/// header above it. Counted in characters, and the last one becomes an ellipsis
/// so a clipped value cannot be mistaken for the whole of a short one.
fn clip(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let kept: String = text.chars().take(width.saturating_sub(1)).collect();
    format!("{kept}\u{2026}")
}

/// Nothing is drawn when configuration is not open (no manager).
///
/// Answers the places of the notices that are drawn to their end.
pub fn draw(f: &mut Frame, app: &App) -> Vec<usize> {
    let Some(manager) = app.password_manager.as_ref() else {
        return Vec::new();
    };
    // The panel paints the bar's fill, so it draws in the bar's chrome: every
    // ink adapted against that fill, never a named terminal colour.
    let theme = app.current_theme();
    let chrome = theme.bar;
    let accent = ink(chrome.accent);
    let muted = Style::default().fg(ink(chrome.muted));
    // The row used to be 75 fixed columns before the credential state, so at 80
    // the Password header read `Pas` and the rows read `✓ S`; at 40 the column
    // was gone. This is the one screen where the user deletes a host and edits
    // its stored password, and whether that host HAS one was the thing amputated
    // at the right margin. State must be visible where the decision is made.
    //
    // So: the state cell and the port never shrink, and Server / User / Upgrade
    // command share whatever the terminal actually gives. A short `user` hands
    // its surplus to a long command rather than hoarding it.
    let inner = usize::from(f.area().width.saturating_sub(2));
    let (host_w, user_w, cmd_w) = column_widths(app, inner);

    let mut table = vec![Line::from(Span::styled(
        format!(
            "  {:<host_w$} {:<user_w$} {:<PORT_W$} {:<cmd_w$} {}",
            clip("Server", host_w),
            clip("User", user_w),
            "Port",
            clip("Upgrade command", cmd_w),
            "Password"
        ),
        muted,
    ))];
    for (index, panel) in app.panels.iter().enumerate() {
        let marker = if index == manager.selected { ">" } else { " " };
        let user = if panel.server.user.is_empty() {
            "default"
        } else {
            &panel.server.user
        };
        let command = clip(panel.server.upgrade_cmd.as_deref().unwrap_or("-"), cmd_w);
        let style = if index == manager.selected {
            Style::default().fg(accent)
        } else {
            Style::default()
        };
        // Kare set only. These were a padlock and a white circle written as
        // unicode escapes, which is how they sat in a repo with a no-emoji
        // gate: the escape is plain ASCII in the source, so a character scan
        // saw nothing while the UI drew emoji.
        //
        // Two states, and they mean one thing each: this host has its own
        // sudo password, or it does not. There used to be a third, for a host
        // borrowing a shared password -- that shared password was a conflation
        // of the vault master password with a per-host sudo password, and it is
        // gone.
        let (state, state_color) = if panel.password_saved || panel.sudo_password.is_some() {
            ("\u{2713} Stored", ink(chrome.ok))
        } else {
            ("\u{b7} Unset", ink(chrome.muted))
        };
        table.push(Line::from(vec![
            Span::styled(
                format!(
                    "{marker} {:<host_w$} {:<user_w$} {:<PORT_W$} {:<cmd_w$} ",
                    clip(&panel.server.host, host_w),
                    clip(user, user_w),
                    panel.server.port,
                    command
                ),
                style,
            ),
            Span::styled(state, Style::default().fg(state_color)),
        ]));
    }

    let mut hints: Vec<Line> = Vec::new();
    let mut lines = vec![Line::from("")];
    let editing = manager.draft.is_some() || manager.editing();
    if let Some(draft) = &manager.draft {
        draft_lines(draft, &chrome, &mut lines);
    } else if let Some(stage) = &manager.edit {
        master_password_lines(stage, &manager.input, &chrome, &mut lines);
    } else {
        appearance_lines(app, &chrome, inner, &mut lines);
        hints = hint_lines(inner, &chrome);
    }

    let height = usize::from(f.area().height.saturating_sub(2));
    let (answers, read) = answer_lines(app, &chrome, inner, height, table.len() + lines.len());
    let room = height.saturating_sub(answers.len());
    let mut lines = above_answers(table, lines, manager.selected, editing, room);
    lines.extend(answers);
    // Whole hint rows, as many as there is height for. `Paragraph` would simply
    // stop drawing at the bottom edge, which looks identical to a hint that was
    // never there -- but decides *which* by accident of order rather than by
    // priority. `[Esc/Q] Return` is first in the list, so it is the last thing
    // to go.
    let rows_left = f
        .area()
        .height
        .saturating_sub(2)
        .saturating_sub(u16::try_from(lines.len()).unwrap_or(u16::MAX));
    if rows_left > 0 {
        lines.push(Line::from(""));
        lines.extend(hints.into_iter().take(usize::from(rows_left) - 1));
    }
    let block = Block::default()
        .title(" Settings ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ink(chrome.border)))
        // The base ink as well as the fill: rows drawn without a style of
        // their own take the bar's text colour, not the terminal's default.
        .style(Style::default().bg(ink(chrome.bg)).fg(ink(chrome.text)));
    f.render_widget(Paragraph::new(lines).block(block), f.area());
    read
}

/// What the screen asks, and what it has to say of what was done on it: the
/// app answering the last key. It goes above the hints, wrapped and never cut:
/// a delete confirmation that lost its `[Esc] cancel` at 40 columns is why.
///
/// `used` is how many rows the rest wants. The notices take what is left of the
/// height or half of it, whichever is more.
fn answer_lines(
    app: &App,
    chrome: &Chrome,
    inner: usize,
    height: usize,
    used: usize,
) -> (Vec<Line<'static>>, Vec<usize>) {
    let warn = Style::default().fg(ink(chrome.warn));
    let mut lines: Vec<Line> = crate::passwords::removal_question(app)
        .map_or_else(Vec::new, |question| wrap_words(&question, inner))
        .into_iter()
        .map(|row| Line::from(Span::styled(row, warn)))
        .collect();
    let ranked = app.notices.ranked(|n| n.about == About::Settings);
    let budget = height
        .saturating_sub(used + 1)
        .max(height / 2)
        .saturating_sub(lines.len());
    let shown = fit(&app.notices, &ranked, &[], (inner, budget), false);
    lines.extend(shown.rows.into_iter().map(|row| row.line(chrome)));
    if !lines.is_empty() {
        lines.insert(0, Line::from(""));
    }
    (lines, shown.places)
}

/// The table and what is under it, in `room` rows. When they do not fit, the
/// appearance goes first; then the table shows the rows around the selected one,
/// which is the one that the question or the editor is about.
fn above_answers(
    mut table: Vec<Line<'static>>,
    mut under: Vec<Line<'static>>,
    selected: usize,
    editing: bool,
    room: usize,
) -> Vec<Line<'static>> {
    if !editing && table.len() + under.len() > room {
        under.clear();
    }
    let hosts = room.saturating_sub(1 + under.len()).max(1);
    if table.len() > hosts + 1 {
        table.truncate((selected + 2).max(hosts + 1));
        table.drain(1..table.len() - hosts);
    }
    table.extend(under);
    table.truncate(room);
    table
}

/// The Server / User / Upgrade-command column widths: the state cell and
/// the port never shrink, and the three share whatever the terminal gives,
/// a short `user` handing its surplus to a long command.
fn column_widths(app: &App, inner: usize) -> (usize, usize, usize) {
    let rows: Vec<(String, String)> = app
        .panels
        .iter()
        .map(|p| {
            let user = if p.server.user.is_empty() {
                "default".to_string()
            } else {
                p.server.user.clone()
            };
            (p.server.host.clone(), user)
        })
        .collect();
    let want_host = rows
        .iter()
        .map(|(h, _)| h.chars().count())
        .max()
        .unwrap_or(6);
    let want_user = rows
        .iter()
        .map(|(_, u)| u.chars().count())
        .max()
        .unwrap_or(4);
    let want_cmd = app
        .panels
        .iter()
        .map(|p| {
            p.server
                .upgrade_cmd
                .as_deref()
                .unwrap_or("-")
                .chars()
                .count()
        })
        .max()
        .unwrap_or(3);
    let cells = crate::layout::share_width(
        STATE_W + PORT_W + GAPS,
        &[6, 4, 3],
        &[want_host.max(6), want_user.max(4), want_cmd.max(3)],
        inner,
    );
    (cells[0], cells[1], cells[2])
}

/// The server being edited: its fields, the cursor, and the keys.
fn draft_lines(
    draft: &crate::passwords::ServerDraft,
    chrome: &Chrome,
    lines: &mut Vec<Line<'static>>,
) {
    let accent = ink(chrome.accent);
    let muted = Style::default().fg(ink(chrome.muted));
    lines.push(Line::from(Span::styled(
        if draft.password_only() {
            "Editing password (command-line host)"
        } else {
            "Editing server"
        },
        Style::default().fg(accent),
    )));
    let masked_pass = crate::fmt::mask_secret(&draft.password);
    for (index, (label, value)) in [
        ("Host", &draft.host),
        ("User", &draft.user),
        ("Port", &draft.port),
        ("Upgrade command", &draft.upgrade_cmd),
        ("Password", &masked_pass),
    ]
    .iter()
    .enumerate()
    {
        let fixed = draft.password_only() && index != draft.field;
        lines.push(Line::from(Span::styled(
            format!(
                "{} {label:<16}: {value}",
                if index == draft.field { ">" } else { " " }
            ),
            if fixed { muted } else { Style::default() },
        )));
    }
    lines.push(Line::from(Span::styled(
        "  Leave Password empty to remove this host's own password.",
        muted,
    )));
    lines.push(Line::from(Span::styled(
        if draft.password_only() {
            "[Enter] Save  [Esc] Cancel"
        } else {
            "[Tab/Up/Down] Field  [Enter] Save  [Esc] Cancel"
        },
        muted,
    )));
}

/// The master-password change prompt, which asks twice.
fn master_password_lines(
    stage: &PasswordEdit,
    input: &str,
    chrome: &Chrome,
    lines: &mut Vec<Line<'static>>,
) {
    let accent = ink(chrome.accent);
    lines.push(Line::from("Changing the vault master password".to_string()));
    let which = match stage {
        PasswordEdit::RotateCurrent => "Enter the CURRENT master password:",
        PasswordEdit::RotateNew { .. } => "Enter the NEW master password:",
    };
    lines.push(Line::from(Span::styled(
        which,
        Style::default().fg(ink(chrome.warn)),
    )));
    lines.push(Line::from(vec![
        Span::raw("Password: "),
        Span::styled(crate::fmt::mask_secret(input), Style::default().fg(accent)),
    ]));
    // A rotation does not touch the OS credential store, so saying it does
    // would be a plain lie about where the secret goes.
    lines.push(Line::from(Span::styled(
        "[Enter] Continue  [Esc] Cancel",
        Style::default().fg(ink(chrome.muted)),
    )));
}

/// Appearance, ABOVE the hints. It is content -- a setting and its current
/// value -- and the hints are signage about content. Below them it was the
/// first thing to fall off the bottom of a 40x12 panel.
fn appearance_lines(app: &App, chrome: &Chrome, inner: usize, lines: &mut Vec<Line<'static>>) {
    let accent = ink(chrome.accent);
    // Appearance, ABOVE the hints. It is content -- a setting and its
    // current value -- and the hints are signage about content. Below them
    // it was the first thing to fall off the bottom of a 40x12 panel, so
    // the screen showed `[B] Banner style` and not the row `B` changes:
    // the same "a label is whole or it is absent" rule, met on the vertical
    // axis, where a block with no budget pushes out the thing it describes.
    lines.push(Line::from(Span::styled(
        "Appearance",
        Style::default().fg(accent),
    )));
    let style = app.banner_style;
    let state = format!("[{}]", style.label());
    // The caveat is the app admitting what it cannot check: no TUI can see
    // the terminal's font. It is also the only sheddable part of the row --
    // whole or absent, never half a sentence.
    let caveat = "wide needs a font with fullwidth Latin glyphs";
    let widths = [8, state.chars().count(), caveat.chars().count()];
    let keep = crate::layout::fit_row(&widths, 2, inner, &[2]);
    let mut spans = vec![
        Span::raw("  Banner  "),
        Span::styled(
            state,
            Style::default().fg(if style == crate::layout::BannerStyle::Wide {
                ink(chrome.ok)
            } else {
                ink(chrome.muted)
            }),
        ),
    ];
    if keep.contains(&2) {
        spans.push(Span::styled(
            format!("  {caveat}"),
            Style::default().fg(ink(chrome.muted)),
        ));
    }
    lines.push(Line::from(spans));
    lines.push(Line::from(""));
}

/// The key hints, wrapped by whole hints (never sliced) to `inner` columns,
/// one `Line` per row so the caller can shed rows that do not fit.
fn hint_lines(inner: usize, chrome: &Chrome) -> Vec<Line<'static>> {
    let muted = Style::default().fg(ink(chrome.muted));
    let mut out: Vec<Line> = Vec::new();
    // Wrapped by whole hints, never sliced.
    //
    // This was two hand-split lines sized for a wide terminal. At 40 columns
    // `Paragraph` cut them where it liked, which left an orphaned `[` -- it
    // reads as a rendering fault, not a hint -- and shed `[Esc/Q] Return`.
    // The settings panel paints over the keybar, so that was the only exit
    // signage on the screen.
    //
    // `[Esc/Q] Return` therefore goes FIRST (Kare): it is the only hint here
    // a user cannot guess, so it must never be the one that falls off the
    // end. The rest they will find by pressing things.
    //
    // Wrapped horizontally, shed vertically: these go into their own vector
    // so the caller can take only the rows that fit. They wrap onto as many
    // lines as the width needs, and a 12-row panel does not have as many
    // lines as an 80-column terminal needs.
    let mut row: Vec<&str> = Vec::new();
    let mut used = 0usize;
    for hint in [
        "[Esc/Q] Return",
        "[Enter/E] Edit",
        "[A] Add",
        "[D] Delete",
        "[I] Import ~/.ssh/config",
        "[R] Change vault master password",
        "[B] Banner style",
    ] {
        let w = hint.chars().count();
        let extra = if row.is_empty() { w } else { w + 2 };
        if !row.is_empty() && used + extra > inner {
            out.push(Line::from(Span::styled(row.join("  "), muted)));
            row.clear();
            used = 0;
        }
        used += if row.is_empty() { w } else { w + 2 };
        row.push(hint);
    }
    if !row.is_empty() {
        out.push(Line::from(Span::styled(row.join("  "), muted)));
    }
    out
}
