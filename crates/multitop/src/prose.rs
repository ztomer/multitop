//! Prose that has to fit a pane: wrapped, never cut.

use crate::layout::wrap_words;

/// [`wrap_words`] for one styled line: the rows carry the line's leading
/// colour, each closed with a reset, and the width counts only what is drawn.
///
/// The escape bytes are not columns, so wrapping the raw line would break it
/// early and split an escape; wrapping the plain text and dropping the style
/// would draw an error's second row in the body colour, reading as a second,
/// unrelated line. A line that fits is returned untouched.
#[must_use]
pub fn wrap_styled(line: &str, width: usize) -> Vec<String> {
    let plain = multitop_agent::color::strip_ansi(line);
    if width == 0 || plain.chars().count() <= width {
        return vec![line.to_string()];
    }
    // The escapes before the first drawn character: the line's own style.
    let mut lead = String::new();
    let mut drawn = false;
    multitop_agent::escape::scan(line.as_bytes(), |token| match token {
        multitop_agent::escape::Token::Csi(csi) if !drawn && csi.is_sgr() => {
            csi.write_to(&mut lead);
        }
        multitop_agent::escape::Token::Print(_) => drawn = true,
        _ => {}
    });
    let close = if lead.is_empty() { "" } else { "\x1b[0m" };
    wrap_words(&plain, width)
        .into_iter()
        .map(|row| format!("{lead}{row}{close}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wrapped error keeps its colour on every row, and the rows read back
    /// as the whole sentence within the width.
    #[test]
    fn a_styled_line_wraps_with_its_colour_on_every_row() {
        let text = "ssh: connect to host 198.51.100.7 port 22: Operation timed out";
        let line = crate::fmt::error_line(text);
        let lead = &line[..line.find(text).expect("the text is in its line")];
        assert!(!lead.is_empty(), "{line:?}");
        let rows = wrap_styled(&line, 20);
        assert!(rows.len() > 1, "{rows:?}");
        for row in &rows {
            assert!(row.starts_with(lead), "{row:?}");
            assert!(
                multitop_agent::color::strip_ansi(row).chars().count() <= 20,
                "{row:?}"
            );
        }
        let plain: Vec<String> = rows
            .iter()
            .map(|r| multitop_agent::color::strip_ansi(r))
            .collect();
        assert_eq!(plain.join(" "), text);
        assert_eq!(wrap_styled(&line, 80), vec![line.clone()]);
    }
}
