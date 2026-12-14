//! Browser glue: timing, preferences, page styling, opening links, and the
//! keyboard / wheel / touch listeners that feed [`App`].

use std::{cell::RefCell, rc::Rc};

use ratzilla::event::KeyEvent;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, HtmlElement, KeyboardEvent, TouchEvent, TouchList, WheelEvent, Window};

use crate::{
    app::{ABOUT_TAB, App, Cmd, TABS},
    theme,
};

fn window() -> Window {
    web_sys::window().expect("running in a browser")
}

pub fn now_ms() -> f64 {
    window().performance().map_or(0.0, |p| p.now())
}

pub fn prefers_reduced_motion() -> bool {
    window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

pub fn prefers_light() -> bool {
    window()
        .match_media("(prefers-color-scheme: light)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

pub fn viewport_width() -> f64 {
    window()
        .inner_width()
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(1280.0)
}

// ──────────────────────────── deep links ────────────────────────────

/// Tab named by the URL hash, e.g. `#publications` or `#pubs`.
pub fn tab_from_hash() -> Option<usize> {
    let hash = window().location().hash().ok()?;
    let name = hash.trim_start_matches('#');
    if name == "contact" {
        // Contact used to be a page of its own; it is now part of about.
        return Some(ABOUT_TAB);
    }
    TABS.iter()
        .position(|(full, short)| *full == name || *short == name)
}

/// Reflects the current tab in the URL without adding history entries.
pub fn set_hash(tab: usize) {
    if let Ok(history) = window().history() {
        let url = format!("#{}", TABS[tab].0);
        let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&url));
    }
}

// ─────────────────────────── preferences ───────────────────────────

pub fn load(key: &str) -> Option<String> {
    window().local_storage().ok()??.get_item(key).ok()?
}

fn save(key: &str, value: &str) {
    if let Ok(Some(storage)) = window().local_storage() {
        let _ = storage.set_item(key, value);
    }
}

// ─────────────────────────── page styling ──────────────────────────

/// Matches the page background (visible around the canvas) and the mobile
/// browser's theme color to the current theme.
pub fn apply_page_theme(app: &App) {
    let hex = theme::css_hex(app.theme().bg);
    let Some(doc) = window().document() else {
        return;
    };
    let root = doc
        .document_element()
        .and_then(|e| e.dyn_into::<HtmlElement>().ok());
    for el in [root, doc.body()].into_iter().flatten() {
        let _ = el.style().set_property("background-color", &hex);
    }
    if let Ok(Some(meta)) = doc.query_selector("meta[name=theme-color]") {
        let _ = meta.set_attribute("content", &hex);
    }
}

pub fn set_pointer(on: bool) {
    let canvas = window()
        .document()
        .and_then(|d| d.query_selector("#term > canvas").ok().flatten())
        .and_then(|e| e.dyn_into::<HtmlElement>().ok());
    if let Some(canvas) = canvas {
        let _ = canvas
            .style()
            .set_property("cursor", if on { "pointer" } else { "default" });
    }
}

/// Id of the element that holds the terminal canvas (see `index.html`).
pub const TERM_ID: &str = "term";

/// Sizes the canvas to a whole number of cells (CSS centres it), so the
/// renderer never draws its own padding strip, and keeps it that way when the
/// window is resized. The visible margin is then the page background, which
/// follows the theme.
pub fn snap_canvas_to_cells(cell_w: f32, cell_h: f32) {
    if cell_w <= 0.0 || cell_h <= 0.0 {
        return;
    }
    let fit = move || {
        let Some(doc) = window().document() else {
            return;
        };
        let (Some(term), Some(canvas)) = (
            doc.get_element_by_id(TERM_ID),
            doc.query_selector("#term > canvas")
                .ok()
                .flatten()
                .and_then(|e| e.dyn_into::<HtmlElement>().ok()),
        ) else {
            return;
        };
        let cols = (term.client_width() as f32 / cell_w).floor().max(1.0);
        let rows = (term.client_height() as f32 / cell_h).floor().max(1.0);
        let style = canvas.style();
        let _ = style.set_property("width", &format!("{}px", cols * cell_w));
        let _ = style.set_property("height", &format!("{}px", rows * cell_h));
    };
    fit();
    listen("resize", move |_: web_sys::Event| fit());
}

// ───────────────────────────── commands ─────────────────────────────

pub fn exec(cmd: Cmd, app: &App) {
    match cmd {
        Cmd::Open(url) => open_url(&url),
        Cmd::ThemeChanged => {
            save("theme", app.theme().name);
            apply_page_theme(app);
        }
        Cmd::SnowChanged => save("snow", if app.snow_on { "on" } else { "off" }),
    }
}

fn open_url(url: &str) {
    let w = window();
    if url.starts_with("mailto:") {
        let _ = w.location().set_href(url);
    } else {
        let _ = w.open_with_url_and_target_and_features(url, "_blank", "noopener");
    }
}

// ───────────────────────────── listeners ────────────────────────────

fn listen<E: wasm_bindgen::convert::FromWasmAbi + 'static>(
    event: &str,
    f: impl FnMut(E) + 'static,
) {
    let cb = Closure::<dyn FnMut(E)>::new(f);
    let _ = window().add_event_listener_with_callback(event, cb.as_ref().unchecked_ref());
    // The listeners live for the lifetime of the page.
    cb.forget();
}

/// Positions of the touches in `list`, in CSS px from the canvas's top-left
/// corner.
fn touch_points(list: &TouchList, canvas: &Option<Element>) -> Vec<(f64, f64)> {
    let (left, top) = canvas.as_ref().map_or((0.0, 0.0), |c| {
        let r = c.get_bounding_client_rect();
        (r.left(), r.top())
    });
    (0..list.length())
        .filter_map(|i| list.get(i))
        .map(|t| (t.client_x() as f64 - left, t.client_y() as f64 - top))
        .collect()
}

/// Keyboard on `window` (so no focus is needed), plus wheel and touch
/// (scrolling, swipes, and zooming photos).
pub fn install_input(app: Rc<RefCell<App>>) {
    let a = app.clone();
    listen("keydown", move |e: KeyboardEvent| {
        if e.meta_key() || e.alt_key() || e.is_composing() {
            return; // leave browser / OS shortcuts alone
        }
        if e.ctrl_key() && !matches!(e.key().as_str(), "d" | "u") {
            return;
        }
        let key: KeyEvent = e.clone().into();
        let (used, cmd) = a.borrow_mut().on_key(&key);
        if used {
            e.prevent_default();
        }
        if let Some(cmd) = cmd {
            exec(cmd, &a.borrow());
        }
    });

    let a = app.clone();
    listen("wheel", move |e: WheelEvent| {
        let scale = match e.delta_mode() {
            WheelEvent::DOM_DELTA_LINE => 24.0,
            WheelEvent::DOM_DELTA_PAGE => 400.0,
            _ => 1.0,
        };
        a.borrow_mut().on_wheel(e.delta_y() * scale);
    });

    // Touch: positions relative to the canvas (zooming needs to know which
    // part of a photo is under the fingers), and the event's own time stamp
    // (same clock as `now_ms`), which measures a flick's speed.
    let canvas = window()
        .document()
        .and_then(|d| d.query_selector("#term > canvas").ok().flatten());
    let (a, c) = (app.clone(), canvas.clone());
    listen("touchstart", move |e: TouchEvent| {
        let touches = touch_points(&e.touches(), &c);
        a.borrow_mut().on_touch_start(&touches, e.time_stamp());
    });
    let (a, c) = (app.clone(), canvas.clone());
    listen("touchmove", move |e: TouchEvent| {
        let touches = touch_points(&e.touches(), &c);
        a.borrow_mut().on_touch_move(&touches, e.time_stamp());
    });
    let (a, c) = (app.clone(), canvas);
    listen("touchend", move |e: TouchEvent| {
        let mut app = a.borrow_mut();
        match touch_points(&e.changed_touches(), &c).first() {
            Some(&lifted) => {
                let touches = touch_points(&e.touches(), &c);
                app.on_touch_end(&touches, lifted, e.time_stamp());
            }
            None => app.on_touch_cancel(),
        }
    });
    let a = app.clone();
    listen("touchcancel", move |_: TouchEvent| {
        a.borrow_mut().on_touch_cancel()
    });

    // Editing the hash by hand (or following an in-page link) switches tabs.
    let a = app;
    listen("hashchange", move |_: web_sys::HashChangeEvent| {
        if let Some(tab) = tab_from_hash() {
            a.borrow_mut().set_tab(tab);
        }
    });
}
