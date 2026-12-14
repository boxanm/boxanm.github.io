//! A pre-wrapped, scrollable document.
//!
//! Pages build a [`Doc`] whose lines are already wrapped to the available
//! width. Because one `Line` is exactly one screen row we know precisely where
//! every link and selectable item ends up, which makes mouse hit-testing,
//! hover highlighting and "scroll the selection into view" trivial.

use ratzilla::ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState, StatefulWidget},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::{Action, App},
    gallery::PhotoSlot,
    theme::Theme,
};

/// Columns reserved on the left of every page for the selection marker.
pub const GUTTER: u16 = 2;

/// A clickable region inside a document.
#[derive(Debug, Clone, PartialEq)]
pub struct DocLink {
    pub row: usize,
    /// Column offset from the start of the line (excluding the gutter).
    pub x: u16,
    pub width: u16,
    pub url: String,
}

/// A selectable block of rows (e.g. one publication).
#[derive(Debug, Clone, PartialEq)]
pub struct DocItem {
    pub start: usize,
    /// Exclusive.
    pub end: usize,
    /// What ⏎ does (and a click, for framed items).
    pub action: Option<Action>,
    /// Framed items (gallery tiles) span only columns `x..x + width` of their
    /// rows, which draw a box border. Selection and hover recolor that border
    /// instead of the rows' background.
    pub frame: Option<(u16, u16)>,
    /// Other items: highlight and click only text columns `x..x + width`
    /// (`None`: the whole row), when the rest of the row holds something else,
    /// such as a column beside the text. The selection marker goes in the
    /// [`GUTTER`] columns just left of `x`.
    pub cols: Option<(u16, u16)>,
}

/// Cells where a photo is drawn (see `gallery.rs`). The document lines leave
/// them blank.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DocImage {
    /// Index into `gallery::photos()`.
    pub photo: usize,
    pub row: usize,
    /// Column offset from the start of the line (excluding the gutter).
    pub x: u16,
    pub w: u16,
    pub h: u16,
}

#[derive(Default)]
pub struct Doc {
    /// Usable width for text (excluding gutter and scrollbar).
    pub width: u16,
    pub lines: Vec<Line<'static>>,
    pub links: Vec<DocLink>,
    pub items: Vec<DocItem>,
    pub images: Vec<DocImage>,
    item_start: Option<usize>,
}

impl Doc {
    pub fn new(width: u16) -> Self {
        Self {
            width: width.max(1),
            ..Default::default()
        }
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn blank(&mut self) {
        self.lines.push(Line::default());
    }

    pub fn line(&mut self, line: impl Into<Line<'static>>) {
        self.lines.push(line.into());
    }

    /// Word-wraps `spans` to the document width.
    pub fn wrapped(
        &mut self,
        spans: Vec<Span<'static>>,
        first_prefix: Vec<Span<'static>>,
        rest_prefix: Vec<Span<'static>>,
    ) {
        let lines = wrap_spans(&spans, self.width as usize, &first_prefix, &rest_prefix);
        self.lines.extend(lines);
    }

    /// Plain paragraph with an optional uniform indent.
    pub fn paragraph(&mut self, spans: Vec<Span<'static>>, indent: usize) {
        let pad = vec![Span::raw(" ".repeat(indent))];
        self.wrapped(spans, pad.clone(), pad);
    }

    /// A single-row link: `prefix` followed by a clickable `label`.
    pub fn link(&mut self, prefix: Vec<Span<'static>>, label: String, url: &str, style: Style) {
        let x: usize = prefix.iter().map(|s| s.width()).sum();
        let width = label.width();
        let mut spans = prefix;
        spans.push(Span::styled(label, style));
        self.links.push(DocLink {
            row: self.lines.len(),
            x: x as u16,
            width: width as u16,
            url: url.to_string(),
        });
        self.lines.push(Line::from(spans));
    }

    /// Section heading: `▍Title  subtitle`.
    pub fn heading(&mut self, title: &str, subtitle: &str, theme: &Theme) {
        let mut spans = vec![
            Span::styled("▍", Style::new().fg(theme.accent)),
            Span::styled(
                title.to_string(),
                Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
            ),
        ];
        if !subtitle.is_empty() {
            spans.push(Span::styled(
                format!("  {subtitle}"),
                Style::new().fg(theme.dim),
            ));
        }
        self.wrapped(spans, vec![], vec![Span::raw(" ")]);
    }

    /// A horizontal rule with an embedded label: `── LABEL ─────`.
    pub fn rule(&mut self, label: &str, theme: &Theme) {
        let lead = "── ";
        let used = lead.width() + label.width() + 1;
        let rest = (self.width as usize).saturating_sub(used);
        self.line(Line::from(vec![
            Span::styled(lead, Style::new().fg(theme.dim)),
            Span::styled(
                label.to_string(),
                Style::new().fg(theme.fg).add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" {}", "─".repeat(rest)), Style::new().fg(theme.dim)),
        ]));
    }

    pub fn begin_item(&mut self) {
        self.item_start = Some(self.lines.len());
    }

    pub fn end_item(&mut self, action: Option<Action>) {
        if let Some(start) = self.item_start.take() {
            self.items.push(DocItem {
                start,
                end: self.lines.len(),
                action,
                frame: None,
                cols: None,
            });
        }
    }

    /// A framed item over rows `start..end`, columns `x..x + width`.
    pub fn framed_item(&mut self, start: usize, end: usize, x: u16, width: u16, action: Action) {
        self.items.push(DocItem {
            start,
            end,
            action: Some(action),
            frame: Some((x, width)),
            cols: None,
        });
    }

    pub fn image(&mut self, image: DocImage) {
        self.images.push(image);
    }

    /// Appends `left` and `right` side by side, top-aligned, `right` starting
    /// `gap` columns after `left`'s width. Links, items and photos move along,
    /// and row items of each column highlight only that column.
    pub fn columns(&mut self, mut left: Doc, mut right: Doc, gap: usize) {
        let base = self.len();
        let col = left.width as usize + gap;
        let rows = left.len().max(right.len());
        self.lines.resize(base + rows, Line::default());
        for (row, line) in std::mem::take(&mut left.lines).into_iter().enumerate() {
            self.lines[base + row] = line;
        }
        for (row, line) in std::mem::take(&mut right.lines).into_iter().enumerate() {
            if line.width() == 0 {
                continue;
            }
            let out = &mut self.lines[base + row];
            out.spans
                .push(Span::raw(" ".repeat(col.saturating_sub(out.width()))));
            out.spans.extend(line.spans);
        }
        self.absorb(left, base, 0);
        self.absorb(right, base, col as u16);
    }

    /// Takes over a column's links, items and photos, placed at `row`, `x`.
    /// Its row items are limited to its own width.
    fn absorb(&mut self, part: Doc, row: usize, x: u16) {
        let width = part.width;
        self.links.extend(part.links.into_iter().map(|mut link| {
            link.row += row;
            link.x += x;
            link
        }));
        self.items.extend(part.items.into_iter().map(|mut item| {
            item.start += row;
            item.end += row;
            if let Some((fx, _)) = &mut item.frame {
                *fx += x;
            } else {
                let (cx, cw) = item.cols.unwrap_or((0, width));
                item.cols = Some((cx + x, cw));
            }
            item
        }));
        self.images.extend(part.images.into_iter().map(|mut img| {
            img.row += row;
            img.x += x;
            img
        }));
    }
}

/// Greedy word wrap that preserves span styles. Words longer than the line
/// are hard-broken.
pub fn wrap_spans(
    spans: &[Span<'static>],
    width: usize,
    first_prefix: &[Span<'static>],
    rest_prefix: &[Span<'static>],
) -> Vec<Line<'static>> {
    // Tokenise into words (possibly made of several styled pieces) and spaces.
    enum Tok {
        Space(String, Style),
        Word(Vec<(String, Style)>),
    }
    let mut toks: Vec<Tok> = Vec::new();
    for span in spans {
        let style = span.style;
        let mut buf = String::new();
        let mut in_space = None::<bool>;
        let flush = |buf: &mut String, is_space: bool, toks: &mut Vec<Tok>| {
            if buf.is_empty() {
                return;
            }
            if is_space {
                toks.push(Tok::Space(std::mem::take(buf), style));
            } else {
                match toks.last_mut() {
                    Some(Tok::Word(pieces)) => pieces.push((std::mem::take(buf), style)),
                    _ => toks.push(Tok::Word(vec![(std::mem::take(buf), style)])),
                }
            }
            buf.clear();
        };
        for ch in span.content.chars() {
            let is_space = ch == ' ';
            if in_space.is_some_and(|s| s != is_space) {
                flush(&mut buf, in_space.unwrap(), &mut toks);
            }
            in_space = Some(is_space);
            buf.push(ch);
        }
        if let Some(s) = in_space {
            flush(&mut buf, s, &mut toks);
        }
    }

    let prefix_w = |p: &[Span<'static>]| p.iter().map(|s| s.width()).sum::<usize>();
    let mut lines = Vec::new();
    let mut cur: Vec<Span<'static>> = first_prefix.to_vec();
    let mut cur_w = prefix_w(first_prefix);
    let mut line_start_w = cur_w;
    let mut pending_space: Option<(String, Style)> = None;

    let new_line = |cur: &mut Vec<Span<'static>>,
                    cur_w: &mut usize,
                    start_w: &mut usize,
                    lines: &mut Vec<Line<'static>>| {
        lines.push(Line::from(std::mem::take(cur)));
        *cur = rest_prefix.to_vec();
        *cur_w = prefix_w(rest_prefix);
        *start_w = *cur_w;
    };

    for tok in toks {
        match tok {
            Tok::Space(run, style) => {
                if cur_w > line_start_w {
                    pending_space = Some((run, style));
                }
            }
            Tok::Word(pieces) => {
                let word_w: usize = pieces.iter().map(|(s, _)| s.width()).sum();
                let space_w = pending_space.as_ref().map_or(0, |(run, _)| run.width());
                if cur_w + space_w + word_w <= width {
                    if let Some((run, style)) = pending_space.take() {
                        cur_w += run.width();
                        cur.push(Span::styled(run, style));
                    }
                    for (s, style) in pieces {
                        cur_w += s.width();
                        cur.push(Span::styled(s, style));
                    }
                    continue;
                }
                pending_space = None;
                if cur_w > line_start_w {
                    new_line(&mut cur, &mut cur_w, &mut line_start_w, &mut lines);
                }
                // Place the word, hard-breaking if it still does not fit.
                for (s, style) in pieces {
                    let mut chunk = String::new();
                    for ch in s.chars() {
                        let cw = ch.width().unwrap_or(0);
                        if cur_w + cw > width && cur_w > line_start_w {
                            if !chunk.is_empty() {
                                cur.push(Span::styled(std::mem::take(&mut chunk), style));
                            }
                            new_line(&mut cur, &mut cur_w, &mut line_start_w, &mut lines);
                        }
                        chunk.push(ch);
                        cur_w += cw;
                    }
                    if !chunk.is_empty() {
                        cur.push(Span::styled(chunk, style));
                    }
                }
            }
        }
    }
    if cur_w > line_start_w || lines.is_empty() {
        lines.push(Line::from(cur));
    }
    lines
}

/// Renders the visible part of `doc` into `area`, registers hit regions for
/// items and links, highlights the hovered link and the selected item, and
/// draws a scrollbar when the content overflows.
pub fn render_doc(buf: &mut Buffer, area: Rect, doc: &Doc, app: &mut App, theme: &Theme) {
    if area.is_empty() {
        return;
    }
    let tab = app.tab;
    let height = area.height as usize;
    let max_scroll = doc.len().saturating_sub(height);

    // Keep the keyboard selection on screen.
    if app.follow_selection {
        app.follow_selection = false;
        if let Some(item) = doc.items.get(app.selected[tab]) {
            let before = app.scroll[tab];
            let scroll = &mut app.scroll[tab];
            // Include one row of context above (usually a blank/heading row).
            let top = item.start.saturating_sub(1);
            if top < *scroll {
                *scroll = top;
            } else if item.end > *scroll + height {
                *scroll = (item.end - height).min(item.start);
            }
            if app.scroll[tab] != before {
                app.scroll_frac = 0.0;
            }
        }
    }
    if app.scroll[tab] >= max_scroll {
        app.scroll[tab] = max_scroll;
        app.scroll_frac = 0.0; // nothing to show below the last row
    }
    app.max_scroll = max_scroll;
    app.page_height = height;
    app.item_actions = doc.items.iter().map(|i| i.action.clone()).collect();
    if app.selected[tab] >= doc.items.len() {
        app.selected[tab] = doc.items.len().saturating_sub(1);
    }

    paint_doc(buf, area, doc, app, theme, height);
    register_hits(area, doc, app);

    if max_scroll > 0 {
        let mut state = ScrollbarState::new(max_scroll + 1)
            .viewport_content_length(height)
            .position(app.scroll[tab]);
        let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .thumb_symbol("┃")
            .track_style(Style::new().fg(theme.surface))
            .thumb_style(Style::new().fg(theme.dim));
        bar.render(area, buf, &mut state);
    }
}

/// Draws `rows` rows of `doc` from the current scroll position down from the
/// top of `area` (the scroll layer draws one more row than `area` has): the
/// lines, the selected item, and the hovered link and photo frame. `buf`
/// must cover those rows.
pub fn paint_doc(buf: &mut Buffer, area: Rect, doc: &Doc, app: &App, theme: &Theme, rows: usize) {
    let tab = app.tab;
    let scroll = app.scroll[tab];
    let text_x = area.x + GUTTER;
    let text_w = area.width.saturating_sub(GUTTER + 1);
    let visible = scroll..(scroll + rows).min(doc.len());
    let row_y = |row: usize| area.y + (row - scroll) as u16;

    // Selected item background (only when the page has items).
    let selected = doc.items.get(app.selected[tab]);
    let selected_row = selected.filter(|i| i.frame.is_none());
    if let Some(item) = selected_row {
        let (x, w) = row_span(area, item);
        for row in item.start.max(visible.start)..item.end.min(visible.end) {
            buf.set_style(
                Rect::new(x, row_y(row), w, 1),
                Style::new().bg(theme.surface),
            );
        }
    }

    for row in visible.clone() {
        buf.set_line(text_x, row_y(row), &doc.lines[row], text_w);
    }

    if let Some(item) = selected_row
        && row_span(area, item).1 > 0
    {
        let x = row_span(area, item).0;
        for row in item.start.max(visible.start)..item.end.min(visible.end) {
            buf[(x, row_y(row))]
                .set_symbol("▌")
                .set_style(Style::new().fg(theme.accent));
        }
    }

    // Frames of photo tiles: selected or hovered ones are highlighted.
    for (i, item) in doc.items.iter().enumerate() {
        let Some((x, w)) = item.frame else {
            continue;
        };
        let start = item.start.max(visible.start);
        let end = item.end.min(visible.end);
        if start >= end || x >= text_w {
            continue;
        }
        let w = w.min(text_w - x);
        let r = Rect::new(text_x + x, row_y(start), w, (end - start) as u16);
        let color = if i == app.selected[tab] {
            Some(theme.accent)
        } else if app.is_hovered(r) {
            Some(theme.fg)
        } else {
            None
        };
        if let Some(color) = color {
            for row in start..end {
                let y = row_y(row);
                let edge = row == item.start || row + 1 == item.end;
                for cx in text_x + x..text_x + x + w {
                    if edge || cx == text_x + x || cx + 1 == text_x + x + w {
                        buf[(cx, y)].set_fg(color);
                    }
                }
            }
        }
    }

    for link in &doc.links {
        if !visible.contains(&link.row) || link.x >= text_w {
            continue;
        }
        let w = link.width.min(text_w - link.x);
        let r = Rect::new(text_x + link.x, row_y(link.row), w, 1);
        if app.is_hovered(r) {
            buf.set_style(r, Style::new().fg(theme.bg).bg(theme.accent));
        }
    }
}

/// Columns of a row item's highlight and click area (gutter included), from
/// the page's left edge.
fn row_span(area: Rect, item: &DocItem) -> (u16, u16) {
    let full = area.width.saturating_sub(1);
    let (x, w) = item.cols.unwrap_or((0, full));
    let x = x.min(full);
    (area.x + x, (GUTTER + w).min(full - x))
}

/// Click regions of the visible items and links, and where the photos are.
fn register_hits(area: Rect, doc: &Doc, app: &mut App) {
    let scroll = app.scroll[app.tab];
    let text_x = area.x + GUTTER;
    let text_w = area.width.saturating_sub(GUTTER + 1);
    let visible = scroll..(scroll + area.height as usize).min(doc.len());
    let row_y = |row: usize| area.y + (row - scroll) as u16;

    // Items first so that links (registered later) take precedence.
    for (i, item) in doc.items.iter().enumerate() {
        let start = item.start.max(visible.start);
        let end = item.end.min(visible.end);
        if start >= end {
            continue;
        }
        let Some((x, w)) = item.frame else {
            let (x, w) = row_span(area, item);
            let r = Rect::new(x, row_y(start), w, (end - start) as u16);
            app.add_hit(r, Action::Select(i));
            continue;
        };
        if x >= text_w {
            continue;
        }
        let w = w.min(text_w - x);
        let r = Rect::new(text_x + x, row_y(start), w, (end - start) as u16);
        app.add_hit(r, item.action.clone().unwrap_or(Action::Select(i)));
    }

    // Photos: where they are this frame, including those scrolled out of
    // view (so they can be fetched just before they scroll in).
    app.photo_clip = Rect::new(text_x, area.y, text_w, area.height);
    for img in &doc.images {
        app.photo_slots.push(PhotoSlot {
            photo: img.photo,
            x: text_x + img.x,
            y: area.y as i32 + img.row as i32 - scroll as i32,
            w: img.w.min(text_w.saturating_sub(img.x)),
            h: img.h,
            prefetch: false,
        });
    }
    for link in &doc.links {
        if !visible.contains(&link.row) || link.x >= text_w {
            continue;
        }
        let w = link.width.min(text_w - link.x);
        let r = Rect::new(text_x + link.x, row_y(link.row), w, 1);
        app.add_hit(r, Action::Open(link.url.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect()
    }

    #[test]
    fn wraps_on_word_boundaries() {
        let spans = vec![Span::raw("the quick brown fox jumps")];
        let out = wrap_spans(&spans, 10, &[], &[]);
        assert_eq!(text(&out), vec!["the quick", "brown fox", "jumps"]);
    }

    #[test]
    fn hanging_indent_and_styles_survive() {
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let spans = vec![
            Span::raw("aa "),
            Span::styled("bb", bold),
            Span::raw(", cc dd"),
        ];
        let out = wrap_spans(&spans, 8, &[Span::raw("- ")], &[Span::raw("  ")]);
        assert_eq!(text(&out), vec!["- aa bb,", "  cc dd"]);
        // "bb" keeps its style and the comma attaches to the same word.
        assert!(
            out[0]
                .spans
                .iter()
                .any(|s| s.content == "bb" && s.style == bold)
        );
    }

    #[test]
    fn keeps_runs_of_spaces_but_not_at_line_starts() {
        let out = wrap_spans(&[Span::raw("ab  cd   ef")], 6, &[], &[]);
        assert_eq!(text(&out), vec!["ab  cd", "ef"]);
    }

    #[test]
    fn hard_breaks_long_words() {
        let out = wrap_spans(&[Span::raw("abcdefghij")], 4, &[], &[]);
        assert_eq!(text(&out), vec!["abcd", "efgh", "ij"]);
    }

    #[test]
    fn empty_input_yields_one_line() {
        let out = wrap_spans(&[], 10, &[Span::raw("> ")], &[]);
        assert_eq!(text(&out), vec!["> "]);
    }
}
