//! The styled-cell dump `tools/capture_png.py` paints (MON.CAPTUREDECL).

use ratatui::backend::TestBackend;
use ratatui::Terminal;

/// The buffer cell by cell with its style, `[symbol, fg, bg, modifier bits]`,
/// colours as ratatui prints them. The PNG capture paints exactly this, so its
/// layout, text and colours are the renderer's, never a second copy.
pub fn cells(term: &Terminal<TestBackend>) -> String {
    let buf = term.backend().buffer();
    let cells: Vec<_> = buf
        .content()
        .iter()
        .map(|c| {
            serde_json::json!([
                c.symbol(),
                c.fg.to_string(),
                c.bg.to_string(),
                c.modifier.bits()
            ])
        })
        .collect();
    serde_json::json!({"cols": buf.area.width, "rows": buf.area.height, "cells": cells}).to_string()
}
