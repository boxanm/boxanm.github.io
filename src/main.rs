//! Terminal-style personal website, rendered with Ratatui in the browser via
//! Ratzilla's WebGL2 backend.

mod app;
mod content;
mod gallery;
mod kinetic;
mod layer;
mod overlay;
mod snow;
mod theme;
mod ui;
mod web;
mod zoom;

use std::{cell::RefCell, error::Error, rc::Rc};

use ratzilla::{
    WebRenderer,
    backend::{
        cell_sized::CellSized,
        webgl2::{FontAtlasConfig, SelectionMode, WebGl2Backend, WebGl2BackendOptions},
    },
    ratatui::Terminal,
};

use crate::app::App;

/// System monospace fonts, in order of preference. Nothing is downloaded.
const FONTS: &[&str] = &[
    "JetBrains Mono",
    "SF Mono",
    "Menlo",
    "Cascadia Mono",
    "Consolas",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "monospace",
];

fn main() -> Result<(), Box<dyn Error>> {
    std::panic::set_hook(Box::new(console_error_panic_hook::hook));

    let motion = !web::prefers_reduced_motion();
    // A saved choice wins; otherwise follow the system's light/dark setting.
    let theme_idx = web::load("theme")
        .and_then(|name| theme::index_of(&name))
        .unwrap_or(if web::prefers_light() {
            theme::LIGHT
        } else {
            theme::DARK
        });
    let snow_on = web::load("snow").map_or(motion, |v| v == "on");
    let mut initial = App::new(theme_idx, snow_on, motion);
    initial.tab = web::tab_from_hash().unwrap_or(0);
    let app = Rc::new(RefCell::new(initial));
    web::apply_page_theme(&app.borrow());

    let font_px = match web::viewport_width() {
        w if w < 480.0 => 13.0,
        w if w < 1000.0 => 15.0,
        w if w < 1800.0 => 16.0,
        _ => 18.0,
    };
    // The same font for the main terminal and the scroll layer.
    let options = || {
        WebGl2BackendOptions::new()
            .font_atlas_config(FontAtlasConfig::dynamic(FONTS, font_px))
            .canvas_padding_color(app.borrow().theme().bg)
            .disable_auto_css_resize()
    };
    let backend = WebGl2Backend::new_with_options(
        options()
            .grid_id(web::TERM_ID)
            .enable_mouse_selection_with_mode(SelectionMode::Linear),
    )?;
    let (cell_w, cell_h) = backend.cell_size_css_px();
    web::snap_canvas_to_cells(cell_w, cell_h);
    app.borrow_mut().cell_px = (cell_w, cell_h);
    let mut terminal = Terminal::new(backend)?;
    let mut scroll_layer = layer::ScrollLayer::new(options(), (cell_w, cell_h));
    let mut photos = overlay::Overlay::new(cell_w, cell_h);

    terminal.on_mouse_event({
        let app = app.clone();
        move |ev| {
            let cmd = app.borrow_mut().on_mouse(&ev);
            if let Some(cmd) = cmd {
                web::exec(cmd, &app.borrow());
            }
        }
    })?;
    web::install_input(app.clone());

    let mut last = web::now_ms();
    let mut shown_tab = usize::MAX;
    terminal.draw_web(move |frame| {
        let now = web::now_ms();
        // Capped so a long pause (hidden tab) does not skip animations, but high
        // enough that slow devices still finish them in about real time.
        let dt = (now - last).clamp(0.0, 250.0);
        let mut app = app.borrow_mut();
        // The photo reveal runs on real time, so it takes as long on a slow
        // device as on a fast one.
        app.frame_ms = (now - last).max(0.0) as f32;
        last = now;

        app.tick(dt);
        if app.snow_on {
            app.snow.update(dt as f32 / 1000.0, frame.area());
        }
        let page = ui::draw(frame, &mut app, dt as u32);
        let offset = scroll_layer.as_mut().map_or(0.0, |layer| {
            layer.sync(&app, page.as_ref());
            layer.offset()
        });
        if let Some(photos) = photos.as_mut() {
            photos.sync(&app, offset);
        }

        if app.tab != shown_tab {
            shown_tab = app.tab;
            web::set_hash(app.tab);
        }

        let pointer = app.hover_is_clickable();
        if pointer != app.pointer_shown {
            app.pointer_shown = pointer;
            web::set_pointer(pointer);
        }
    });
    Ok(())
}
