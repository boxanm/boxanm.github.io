//! Timeline sections (experience, education):
//!
//! ```text
//! ▍EXPERIENCE  work & internships
//!
//! ● Research Intern  Norlab                     Jan 2022 – Jul 2022
//! │ ▸ 3D localization and mapping
//! │
//! ● ...
//! ```

use ratzilla::ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use super::doc::Doc;
use crate::{content::Entry, theme::Theme};

/// Appends a headed timeline to `doc`.
pub fn section(doc: &mut Doc, t: &Theme, title: &str, subtitle: &str, entries: &[Entry]) {
    let width = doc.width as usize;
    doc.heading(title, subtitle, t);
    doc.blank();

    let dim = Style::new().fg(t.dim);
    let node = Span::styled("● ", Style::new().fg(t.accent));
    for (i, e) in entries.iter().enumerate() {
        let last = i + 1 == entries.len();
        let bar = Span::styled(if last { "  " } else { "│ " }, dim);

        let title_span = Span::styled(e.title, Style::new().fg(t.fg).add_modifier(Modifier::BOLD));
        let org_span = Span::styled(e.org, Style::new().fg(t.accent2));
        // Room needed for right-aligned dates (2 spaces + dates), if any.
        let date_room = if e.dates.is_empty() {
            0
        } else {
            2 + e.dates.width()
        };
        let title_w = 2 + e.title.width();
        let inline_w = title_w + 2 + e.org.width();
        let mut org_pending = !e.org.is_empty();

        // Prefer one row: "● title  org ....... dates". Otherwise put the org on
        // its own row, and the dates either after the title or on their own row.
        let row = |spans: Vec<Span<'static>>, used: usize| {
            let mut spans = spans;
            if !e.dates.is_empty() {
                spans.push(Span::raw(
                    " ".repeat(width.saturating_sub(used + e.dates.width())),
                ));
                spans.push(Span::styled(e.dates, dim));
            }
            Line::from(spans)
        };
        if org_pending && inline_w + date_room <= width {
            doc.line(row(
                vec![node.clone(), title_span, Span::raw("  "), org_span.clone()],
                inline_w,
            ));
            org_pending = false;
        } else if title_w + date_room <= width {
            doc.line(row(vec![node.clone(), title_span], title_w));
        } else {
            doc.wrapped(vec![title_span], vec![node.clone()], vec![bar.clone()]);
            if !e.dates.is_empty() {
                doc.line(Line::from(vec![bar.clone(), Span::styled(e.dates, dim)]));
            }
        }

        if org_pending {
            doc.wrapped(vec![org_span], vec![bar.clone()], vec![bar.clone()]);
        }
        for b in e.bullets {
            doc.wrapped(
                vec![Span::styled(*b, Style::new().fg(t.fg))],
                vec![bar.clone(), Span::styled("▸ ", Style::new().fg(t.accent3))],
                vec![bar.clone(), Span::raw("  ")],
            );
        }
        if !last {
            doc.line(Span::styled("│", dim));
        }
    }
}
