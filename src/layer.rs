//! Smooth touch scrolling. The terminal grid can only move text by whole
//! rows, which looks jerky under a slowly moving finger. So while the page
//! is between two rows (a finger or a glide is moving it, see
//! `App::scroll_frac`), the page body is drawn on a second terminal canvas,
//! one row taller than the body, laid exactly over it and moved up by the
//! part-row, rounded to device pixels.
//!
//! The page always comes to rest on a row. The layer is then hidden, and the
//! main canvas, identical there, shows through. Clicks, hovering, the help
//! popup, the photo viewer and the animations therefore only ever deal with
//! the main canvas.

use ratzilla::{
    backend::{
        cell_sized::CellSized,
        webgl2::{WebGl2Backend, WebGl2BackendOptions},
    },
    ratatui::{Terminal, layout::Rect},
};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

use crate::{
    app::App,
    ui::{self, doc::Doc},
    web::TERM_ID,
};

/// Id of the element holding the layer's canvas (created here).
const LAYER_ID: &str = "scroll";

pub struct ScrollLayer {
    /// `#scroll`: positioned over the page body, clips the canvas.
    root: HtmlElement,
    canvas: HtmlElement,
    term: Element,
    /// The main terminal's canvas, which the layer lines up with.
    main: Element,
    terminal: Terminal<WebGl2Backend>,
    /// Cell size in CSS px.
    cell: (f64, f64),
    /// Cells covered, as drawn last (the canvas is one row taller).
    cells: Rect,
    root_box: [f64; 4],
    shown: bool,
    /// Current upward shift of the canvas, in CSS px.
    offset: f64,
    /// Drawn at least once (its glyphs are rasterized and cached).
    warmed: bool,
}

impl ScrollLayer {
    /// A layer drawn with `options` (the main terminal's font), whose cells
    /// must be exactly `cell` CSS px like the main terminal's.
    pub fn new(options: WebGl2BackendOptions, cell: (f32, f32)) -> Option<Self> {
        let doc = web_sys::window()?.document()?;
        let term = doc.get_element_by_id(TERM_ID)?;
        let main = term.query_selector(":scope > canvas").ok()??;
        let root: HtmlElement = doc.create_element("div").ok()?.dyn_into().ok()?;
        root.set_id(LAYER_ID);
        // The renderer needs a canvas of at least one cell from the start:
        // a few cells until the first frame sizes it to the page body.
        let (w, h) = ((cell.0 * 8.0).ceil() as u32, (cell.1 * 4.0).ceil() as u32);
        place(&root, [0.0, 0.0, w as f64, h as f64]);
        term.append_child(&root).ok()?;
        let built = WebGl2Backend::new_with_options(options.grid_id(LAYER_ID).size((w, h)))
            .ok()
            .filter(|b| b.cell_size_css_px() == cell)
            .and_then(|backend| Terminal::new(backend).ok());
        let canvas = root
            .query_selector("canvas")
            .ok()
            .flatten()
            .and_then(|c| c.dyn_into::<HtmlElement>().ok());
        let (Some(terminal), Some(canvas)) = (built, canvas) else {
            // Without it, touch scrolling still works, a row at a time.
            root.remove();
            return None;
        };
        for (prop, v) in [("width", w), ("height", h)] {
            let _ = canvas.style().set_property(prop, &format!("{v}px"));
        }
        Some(Self {
            root,
            canvas,
            term,
            main,
            terminal,
            cell: (cell.0 as f64, cell.1 as f64),
            cells: Rect::default(),
            root_box: [f64::NAN; 4],
            shown: false,
            offset: f64::NAN,
            warmed: false,
        })
    }

    /// How far the page body is shifted up this frame (CSS px): what the
    /// photos over it must follow.
    pub fn offset(&self) -> f64 {
        if self.shown { self.offset } else { 0.0 }
    }

    /// Once per frame, after the main canvas: shows the layer if the page is
    /// between rows, hides it otherwise.
    pub fn sync(&mut self, app: &App, page: Option<&Doc>) {
        let area = ui::scroll_layer_area(app.body_area);
        let page = page.filter(|_| area.width > 2 && area.height > 1);
        let show = page.is_some() && app.scroll_frac != 0.0 && !app.help && app.viewer.is_none();
        // Draw it once while hidden, so that the first scroll does not wait
        // for the font to be rasterized.
        let warm_up = !self.warmed && page.is_some();
        if show != self.shown && !show {
            set_style(&self.root, "visibility", "hidden");
            self.shown = false;
        }
        let Some(page) = page.filter(|_| show || warm_up) else {
            return;
        };

        let (cw, ch) = self.cell;
        if area != self.cells {
            self.cells = area;
            let style = self.canvas.style();
            let _ = style.set_property("width", &format!("{}px", area.width as f64 * cw));
            let _ = style.set_property("height", &format!("{}px", area.height as f64 * ch));
            // Resize now, so this frame is drawn at the new size.
            let _ = self.terminal.backend_mut().resize_canvas();
        }
        // The main canvas is centred in #term, which holds the layer.
        let (term, main) = (
            self.term.get_bounding_client_rect(),
            self.main.get_bounding_client_rect(),
        );
        let root_box = [
            main.left() - term.left() + area.x as f64 * cw,
            main.top() - term.top() + area.y as f64 * ch,
            area.width as f64 * cw,
            (area.height - 1) as f64 * ch,
        ];
        if root_box != self.root_box {
            self.root_box = root_box;
            place(&self.root, root_box);
        }
        let dpr = web_sys::window().map_or(1.0, |w| w.device_pixel_ratio());
        let dpr = if dpr.is_finite() && dpr > 0.0 {
            dpr
        } else {
            1.0
        };
        let offset = (app.scroll_frac * ch * dpr).round() / dpr;
        if offset != self.offset {
            self.offset = offset;
            set_style(
                &self.canvas,
                "transform",
                &format!("translateY({:.3}px)", -offset),
            );
        }

        let _ = self
            .terminal
            .draw(|f| ui::draw_scroll_layer(f.buffer_mut(), app, page));
        self.warmed = true;
        if show && !self.shown {
            set_style(&self.root, "visibility", "visible");
            self.shown = true;
        }
    }
}

fn set_style(el: &HtmlElement, prop: &str, value: &str) {
    let _ = el.style().set_property(prop, value);
}

fn place(el: &HtmlElement, [left, top, width, height]: [f64; 4]) {
    let style = el.style();
    for (prop, v) in [
        ("left", left),
        ("top", top),
        ("width", width),
        ("height", height),
    ] {
        let _ = style.set_property(prop, &format!("{v:.3}px"));
    }
}
