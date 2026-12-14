//! Screen layout: window chrome, tab bar, page body, status line, help popup.

pub mod about;
pub mod doc;
pub mod gallery;
pub mod publications;
pub mod timeline;

use ratzilla::ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Margin, Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Paragraph, Widget, Wrap},
};
use tachyonfx::{Duration, Interpolation, Motion, fx};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{Action, App, GALLERY_TAB, TAB_COUNT, TABS},
    content,
    theme::{DARK, THEMES, Theme},
};

/// Size and theme available to a page builder.
pub struct Ctx {
    /// Text width (excluding gutter and scrollbar).
    pub width: u16,
    pub theme: &'static Theme,
    /// Width / height of one terminal cell (for drawing photos to scale).
    pub cell_aspect: f64,
}

/// Draws the whole screen. Returns the page shown in the body (for the
/// scroll layer), if any.
pub fn draw(f: &mut Frame, app: &mut App, dt_ms: u32) -> Option<doc::Doc> {
    app.hits.clear();
    app.photo_slots.clear();
    let theme = app.theme();
    let area = f.area();
    app.screen = area;
    let buf = f.buffer_mut();
    buf.set_style(area, Style::new().bg(theme.bg).fg(theme.fg));

    if area.width < 24 || area.height < 8 {
        app.body_area = Rect::default();
        Paragraph::new("window too small ❄")
            .style(Style::new().fg(theme.dim))
            .wrap(Wrap { trim: true })
            .render(area, buf);
        return None;
    }

    let [main, status] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
    draw_window(buf, main, app, theme);

    let inner = main.inner(Margin::new(1, 1));
    let [tabs, _sep, body] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(inner);
    draw_tabs(buf, tabs, app, theme);

    let body = body.inner(Margin::new(1, 0));
    app.body_area = body;
    let ctx = Ctx {
        width: body.width.saturating_sub(doc::GUTTER + 2),
        theme,
        cell_aspect: app.cell_aspect(),
    };
    let page = match TABS[app.tab].0 {
        "publications" => publications::build(&ctx),
        "gallery" => gallery::build(&ctx),
        _ => about::build(&ctx),
    };
    doc::render_doc(buf, body, &page, app, theme);
    if app.tab == GALLERY_TAB && app.viewer.is_some() {
        gallery::draw_viewer(buf, body, app, theme);
    } else {
        app.viewer_box = None;
    }
    gallery::update_reveal(app, app.frame_ms);
    gallery::paint_photos(buf, app, app.photo_clip);

    draw_status(buf, status, app, theme);

    if app.snow_on {
        app.snow.render(buf, area, theme);
    }
    if app.help {
        draw_help(buf, area, app, theme);
    }

    run_effects(buf, area, body, app, theme, dt_ms);
    Some(page)
}

/// The cells of the scroll layer (`layer.rs`): the page body's text and
/// gutter columns (not the scrollbar), one row taller than the body.
pub fn scroll_layer_area(body: Rect) -> Rect {
    Rect::new(
        body.x,
        body.y,
        body.width.saturating_sub(1),
        body.height.saturating_add(1),
    )
}

/// Draws the scroll layer: `page` from the current scroll row, one row more
/// than the body shows, with its photo previews and snow, into `buf`, whose
/// top-left cell is the body's.
pub fn draw_scroll_layer(buf: &mut Buffer, app: &App, page: &doc::Doc) {
    let theme = app.theme();
    let body = app.body_area;
    let area = scroll_layer_area(body);
    if area.is_empty() {
        return;
    }
    let mut layer = Buffer::empty(area);
    layer.set_style(area, Style::new().bg(theme.bg).fg(theme.fg));
    doc::paint_doc(&mut layer, body, page, app, theme, area.height as usize);
    let photo_clip = Rect {
        height: area.height,
        ..app.photo_clip
    };
    gallery::paint_photos(&mut layer, app, photo_clip);
    if app.snow_on {
        app.snow.render(&mut layer, app.screen, theme);
    }
    for y in 0..area.height {
        for x in 0..area.width {
            if let Some(cell) = buf.cell_mut(Position::new(x, y)) {
                *cell = layer[(area.x + x, area.y + y)].clone();
            }
        }
    }
}

fn draw_window(buf: &mut Buffer, area: Rect, app: &mut App, t: &Theme) {
    let path = TABS[app.tab].0;
    let title = Line::from(vec![
        Span::styled("─ ", Style::new().fg(t.dim)),
        Span::styled(
            content::USER_AT_HOST,
            Style::new().fg(t.accent3).add_modifier(Modifier::BOLD),
        ),
        Span::styled(":", Style::new().fg(t.dim)),
        Span::styled(format!("~/{path}"), Style::new().fg(t.accent)),
        Span::raw(" "),
    ]);
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.dim))
        .title(title)
        .render(area, buf);

    draw_mode_switch(buf, area, app, t);

    // Separator under the tab bar, joined to the border.
    if area.height > 3 {
        let y = area.y + 2;
        let line = format!("├{}┤", "─".repeat(area.width.saturating_sub(2) as usize));
        buf.set_string(area.x, y, line, Style::new().fg(t.dim));
    }
}

/// Dark/light switch on the right of the title bar: ` ☾ dark  ☼ light `.
/// The active mode is highlighted; clicking the other one switches to it.
/// On narrow screens only the icons are shown.
fn draw_mode_switch(buf: &mut Buffer, area: Rect, app: &mut App, t: &Theme) {
    let labels: Vec<String> = THEMES
        .iter()
        .map(|th| {
            if area.width >= 64 {
                format!(" {} {} ", th.icon, th.mode)
            } else {
                format!(" {} ", th.icon)
            }
        })
        .collect();
    let total: u16 = labels.iter().map(|l| l.width() as u16).sum::<u16>() + 2;
    if area.width < total + 30 {
        return;
    }
    let mut x = area.right() - total - 2;
    buf.set_string(x, area.y, " ", Style::new());
    x += 1;
    for (i, label) in labels.iter().enumerate() {
        let w = label.width() as u16;
        let r = Rect::new(x, area.y, w, 1);
        let style = if i == app.theme_idx {
            Style::new()
                .fg(t.bg)
                .bg(t.accent)
                .add_modifier(Modifier::BOLD)
        } else if app.is_hovered(r) {
            Style::new().fg(t.fg).bg(t.surface)
        } else {
            Style::new().fg(t.dim)
        };
        buf.set_string(x, area.y, label, style);
        app.add_hit(r, Action::SetTheme(i));
        x += w;
    }
    buf.set_string(x, area.y, " ", Style::new());
}

/// Marker in front of every tab name.
const TAB_DOT: &str = "•";

fn draw_tabs(buf: &mut Buffer, area: Rect, app: &mut App, t: &Theme) {
    // Pick the most descriptive layout that fits: full names, short names,
    // dots only (active tab named), or ‹ prev / next › arrows.
    let width_with = |label: &dyn Fn(usize) -> String| -> u16 {
        (0..TAB_COUNT).map(|i| label(i).width() as u16 + 1).sum()
    };
    let full = |i: usize| format!(" {TAB_DOT} {} ", TABS[i].0);
    let short = |i: usize| format!(" {TAB_DOT} {} ", TABS[i].1);
    let active = app.tab;
    let dots = move |i: usize| {
        if i == active {
            full(i)
        } else {
            format!(" {TAB_DOT} ")
        }
    };
    let label: Option<&dyn Fn(usize) -> String> = if width_with(&full) <= area.width {
        Some(&full)
    } else if width_with(&short) <= area.width {
        Some(&short)
    } else if width_with(&dots) <= area.width {
        Some(&dots)
    } else {
        None
    };

    let Some(label) = label else {
        // Arrows: ‹ • publications ›
        let i = app.tab;
        let text = full(i);
        let mut x = area.x;
        buf.set_string(x, area.y, " ‹ ", Style::new().fg(t.accent));
        app.add_hit(
            Rect::new(x, area.y, 3, 1),
            Action::Tab((i + TAB_COUNT - 1) % TAB_COUNT),
        );
        x += 3;
        buf.set_string(
            x,
            area.y,
            &text,
            Style::new()
                .fg(t.bg)
                .bg(t.accent)
                .add_modifier(Modifier::BOLD),
        );
        x += text.width() as u16;
        buf.set_string(x, area.y, " › ", Style::new().fg(t.accent));
        app.add_hit(
            Rect::new(x, area.y, 3, 1).intersection(area),
            Action::Tab((i + 1) % TAB_COUNT),
        );
        return;
    };

    let mut x = area.x;
    for i in 0..TAB_COUNT {
        let text = label(i);
        let w = text.width() as u16;
        let r = Rect::new(x, area.y, w, 1).intersection(area);
        if r.is_empty() {
            break;
        }
        if i == app.tab {
            buf.set_stringn(
                x,
                area.y,
                &text,
                r.width as usize,
                Style::new()
                    .fg(t.bg)
                    .bg(t.accent)
                    .add_modifier(Modifier::BOLD),
            );
        } else {
            let bg = if app.is_hovered(r) { t.surface } else { t.bg };
            // The dot in the accent color, the name in the text color.
            let name = text.strip_prefix(&format!(" {TAB_DOT}")).unwrap_or(&text);
            let line = Line::from(vec![
                Span::styled(format!(" {TAB_DOT}"), Style::new().fg(t.accent3).bg(bg)),
                Span::styled(name.to_string(), Style::new().fg(t.fg).bg(bg)),
            ]);
            buf.set_line(x, area.y, &line, r.width);
        }
        app.add_hit(r, Action::Tab(i));
        x += w + 1;
    }
}

fn draw_status(buf: &mut Buffer, area: Rect, app: &mut App, t: &Theme) {
    buf.set_style(area, Style::new().bg(t.surface).fg(t.dim));

    // Left: mode + page.
    let viewer = app.viewer.filter(|_| app.tab == GALLERY_TAB);
    let mode = if app.help {
        " HELP "
    } else if viewer.is_some() {
        " VIEW "
    } else {
        " NORMAL "
    };
    let mut x = area.x;
    buf.set_string(
        x,
        area.y,
        mode,
        Style::new()
            .fg(t.bg)
            .bg(t.accent3)
            .add_modifier(Modifier::BOLD),
    );
    x += mode.width() as u16;
    if area.width >= 70 {
        let page = format!(" {} ", TABS[app.tab].0);
        buf.set_string(x, area.y, &page, Style::new().fg(t.fg).bg(t.surface));
        x += page.width() as u16;
    }

    // Right: scroll position like vim's ruler (photo number in the viewer).
    let pos = if let Some(i) = viewer {
        format!("{}/{}", i + 1, app.photo_count)
    } else if app.max_scroll == 0 {
        "All".to_string()
    } else if app.scroll[app.tab] == 0 {
        "Top".to_string()
    } else if app.scroll[app.tab] >= app.max_scroll {
        "Bot".to_string()
    } else {
        format!("{}%", app.scroll[app.tab] * 100 / app.max_scroll)
    };
    let pos = format!(" {pos:>3} ");
    let pos_w = pos.width() as u16;
    let right_x = area.right().saturating_sub(pos_w);
    buf.set_string(
        right_x,
        area.y,
        &pos,
        Style::new()
            .fg(t.bg)
            .bg(t.accent)
            .add_modifier(Modifier::BOLD),
    );

    // Middle: as many hints as fit, picked by priority (clickable ones first,
    // so touch users keep them on narrow screens), shown in a fixed order.
    let select = !app.item_actions.is_empty();
    // What `t` switches to.
    let other_mode = if app.theme_idx == DARK {
        "☼ light"
    } else {
        "☾ dark"
    };
    let open = if app.tab == GALLERY_TAB {
        "view"
    } else {
        "open"
    };
    let hints: [(&str, &str, Option<Action>, u8); 6] = if viewer.is_some() {
        [
            ("←→", "photos", None, 3),
            ("esc", "close", Some(Action::CloseViewer), 0),
            ("", "", None, u8::MAX),
            ("t", other_mode, Some(Action::ToggleTheme), 2),
            ("s", "snow", Some(Action::ToggleSnow), 4),
            ("?", "help", Some(Action::ToggleHelp), 1),
        ]
    } else {
        [
            ("←→", "tabs", None, 3),
            ("j/k", if select { "select" } else { "scroll" }, None, 4),
            ("⏎", open, None, 5),
            ("t", other_mode, Some(Action::ToggleTheme), 1),
            ("s", "snow", Some(Action::ToggleSnow), 2),
            ("?", "help", Some(Action::ToggleHelp), 0),
        ]
    };
    let width_of =
        |(k, l, _, _): &(&str, &str, Option<Action>, u8)| (k.width() + l.width() + 3) as u16;
    let mut budget = right_x.saturating_sub(x + 1);
    let mut order: Vec<usize> = (0..hints.len()).collect();
    order.sort_by_key(|&i| hints[i].3);
    let mut shown = [false; 6];
    for i in order {
        if hints[i].0.is_empty() || (viewer.is_none() && !select && i == 2) {
            continue; // "⏎ open" only matters on pages with links
        }
        let w = width_of(&hints[i]);
        if w <= budget {
            shown[i] = true;
            budget -= w;
        }
    }
    x += 1;
    for (i, h) in hints.iter().enumerate() {
        if !shown[i] {
            continue;
        }
        let w = width_of(h);
        let r = Rect::new(x, area.y, w, 1);
        let hovered = h.2.is_some() && app.is_hovered(r);
        let (kfg, lfg, bg) = if hovered {
            (t.bg, t.bg, t.accent)
        } else {
            (t.accent, t.dim, t.surface)
        };
        let line = Line::from(vec![
            Span::styled(
                format!(" {}", h.0),
                Style::new().fg(kfg).bg(bg).add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" {} ", h.1), Style::new().fg(lfg).bg(bg)),
        ]);
        buf.set_line(x, area.y, &line, w);
        if let Some(action) = &h.2 {
            app.add_hit(r, action.clone());
        }
        x += w;
    }
}

fn draw_help(buf: &mut Buffer, area: Rect, app: &mut App, t: &Theme) {
    let rows: &[(&str, &str)] = &[
        ("", "navigation"),
        ("1 – 3", "jump to a page"),
        ("← → / h l", "previous / next page"),
        ("Tab ⇧Tab", "next / previous page"),
        ("↑ ↓ / j k", "scroll, or select an entry"),
        ("PgUp PgDn", "page up / down"),
        ("g G", "top / bottom"),
        ("⏎ / o", "open selected link / photo"),
        ("", "photo viewer"),
        ("← → / h l", "previous / next photo"),
        ("esc", "back to the gallery"),
        ("", "appearance"),
        ("t", "toggle dark ☾ / light ☼"),
        ("s", "toggle snowfall"),
        ("", "mouse & touch"),
        ("click", "tabs, links, entries, photos"),
        ("wheel", "scroll"),
        ("swipe", "photos (viewer)"),
        ("pinch", "zoom a photo"),
        ("double tap", "zoom in / out (viewer)"),
    ];
    let w = 46.min(area.width.saturating_sub(2));
    let h = (rows.len() as u16 + 4).min(area.height.saturating_sub(2));
    let popup = Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    );
    Clear.render(popup, buf);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.accent))
        .style(Style::new().bg(t.surface).fg(t.fg))
        .title(Line::from(" keys ").style(Style::new().fg(t.accent).add_modifier(Modifier::BOLD)))
        .title_bottom(
            Line::from(" esc / ? to close ")
                .right_aligned()
                .style(Style::new().fg(t.dim)),
        );
    let inner = block.inner(popup);
    block.render(popup, buf);
    let lines: Vec<Line> = rows
        .iter()
        .map(|(k, d)| {
            if k.is_empty() {
                Line::from(Span::styled(
                    format!(" {d}"),
                    Style::new().fg(t.accent2).add_modifier(Modifier::BOLD),
                ))
            } else {
                Line::from(vec![
                    Span::styled(format!("   {k:<12}"), Style::new().fg(t.accent)),
                    Span::styled(d.to_string(), Style::new().fg(t.fg)),
                ])
            }
        })
        .collect();
    Paragraph::new(lines).render(inner.inner(Margin::new(1, 1)), buf);
    // Any click closes the popup.
    app.add_hit(area, Action::ToggleHelp);
}

fn run_effects(buf: &mut Buffer, area: Rect, body: Rect, app: &mut App, t: &Theme, dt_ms: u32) {
    if !app.booted {
        app.booted = true;
        if app.motion {
            app.boot_fx = Some(fx::parallel(&[
                fx::coalesce((1100, Interpolation::QuadOut)),
                fx::fade_from_fg(t.bg, (900, Interpolation::QuadOut)),
            ]));
        }
    }
    if let Some(dir) = app.pending_tab_fx.take()
        && app.motion
    {
        let motion = if dir > 0 {
            Motion::LeftToRight
        } else {
            Motion::RightToLeft
        };
        app.tab_fx = Some(fx::sweep_in(
            motion,
            12,
            0,
            t.bg,
            (280, Interpolation::QuadOut),
        ));
    }
    let dt = Duration::from_millis(dt_ms);
    if let Some(effect) = app.tab_fx.as_mut() {
        effect.process(dt, buf, body);
        if effect.done() {
            app.tab_fx = None;
        }
    }
    if let Some(effect) = app.boot_fx.as_mut() {
        effect.process(dt, buf, area);
        if effect.done() {
            app.boot_fx = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use ratzilla::ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::app::TAB_COUNT;

    fn render(app: &mut App, w: u16, h: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| {
            draw(f, app, 16);
        })
        .unwrap();
        let buf = term.backend().buffer();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn every_page_renders_at_every_size() {
        for (w, h) in [
            (10, 4),
            (24, 8),
            (30, 12),
            (44, 30),
            (60, 20),
            (80, 24),
            (120, 40),
            (240, 70),
        ] {
            for tab in 0..TAB_COUNT {
                for (help, viewer) in [
                    (false, None),
                    (true, None),
                    (false, Some(0)),
                    (false, Some(99)),
                ] {
                    let mut app = App::new(0, true, true);
                    app.tab = tab;
                    app.help = help;
                    app.viewer = viewer;
                    app.snow.update(0.5, Rect::new(0, 0, w, h));
                    render(&mut app, w, h);
                    // Scroll to the bottom and render again.
                    app.scroll[tab] = usize::MAX;
                    app.selected[tab] = usize::MAX;
                    app.follow_selection = true;
                    render(&mut app, w, h);
                }
            }
        }
    }

    #[test]
    fn tabs_are_marked_with_dots_not_numbers() {
        // Full names, short names, dots only (active tab named), arrows.
        for (w, tab, expected) in [
            (80, 0, " • about   • publications   • gallery "),
            (30, 0, " • about   • pubs   • pics "),
            (26, 0, " • about   •   • "),
            (24, 1, " ‹  • publications  › "),
        ] {
            let mut app = App::new(0, false, false);
            app.tab = tab;
            let screen = render(&mut app, w, 12);
            let tabs = screen.lines().nth(1).unwrap();
            assert!(tabs.contains(expected), "width {w}: {tabs:?}");
            assert!(!tabs.contains(|c: char| c.is_ascii_digit()), "{tabs:?}");
        }
    }

    #[test]
    fn scroll_layer_shows_the_body_and_the_next_row() {
        for tab in 0..TAB_COUNT {
            let (w, h) = (60, 20);
            let mut app = App::new(0, false, false);
            app.tab = tab;
            app.scroll[tab] = 3;
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            let mut page = None;
            term.draw(|f| page = draw(f, &mut app, 16)).unwrap();
            let page = page.expect("a page");
            let screen = term.backend().buffer().clone();
            let area = scroll_layer_area(app.body_area);
            let mut layer = Buffer::empty(Rect::new(0, 0, area.width, area.height));
            draw_scroll_layer(&mut layer, &app, &page);
            // Row for row what the main canvas shows under it...
            for y in 0..area.height - 1 {
                for x in 0..area.width {
                    let (main, top) = (&screen[(area.x + x, area.y + y)], &layer[(x, y)]);
                    assert_eq!(main.symbol(), top.symbol(), "tab {tab}: {x},{y}");
                    assert_eq!((main.fg, main.bg), (top.fg, top.bg), "tab {tab}: {x},{y}");
                }
            }
            // ...and the next row of the page below it (where it has text:
            // photo previews fill its blanks).
            let row = 3 + area.height as usize - 1;
            let expected: Vec<String> = page.lines[row]
                .spans
                .iter()
                .flat_map(|s| s.content.chars().map(String::from).collect::<Vec<_>>())
                .collect();
            assert!(expected.iter().any(|c| c != " "), "tab {tab}: blank row");
            for (i, c) in expected.iter().enumerate().filter(|(_, c)| *c != " ") {
                let x = doc::GUTTER + i as u16;
                assert_eq!(layer[(x, area.height - 1)].symbol(), c, "tab {tab}: {x}");
            }
        }
    }

    /// `cargo test print_pages -- --ignored --nocapture` dumps every page as text.
    #[test]
    #[ignore]
    fn print_pages() {
        let (w, h) = (
            std::env::var("W")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(110),
            std::env::var("H")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(36),
        );
        for tab in 0..TAB_COUNT {
            let mut app = App::new(0, false, false);
            app.tab = tab;
            println!("{}\n", render(&mut app, w, h));
        }
    }
}
