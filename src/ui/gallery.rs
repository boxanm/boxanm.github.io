//! Gallery page: a grid of framed photos with captions, and a viewer that
//! shows one photo as large as fits.
//!
//! Each photo's cells first show its thumbnail as terminal characters (see
//! `gallery::paint`). The real photo (`overlay.rs`) then fades in on top of
//! exactly those cells.

use ratzilla::ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Margin, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Widget},
};
use unicode_width::UnicodeWidthStr;

use super::{
    Ctx,
    doc::{Doc, DocImage, wrap_spans},
};
use crate::{
    app::{Action, App},
    gallery::{self, PhotoSlot},
    theme::Theme,
    zoom::Zoom,
};

/// Columns between tiles.
const GAP: usize = 2;
/// Tiles are cropped to this width / height ratio, so grid rows line up.
const TILE_ASPECT: f64 = 4.0 / 3.0;
/// Most caption lines under a tile.
const CAPTION_LINES: usize = 2;

pub fn build(ctx: &Ctx) -> Doc {
    let t = ctx.theme;
    let photos = gallery::gallery_photos();
    let mut doc = Doc::new(ctx.width);
    let count = match photos.len() {
        1 => "1 photo".to_string(),
        n => format!("{n} photos"),
    };
    doc.heading("GALLERY", &format!("field deployments · {count}"), t);
    let dim = Style::new().fg(t.dim);
    if photos.is_empty() {
        doc.blank();
        doc.paragraph(vec![Span::styled("No photos yet.", dim)], 1);
        return doc;
    }
    doc.paragraph(
        vec![Span::styled("j/k select · ⏎ or click to view", dim)],
        1,
    );
    doc.blank();

    let width = ctx.width as usize;
    let cols = columns(width, photos.len());
    let tile_w = (width.saturating_sub(GAP * (cols - 1)) / cols).max(1);
    let inner_w = tile_w.saturating_sub(2);
    let img_h = (inner_w as f64 * ctx.cell_aspect / TILE_ASPECT).round() as usize;

    if inner_w < 4 || img_h < 2 {
        // Far too narrow for pictures: captions only, still viewable.
        for (i, p) in photos.iter().enumerate() {
            doc.begin_item();
            doc.paragraph(vec![Span::styled(p.caption, Style::new().fg(t.fg))], 0);
            doc.end_item(Some(Action::View(i)));
        }
        return doc;
    }

    let frame = Style::new().fg(t.dim);
    for (r, row_photos) in photos.chunks(cols).enumerate() {
        let top = doc.len();
        let first = r * cols;
        let captions: Vec<Vec<Line<'static>>> = row_photos
            .iter()
            .map(|p| caption_lines(p.caption, tile_w, t))
            .collect();
        let caption_h = captions.iter().map(Vec::len).max().unwrap_or(0);

        for row in 0..img_h + 2 + caption_h {
            let mut spans: Vec<Span<'static>> = Vec::new();
            for (k, caption) in captions.iter().enumerate() {
                if k > 0 {
                    spans.push(Span::raw(" ".repeat(GAP)));
                }
                if row == 0 {
                    let label = format!("─ {} ", first + k + 1);
                    let rest = inner_w.saturating_sub(label.width());
                    spans.push(Span::styled(
                        format!("╭{label}{}╮", "─".repeat(rest)),
                        frame,
                    ));
                } else if row <= img_h {
                    spans.push(Span::styled(format!("│{}│", " ".repeat(inner_w)), frame));
                } else if row == img_h + 1 {
                    spans.push(Span::styled(format!("╰{}╯", "─".repeat(inner_w)), frame));
                } else {
                    let line = caption.get(row - img_h - 2).cloned().unwrap_or_default();
                    let pad = tile_w.saturating_sub(line.width());
                    spans.extend(line.spans);
                    spans.push(Span::raw(" ".repeat(pad)));
                }
            }
            doc.line(Line::from(spans));
        }

        for k in 0..row_photos.len() {
            let i = first + k;
            let x = (k * (tile_w + GAP)) as u16;
            doc.framed_item(top, top + img_h + 2, x, tile_w as u16, Action::View(i));
            doc.image(DocImage {
                photo: i,
                row: top + 1,
                x: x + 1,
                w: inner_w as u16,
                h: img_h as u16,
            });
        }
        doc.blank();
    }
    doc
}

/// 1, 2 or 3 columns depending on the width, then evened out so the last row
/// is not nearly empty (4 photos: 2 × 2 rather than 3 + 1).
fn columns(width: usize, photos: usize) -> usize {
    let max = if width >= 150 {
        3
    } else if width >= 72 {
        2
    } else {
        1
    };
    let max = max.min(photos.max(1));
    let rows = photos.div_ceil(max).max(1);
    photos.div_ceil(rows).clamp(1, max)
}

/// The caption wrapped to `width`, at most [`CAPTION_LINES`] lines (with `…`
/// if cut).
fn caption_lines(caption: &str, width: usize, t: &Theme) -> Vec<Line<'static>> {
    let style = Style::new().fg(t.fg);
    let mut lines = wrap_spans(
        &[Span::styled(caption.to_string(), style)],
        width.saturating_sub(1).max(1),
        &[],
        &[],
    );
    if lines.len() > CAPTION_LINES {
        lines.truncate(CAPTION_LINES);
        if let Some(last) = lines.last_mut() {
            last.spans.push(Span::styled("…", Style::new().fg(t.dim)));
        }
    }
    lines
}

/// The viewer: covers the page body with one photo, as large as fits, its
/// caption, and previous / next / close controls. The photo can be zoomed
/// (`zoom.rs`); the title then shows by how much.
pub fn draw_viewer(buf: &mut Buffer, body: Rect, app: &mut App, t: &Theme) {
    let photos = gallery::gallery_photos();
    let Some(i) = app.viewer.filter(|&i| i < photos.len()) else {
        app.viewer = None;
        app.viewer_box = None;
        return;
    };
    let n = photos.len();
    let photo = &photos[i];
    let cell_aspect = app.cell_aspect();

    Clear.render(body, buf);
    buf.set_style(body, Style::new().bg(t.bg).fg(t.fg));
    app.add_hit(body, Action::Dismiss);
    app.photo_slots.clear();

    let mut title = vec![
        Span::styled(
            " photo ",
            Style::new().fg(t.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("{}/{n} ", i + 1), Style::new().fg(t.dim)),
    ];
    if app.zoom.is_zoomed() {
        title.push(Span::styled(
            format!("· {:.1}× ", app.zoom.scale),
            Style::new().fg(t.dim),
        ));
    }
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.accent))
        .title(Line::from(title));
    let inner = block.inner(body);
    block.render(body, buf);
    if inner.width < 6 || inner.height < 4 {
        app.viewer_box = None;
        return;
    }

    let caption = caption_lines(photo.caption, inner.width as usize - 2, t);
    let [img_area, _, caption_area, nav_area] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(caption.len() as u16),
        Constraint::Length(1),
    ])
    .areas(inner);
    let img_area = img_area.inner(Margin::new(1, 0));

    let rect = gallery::fit(img_area, photo.aspect(), cell_aspect);
    // At a new size (the window was resized or turned) the photo starts
    // unzoomed: the zoom was relative to the old one.
    if app.viewer_box.is_some_and(|b| b != (rect, img_area)) {
        app.zoom = Zoom::NONE;
    }
    app.viewer_box = Some((rect, img_area));
    app.photo_clip = img_area;
    app.photo_slots.push(slot(i, rect, false));
    // Download the neighbours too, so stepping through is instant.
    for j in [(i + 1) % n, (i + n - 1) % n] {
        if j != i {
            let r = gallery::fit(img_area, photos[j].aspect(), cell_aspect);
            app.photo_slots.push(slot(j, r, true));
        }
    }
    // Zoomed in, the photo fills the image area.
    let photo_area = if app.zoom.is_zoomed() { img_area } else { rect };
    app.add_hit(photo_area, Action::PhotoClick);

    for (k, line) in caption.iter().enumerate() {
        let w = (line.width() as u16).min(caption_area.width);
        let x = caption_area.x + (caption_area.width - w) / 2;
        buf.set_line(x, caption_area.y + k as u16, line, w);
    }

    // ‹ prev            esc close            next ›
    let buttons: [(&str, Action, Constraint); 3] = [
        (" ‹ prev ", Action::ViewStep(-1), Constraint::Fill(1)),
        (" esc close ", Action::CloseViewer, Constraint::Fill(1)),
        (" next › ", Action::ViewStep(1), Constraint::Fill(1)),
    ];
    let cells = Layout::horizontal(buttons.iter().map(|b| b.2)).split(nav_area);
    for (k, (label, action, _)) in buttons.into_iter().enumerate() {
        if n < 2 && k != 1 {
            continue;
        }
        let cell = cells[k];
        let w = (label.width() as u16).min(cell.width);
        let x = match k {
            0 => cell.x,
            1 => cell.x + (cell.width - w) / 2,
            _ => cell.right() - w,
        };
        let r = Rect::new(x, cell.y, w, 1);
        let style = if app.is_hovered(r) {
            Style::new().fg(t.bg).bg(t.accent)
        } else {
            Style::new().fg(t.accent)
        };
        buf.set_stringn(x, cell.y, label, w as usize, style);
        app.add_hit(r, action);
    }
}

fn slot(photo: usize, r: Rect, prefetch: bool) -> PhotoSlot {
    PhotoSlot {
        photo,
        x: r.x,
        y: r.y as i32,
        w: r.width,
        h: r.height,
        prefetch,
    }
}

/// Starts (or advances) the reveal of every photo on screen this frame.
pub fn update_reveal(app: &mut App, elapsed_ms: f32) {
    if app.viewer.is_some() {
        return; // no reveal in the viewer
    }
    let clip = app.photo_clip;
    let dt = elapsed_ms;
    for slot in app.photo_slots.iter().filter(|s| !s.prefetch) {
        let on_screen = slot.y + (slot.h as i32) > clip.y as i32 && slot.y < clip.bottom() as i32;
        if let (true, Some(reveal)) = (on_screen, app.photo_reveal.get_mut(slot.photo)) {
            // A photo that just appeared counts the time since the previous
            // frame too: it was due from the moment of the click or key press.
            *reveal = Some(reveal.unwrap_or(0.0) + dt);
        }
    }
}

/// Draws the character-art preview of every photo shown this frame, at its
/// current level of detail, inside `clip`.
pub fn paint_photos(buf: &mut Buffer, app: &App, clip: Rect) {
    let photos = gallery::photos();
    let cell_aspect = app.cell_aspect();
    for slot in app.photo_slots.iter().filter(|s| !s.prefetch) {
        if let Some(photo) = photos.get(slot.photo) {
            let level = gallery::detail_level(app.reveal_ms(slot.photo).unwrap_or(0.0));
            gallery::paint(buf, slot, clip, photo, cell_aspect, level);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::NORD;

    fn ctx(width: u16) -> Ctx {
        Ctx {
            width,
            theme: &NORD,
            cell_aspect: 0.5,
        }
    }

    #[test]
    fn columns_are_balanced() {
        assert_eq!(columns(60, 4), 1);
        assert_eq!(columns(100, 4), 2);
        assert_eq!(columns(200, 4), 2, "2 × 2, not 3 + 1");
        assert_eq!(columns(200, 5), 3);
        assert_eq!(columns(200, 1), 1);
        assert_eq!(columns(200, 0), 1);
    }

    #[test]
    fn every_photo_gets_a_framed_tile_and_an_image_region() {
        let n = gallery::gallery_photos().len();
        for width in [20, 44, 80, 120, 200] {
            let doc = build(&ctx(width));
            assert_eq!(doc.items.len(), n, "width {width}");
            assert_eq!(doc.images.len(), n, "width {width}");
            assert!(
                doc.lines.iter().all(|l| l.width() <= width as usize),
                "width {width}"
            );
            for (item, img) in doc.items.iter().zip(&doc.images) {
                let (x, w) = item.frame.expect("framed");
                // The image sits just inside the frame.
                assert_eq!((img.x, img.w), (x + 1, w - 2));
                assert_eq!(
                    (img.row, img.row + img.h as usize),
                    (item.start + 1, item.end - 1)
                );
            }
        }
    }

    #[test]
    fn only_photos_on_screen_start_revealing() {
        let mut app = App::new(0, true, true);
        app.photo_reveal = vec![None, None, None];
        app.photo_clip = Rect::new(0, 5, 80, 20);
        let at = |photo, y| PhotoSlot {
            photo,
            x: 0,
            y,
            w: 10,
            h: 6,
            prefetch: false,
        };
        app.photo_slots = vec![
            at(0, 2),
            at(1, 30),
            PhotoSlot {
                prefetch: true,
                ..at(2, 6)
            },
        ];
        update_reveal(&mut app, 16.0);
        assert_eq!(app.photo_reveal, vec![Some(16.0), None, None]);
        update_reveal(&mut app, 16.0);
        assert_eq!(app.photo_reveal[0], Some(32.0));
        // Not in the viewer.
        app.viewer = Some(0);
        update_reveal(&mut app, 16.0);
        assert_eq!(app.photo_reveal[0], Some(32.0));
    }

    #[test]
    fn long_captions_are_cut_to_two_lines() {
        let lines = caption_lines(&"word ".repeat(40), 20, &NORD);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].spans.last().unwrap().content == "…");
        assert!(lines.iter().all(|l| l.width() <= 20));
    }
}
