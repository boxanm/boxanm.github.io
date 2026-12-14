//! The real photos: `<picture>` elements layered over the canvas, exactly on
//! the cells where the terminal draws each photo's character-art preview.
//!
//! Synced once per frame (in the same animation frame as the canvas, so
//! photos scroll in step with the text):
//! - **Placement:** each photo goes over its cells; the layer is clipped to
//!   the page body and hidden on pages without photos and while the help
//!   popup is open (the popup is drawn on the canvas, which is underneath).
//! - **Format:** `<source type="image/avif">` with a JPEG `<img>` fallback.
//!   The browser takes the first format it supports.
//! - **Size and timing:** see `gallery.rs`. A photo only ever upgrades to a
//!   larger variant (e.g. when opened in the viewer), never downgrades.
//! - **Zoom:** the viewer's photo is scaled and moved with a CSS transform
//!   (`zoom.rs`), clipped to the image area. Once the fingers are off it, a
//!   sharper variant is fetched for the zoomed size.
//! - **Reveal:** a photo stays transparent (the character art shows through,
//!   going from coarse blocks to full detail) until it has loaded *and* its
//!   preview has been on screen for `gallery::PHOTO_AFTER_MS`. Then it fades
//!   in over `gallery::FADE_MS` (the animation is in `index.html`). This only
//!   happens on the first visit to a page. The viewer has no reveal:
//!   photos show as soon as they are loaded.

use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, HtmlElement, HtmlImageElement};

use crate::{
    app::App,
    gallery::{self, Fetch, Photo},
    web::TERM_ID,
    zoom::Zoom,
};

pub struct Overlay {
    /// `#photos`: positioned over the page body, clips its children.
    root: HtmlElement,
    term: Element,
    canvas: Element,
    els: Vec<Option<PhotoEl>>,
    /// Cell size in CSS px.
    cell: (f64, f64),
    /// Save-Data or a slow connection: download for 1x screens.
    constrained: bool,
    root_shown: bool,
    /// Fade-in length currently set on the root (`--fade`), in ms.
    fade_ms: f32,
    root_box: [f64; 4],
}

struct PhotoEl {
    pic: HtmlElement,
    source: Element,
    img: HtmlImageElement,
    /// Variant width requested so far (0: none yet).
    width: u32,
    visible: bool,
    /// Some variant has finished loading (stays true while a larger one
    /// loads, since the browser keeps showing the old one meanwhile).
    loaded: bool,
    /// The photo is shown (fades in) rather than transparent.
    ready: bool,
    /// left, top, width, height (CSS px, relative to the root).
    pos: [f64; 4],
    /// Zoom applied as a CSS transform (only in the viewer).
    zoom: Zoom,
}

impl Overlay {
    pub fn new(cell_w: f32, cell_h: f32) -> Option<Self> {
        let doc = web_sys::window()?.document()?;
        let term = doc.get_element_by_id(TERM_ID)?;
        let canvas = term.query_selector(":scope > canvas").ok()??;
        let root: HtmlElement = doc.create_element("div").ok()?.dyn_into().ok()?;
        root.set_id("photos");
        term.append_child(&root).ok()?;
        Some(Self {
            root,
            term,
            canvas,
            els: Vec::new(),
            cell: (cell_w as f64, cell_h as f64),
            constrained: constrained_network(),
            root_shown: false,
            fade_ms: f32::NAN,
            root_box: [f64::NAN; 4],
        })
    }

    /// `offset`: how far the scroll layer shifts the page body up (CSS px);
    /// the photos on the page follow it.
    pub fn sync(&mut self, app: &App, offset: f64) {
        let photos = gallery::photos();
        // Slots are rebuilt every frame from the current page only.
        let active = !app.help && !app.photo_slots.is_empty();
        if active != self.root_shown {
            self.root_shown = active;
            // `opacity` rather than `display`: showing an element again after
            // `display: none` would restart (replay) every photo's fade-in.
            set_style(&self.root, "opacity", if active { "1" } else { "0" });
        }
        if !active {
            return;
        }
        // No fade in the viewer: a photo shows as soon as it is loaded.
        let fade_ms = if app.viewer.is_some() {
            0.0
        } else {
            gallery::FADE_MS
        };
        if fade_ms != self.fade_ms {
            self.fade_ms = fade_ms;
            set_style(&self.root, "--fade", &format!("{fade_ms:.0}ms"));
        }
        if self.els.len() < photos.len() {
            self.els.resize_with(photos.len(), || None);
        }

        // The canvas is centred in #term; the root is positioned in #term.
        let (term, canvas) = (
            self.term.get_bounding_client_rect(),
            self.canvas.get_bounding_client_rect(),
        );
        let (ox, oy) = (canvas.left() - term.left(), canvas.top() - term.top());
        let (cw, ch) = self.cell;
        let clip = app.photo_clip;
        let root_box = [
            ox + clip.x as f64 * cw,
            oy + clip.y as f64 * ch,
            clip.width as f64 * cw,
            clip.height as f64 * ch,
        ];
        if root_box != self.root_box {
            self.root_box = root_box;
            place(&self.root, root_box);
        }

        let dpr = gallery::effective_dpr(
            web_sys::window().map_or(1.0, |w| w.device_pixel_ratio()),
            self.constrained,
        );
        let mut visible = vec![false; photos.len()];
        for slot in &app.photo_slots {
            let Some(photo) = photos.get(slot.photo) else {
                continue;
            };
            let shift = if app.viewer.is_none() { offset } else { 0.0 };
            let pos = [
                (slot.x as f64 - clip.x as f64) * cw,
                (slot.y - clip.y as i32) as f64 * ch - shift,
                slot.w as f64 * cw,
                slot.h as f64 * ch,
            ];
            let fetch = if slot.prefetch {
                Fetch::Soon
            } else {
                gallery::fetch_priority(pos[1], pos[1] + pos[3], root_box[3])
            };
            if fetch == Fetch::Later {
                continue;
            }
            let Some(el) = self.el(slot.photo, photo) else {
                continue;
            };
            let mut need = gallery::cover_width(pos[2], pos[3], photo.aspect()) * dpr;
            if !slot.prefetch && app.viewer == Some(slot.photo) {
                need *= app.zoom_for_download();
            }
            let width = gallery::pick_width(photo.data.widths, need);
            if width > el.width {
                el.request(photo, width, fetch == Fetch::Now);
            }
            if !slot.prefetch && fetch == Fetch::Now {
                if el.pos != pos {
                    el.pos = pos;
                    place(&el.pic, pos);
                }
                visible[slot.photo] = true;
            }
        }

        for (i, (el, visible)) in self.els.iter_mut().zip(visible).enumerate() {
            let Some(el) = el else { continue };
            if el.visible != visible {
                el.visible = visible;
                // `visibility` rather than `display`, so opening and closing the
                // viewer does not replay the fade-in of every photo.
                set_style(
                    &el.pic,
                    "visibility",
                    if visible { "visible" } else { "hidden" },
                );
            }
            let zoom = match app.viewer {
                Some(v) if v == i => app.zoom,
                _ => Zoom::NONE,
            };
            if el.zoom != zoom {
                el.zoom = zoom;
                set_style(&el.pic, "transform", &zoom.css());
            }
            if !el.loaded && el.width > 0 && el.img.complete() && el.img.natural_width() > 0 {
                el.loaded = true;
            }
            let ready = el.loaded
                && app
                    .reveal_ms(i)
                    .is_some_and(|ms| ms >= gallery::PHOTO_AFTER_MS);
            if ready != el.ready {
                el.ready = ready;
                el.pic.set_class_name(if ready { "ready" } else { "" });
            }
        }
    }

    fn el(&mut self, i: usize, photo: &Photo) -> Option<&mut PhotoEl> {
        if self.els[i].is_none() {
            self.els[i] = PhotoEl::new(&self.root, photo);
        }
        self.els[i].as_mut()
    }
}

impl PhotoEl {
    fn new(root: &HtmlElement, photo: &Photo) -> Option<Self> {
        let doc = web_sys::window()?.document()?;
        let pic: HtmlElement = doc.create_element("picture").ok()?.dyn_into().ok()?;
        let source = doc.create_element("source").ok()?;
        source.set_attribute("type", "image/avif").ok()?;
        let img: HtmlImageElement = doc.create_element("img").ok()?.dyn_into().ok()?;
        img.set_alt(photo.caption);
        img.set_attribute("decoding", "async").ok()?;
        pic.append_child(&source).ok()?;
        pic.append_child(&img).ok()?;
        root.append_child(&pic).ok()?;
        Some(Self {
            pic,
            source,
            img,
            width: 0,
            visible: false,
            loaded: false,
            ready: false,
            pos: [f64::NAN; 4],
            zoom: Zoom::NONE,
        })
    }

    fn request(&mut self, photo: &Photo, width: u32, urgent: bool) {
        self.width = width;
        if !self.loaded {
            let _ = self
                .img
                .set_attribute("fetchpriority", if urgent { "high" } else { "low" });
        }
        // Both changes are applied together; the browser picks one format.
        let _ = self
            .source
            .set_attribute("srcset", &photo.url(width, "avif"));
        self.img.set_src(&photo.url(width, "jpg"));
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
        let _ = style.set_property(prop, &format!("{v:.2}px"));
    }
}

/// Save-Data is on, or the connection is slow (`navigator.connection`, where
/// the browser has it).
fn constrained_network() -> bool {
    let get = |obj: &JsValue, key: &str| js_sys::Reflect::get(obj, &JsValue::from_str(key)).ok();
    let Some(conn) = web_sys::window()
        .and_then(|w| get(&w.navigator().into(), "connection"))
        .filter(|c| c.is_object())
    else {
        return false;
    };
    let save_data = get(&conn, "saveData")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let slow = get(&conn, "effectiveType")
        .and_then(|v| v.as_string())
        .is_some_and(|t| matches!(t.as_str(), "slow-2g" | "2g" | "3g"));
    save_data || slow
}
