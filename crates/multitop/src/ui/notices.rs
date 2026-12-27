//! The app's notices ([`crate::notices`]) as rows: those about the app under
//! the panels, a host's in its pane, and all of them in the list behind `N`.
//!
//! Every place shows whole notices, the most serious first, and says how many
//! it holds back: a sentence cut off loses its end, which is the part that says
//! what to do.

use ratatui::layout::{Rect, Size};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph};
use ratatui::Frame;

use multitop_agent::chrome::Chrome;
use multitop_agent::palette_view::PaletteView;

use super::ink;
use super::layout::{regions, KEYBAR_H, SIDE_MARGIN};
use crate::app::App;
use crate::notices::{About, Level, Notice, Notices};

/// The sign and the space after it.
const SIGN_W: usize = 2;
/// How a notice ends: the list that shows it in full ends it when it closes.
const HINT: &str = "[N] read";
/// The rows a pane keeps for its banner and one row of figures.
const PANE_KEEPS: usize = 2;
/// The part of the panels' rows that the app's own notices may take.
const STRIP_SHARE: usize = 6;

/// One row of a notice, before it is given the colours of its surface.
pub struct Row {
    /// On a notice's first row only.
    sign: Option<Level>,
    text: String,
    hint: bool,
}

/// What of some notices is drawn, and the places in the list of the ones that
/// are drawn to their end.
#[derive(Default)]
pub struct Shown {
    pub rows: Vec<Row>,
    pub places: Vec<usize>,
}

impl Row {
    const fn plain(text: String) -> Self {
        Self {
            sign: None,
            text,
            hint: false,
        }
    }

    /// For a surface drawn by ratatui, in that surface's chrome.
    #[must_use]
    pub fn line(self, chrome: &Chrome) -> Line<'static> {
        let text = Style::default().fg(ink(chrome.text));
        let mut spans = vec![self.sign.map_or_else(
            || Span::raw(" ".repeat(SIGN_W)),
            |level| {
                let colour = match level {
                    Level::Information => chrome.muted,
                    Level::Warning => chrome.warn,
                    Level::Error => chrome.alert,
                };
                let style = Style::default()
                    .fg(ink(colour))
                    .add_modifier(Modifier::BOLD);
                Span::styled(format!("{} ", level.sign()), style)
            },
        )];
        let gap = hint_gap(&self.text);
        spans.push(Span::styled(self.text, text));
        if self.hint {
            let muted = Style::default().fg(ink(chrome.muted));
            spans.push(Span::styled(format!("{gap}{HINT}"), muted));
        }
        Line::from(spans)
    }

    /// For a pane, whose rows are text with escapes.
    fn ansi(&self, pal: &PaletteView) -> String {
        let sign = self.sign.map_or_else(
            || " ".repeat(SIGN_W),
            |level| {
                let colour = match level {
                    Level::Information => pal.muted(),
                    Level::Warning => pal.meter_mid(),
                    Level::Error => pal.meter_high(),
                };
                format!("{colour}{}{} {}", pal.bold, level.sign(), pal.reset)
            },
        );
        let hint = if self.hint {
            let gap = hint_gap(&self.text);
            format!("{gap}{}{HINT}{}", pal.muted(), pal.reset)
        } else {
            String::new()
        };
        format!("{sign}{}{hint}", self.text)
    }
}

/// What stands between a row's text and the hint after it.
const fn hint_gap(text: &str) -> &'static str {
    if text.is_empty() {
        ""
    } else {
        "  "
    }
}

/// A notice's text at this width, wrapped under its sign. A word that is wider
/// than the row, a path mostly, is broken: cut off, it would lose its end.
fn wrapped(notice: &Notice, width: usize) -> Vec<Row> {
    let room = width.saturating_sub(SIGN_W).max(1);
    let words: Vec<char> = notice.text.chars().collect();
    let broken = words
        .split(|c| c.is_whitespace())
        .flat_map(|word| word.chunks(room))
        .map(|part| part.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ");
    let mut rows: Vec<Row> = crate::layout::wrap_words(&broken, room)
        .into_iter()
        .map(Row::plain)
        .collect();
    if let Some(first) = rows.first_mut() {
        first.sign = Some(notice.level);
    }
    rows
}

/// Those of the notices at `ranked` that fit whole into `budget` rows, and when
/// some do not, a row that counts them under the sign of the most serious.
///
/// `elsewhere` are notices that no other place on the screen can draw; they are
/// only counted. `hint` is false where `N` does not open the list.
#[must_use]
pub fn fit(
    notices: &Notices,
    ranked: &[usize],
    elsewhere: &[usize],
    (width, budget): (usize, usize),
    hint: bool,
) -> Shown {
    if budget == 0 || width == 0 || ranked.len() + elsewhere.len() == 0 {
        return Shown::default();
    }
    let all = notices.all();
    let blocks: Vec<Vec<Row>> = ranked.iter().map(|&i| wrapped(&all[i], width)).collect();
    let fitting = |rows: usize| {
        let mut used = 0;
        let whole = blocks.iter().take_while(|block| {
            used += block.len();
            used <= rows
        });
        whole.count()
    };
    let mut kept = fitting(budget);
    if kept < blocks.len() || !elsewhere.is_empty() {
        kept = fitting(budget - 1);
    }
    let mut rows: Vec<Row> = blocks.into_iter().take(kept).flatten().collect();
    let held = ranked[kept..].iter().chain(elsewhere);
    if let Some(worst) = held.clone().map(|&i| all[i].level).max() {
        let what = if kept == 0 { "notice" } else { "more notice" };
        rows.push(Row {
            sign: Some(worst),
            text: crate::fmt::counted(held.count(), what),
            hint: false,
        });
    }
    if let Some(last) = rows.last_mut().filter(|_| hint) {
        let drawn = SIGN_W + last.text.chars().count() + 2 + HINT.len();
        last.hint = drawn <= width;
        // On a row of its own when the last one is full: what is said here
        // stays until the list has been read, and nothing else says how.
        if !last.hint && rows.len() < budget && SIGN_W + HINT.len() <= width {
            rows.push(Row {
                hint: true,
                ..Row::plain(String::new())
            });
        }
    }
    Shown {
        rows,
        places: ranked[..kept].to_vec(),
    }
}

/// The rows of a pane that its host's notices take.
#[must_use]
pub(crate) fn pane_rows(app: &App, panel: usize, height: usize, width: usize) -> Vec<String> {
    let ranked = app.host_notices(panel);
    if ranked.is_empty() {
        return Vec::new();
    }
    let budget = (height / 2).min(height.saturating_sub(PANE_KEEPS));
    let pal = app.current_theme();
    fit(&app.notices, &ranked, &[], (width, budget), true)
        .rows
        .iter()
        .map(|row| row.ansi(&pal))
        .collect()
}

/// The rows under the panels: what is about the app, once, whatever the panels
/// show. One in six of the panels' rows, and never the last row of figures of
/// a pane; without room even for one, `draw` puts the count in the key bar.
///
/// Counted here as well: the notices of a host that is filtered out, or whose
/// pane is too low to say anything.
#[must_use]
pub(super) fn strip(app: &App, size: Size) -> Vec<Row> {
    if app.notices.all().is_empty() {
        return Vec::new();
    }
    let rows = usize::from(size.height.saturating_sub(KEYBAR_H));
    let panes = app.visible_panes();
    let budget = if panes == 0 {
        rows / 2
    } else {
        let grid = if panes <= 2 { panes } else { panes.div_ceil(2) };
        (rows / STRIP_SHARE)
            .max(1)
            .min(rows.saturating_sub(grid * PANE_KEEPS))
    };
    let width = usize::from(size.width.saturating_sub(SIDE_MARGIN * 2));
    let (ranked, elsewhere) = strip_places(app, size);
    fit(&app.notices, &ranked, &elsewhere, (width, budget), true).rows
}

/// How many rows the strip takes at this size: the panes have those less.
#[must_use]
pub fn strip_rows(app: &App, size: Size) -> u16 {
    u16::try_from(strip(app, size).len()).unwrap_or(u16::MAX)
}

/// The places of the notices that the strip shows, and of those it only counts.
fn strip_places(app: &App, size: Size) -> (Vec<usize>, Vec<usize>) {
    let screen_closed = app.password_manager.is_none();
    let ranked = app.notices.ranked(|n| match n.about {
        About::App => true,
        About::Settings => screen_closed,
        About::Host(_) => false,
    });
    let shown = app.filtered_indices();
    let (panes, _) = regions(Rect::new(0, 0, size.width, size.height), shown.len());
    let low = panes.iter().any(|p| usize::from(p.height) <= PANE_KEEPS);
    let drawn: Vec<usize> = if low {
        Vec::new()
    } else {
        shown.iter().flat_map(|&p| app.host_notices(p)).collect()
    };
    let elsewhere = app
        .notices
        .ranked(|n| matches!(n.about, About::Host(_)))
        .into_iter()
        .filter(|i| !drawn.contains(i))
        .collect();
    (ranked, elsewhere)
}

/// The count of all of the strip's notices as one row, for a screen that is too
/// low for the strip.
#[must_use]
pub(super) fn count_row(app: &App, size: Size) -> Option<Row> {
    let (ranked, elsewhere) = strip_places(app, size);
    let held: Vec<usize> = ranked.into_iter().chain(elsewhere).collect();
    let width = usize::from(size.width);
    fit(&app.notices, &[], &held, (width, 1), true).rows.pop()
}

/// The list behind `N`: every notice in full, with what it is about and when it
/// was said. Answers the places drawn to their end and the first row drawn,
/// which is `top` unless that is past what there is to scroll.
pub fn draw_list(f: &mut Frame, app: &App, top: usize) -> (Vec<usize>, usize) {
    let area = f.area();
    let rect = Rect {
        x: area.width.saturating_sub(area.width.min(84)) / 2,
        y: 0,
        width: area.width.min(84),
        height: area.height.saturating_sub(KEYBAR_H),
    };
    let theme = app.current_theme();
    let page = theme.page;
    let muted = Style::default().fg(ink(page.muted));
    let width = usize::from(rect.width.saturating_sub(4));
    let now = epoch((app.clock)());

    let mut lines: Vec<Line> = Vec::new();
    // Where each notice ends, to tell which were drawn to their end.
    let mut ends: Vec<(usize, usize)> = Vec::new();
    for place in app.notices.ranked(|_| true) {
        let notice = &app.notices.all()[place];
        if !lines.is_empty() {
            lines.push(Line::from(""));
        }
        let about = match &notice.about {
            About::App => "app",
            About::Settings => "settings",
            About::Host(key) => key.split('#').next().unwrap_or(key),
        };
        let ago = crate::upgrade_view::fmt_ago(epoch(notice.said), now);
        lines.extend(wrapped(notice, width).into_iter().map(|r| r.line(&page)));
        lines.push(Line::from(Span::styled(
            format!("  {} \u{b7} {about} \u{b7} {ago}", notice.level.word()),
            muted,
        )));
        ends.push((place, lines.len()));
    }
    if app.notices.dropped() > 0 {
        let n = crate::fmt::counted(app.notices.dropped(), "older notice");
        lines.push(Line::from(Span::styled(
            format!("  {n} dropped unread: the list was full"),
            muted,
        )));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled("Nothing to read.", muted)));
    }

    let room = usize::from(rect.height.saturating_sub(2));
    let top = top.min(lines.len().saturating_sub(room));
    let below = lines.len().saturating_sub(top + room);
    let mut block = Block::default()
        .title(" Notices ")
        .title_style(
            Style::default()
                .fg(ink(page.accent))
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ink(page.border)))
        .padding(Padding::horizontal(1));
    if below > 0 {
        block = block.title_bottom(format!(
            " \u{2193} {} ",
            crate::fmt::counted(below, "more row")
        ));
    }
    f.render_widget(Clear, rect);
    let drawn: Vec<Line> = lines.into_iter().skip(top).take(room).collect();
    f.render_widget(Paragraph::new(drawn).block(block), rect);
    let read = ends.into_iter().filter(|(_, end)| *end <= top + room);
    (read.map(|(place, _)| place).collect(), top)
}

fn epoch(at: std::time::SystemTime) -> u64 {
    at.duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
