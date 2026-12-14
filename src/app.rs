//! Application state and input handling. Nothing in here touches the browser
//! directly: side effects are returned as [`Cmd`]s and executed by `web.rs`,
//! which keeps this module unit-testable on the host.

use ratzilla::{
    event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind},
    ratatui::layout::Rect,
};
use tachyonfx::Effect;

use crate::{
    gallery::{self, PhotoSlot},
    kinetic::Kinetic,
    snow::Snow,
    theme::{THEMES, Theme},
    zoom::{self, Zoom},
};

/// (full name, short name) of every page, in tab order.
pub const TABS: [(&str, &str); 3] = [
    ("about", "about"),
    ("publications", "pubs"),
    ("gallery", "pics"),
];
pub const TAB_COUNT: usize = TABS.len();
/// The about page, which also holds the email link and profile photo.
pub const ABOUT_TAB: usize = 0;
pub const GALLERY_TAB: usize = 2;

/// A touch that moves less than this (CSS px) is a tap.
const TAP_PX: f64 = 10.0;
/// Two taps this close in time (ms) and space (px) are a double tap.
const DOUBLE_TAP_MS: f64 = 350.0;
const DOUBLE_TAP_PX: f64 = 40.0;
/// Spreading two fingers on a photo in the grid this much (distance ratio)
/// opens it in the viewer, where the pinch zooms on.
const GRID_PINCH_OPENS: f64 = 1.15;
/// A page left between two rows settles onto the nearest one, closing about
/// 63% of the gap every this many ms.
const SETTLE_MS: f64 = 100.0;

/// What a click on a hit region does.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Tab(usize),
    Open(String),
    Select(usize),
    /// Flip between the dark and the light theme.
    ToggleTheme,
    /// Switch to a specific theme (clicking ☾ or ☼).
    SetTheme(usize),
    ToggleSnow,
    ToggleHelp,
    /// Open the photo viewer on photo `i` (and select it in the grid).
    View(usize),
    /// Previous (-1) / next (+1) photo in the viewer.
    ViewStep(isize),
    CloseViewer,
    /// Like `CloseViewer`, for clicks on the viewer's empty background (not
    /// shown as clickable).
    Dismiss,
    /// A click on the photo in the viewer: the next photo. Not for touch
    /// taps, which zoom with a double tap instead.
    PhotoClick,
}

/// A touch gesture on a photo (see `zoom.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    /// Two fingers on a photo in the gallery grid, `apart` px apart at the
    /// start. Spreading them opens the photo in the viewer.
    GridPinch { photo: usize, apart: f64 },
    /// Two fingers in the viewer: the zoom and their distance when the pinch
    /// started, and the photo point under their midpoint. `anchor` is set
    /// once the viewer has been drawn (the pinch may have started in the grid).
    Pinch {
        zoom: Zoom,
        apart: f64,
        anchor: Option<(f64, f64)>,
    },
    /// One finger moving the zoomed photo: where it started, and the zoom then.
    Pan { from: (f64, f64), zoom: Zoom },
}

/// Side effects for the browser layer.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Open(String),
    ThemeChanged,
    SnowChanged,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
}

pub struct App {
    pub tab: usize,
    /// First row shown of each page.
    pub scroll: [usize; TAB_COUNT],
    /// Touch scrolling moves the current page by pixels, not rows: how far
    /// past `scroll` it is, as a fraction of a row (0 ≤ x < 1). Non-zero only
    /// while a finger or a glide moves the page; it then settles on a row.
    /// The scroll layer (`layer.rs`) shows the part-row offset.
    pub scroll_frac: f64,
    pub selected: [usize; TAB_COUNT],
    /// Scroll the selected item into view on the next render.
    pub follow_selection: bool,
    pub theme_idx: usize,
    pub snow_on: bool,
    pub help: bool,
    /// Photo shown in the viewer (gallery page), if any.
    pub viewer: Option<usize>,
    /// How far the viewer's photo is zoomed in.
    pub zoom: Zoom,
    /// Number of gallery photos.
    pub photo_count: usize,
    /// Per photo: milliseconds since its preview first appeared on this visit
    /// to the gallery (`None`: not shown yet).
    pub photo_reveal: Vec<Option<f32>>,
    /// Size of one terminal cell in CSS pixels.
    pub cell_px: (f32, f32),
    /// Real time since the previous frame, in ms (not capped like the
    /// animation step).
    pub frame_ms: f32,
    /// Whether animations are allowed (false with `prefers-reduced-motion`).
    pub motion: bool,

    // ── filled in by the renderer every frame ──
    pub hits: Vec<Hit>,
    pub max_scroll: usize,
    pub page_height: usize,
    /// What ⏎ does for each selectable item of the current page.
    pub item_actions: Vec<Option<Action>>,
    pub body_area: Rect,
    /// The whole screen, in cells.
    pub screen: Rect,
    /// Photos drawn this frame, and the area they are clipped to.
    pub photo_slots: Vec<PhotoSlot>,
    pub photo_clip: Rect,
    /// The viewer's photo and its image area, if the viewer was drawn.
    pub viewer_box: Option<(Rect, Rect)>,

    // ── pointer / gestures ──
    pub hover: Option<(u16, u16)>,
    pub pointer_shown: bool,
    pub wheel_acc: f64,
    /// Finger y at which the touch scroll position was last anchored.
    pub touch_y: Option<f64>,
    /// The finger has moved since it touched the screen.
    pub touch_moved: bool,
    /// Where the current touch started (for swipes in the viewer).
    pub touch_start: Option<(f64, f64)>,
    /// Momentum after a flick.
    pub kinetic: Kinetic,
    /// Glide distance not yet scrolled (less than one row), in px.
    pub glide_px: f64,
    /// The current touch stopped a glide, so the click that the browser
    /// sends for it must not also open or select anything.
    pub swallow_click: bool,
    /// The next click comes from a touch tap.
    pub touch_click: bool,
    pub gesture: Option<Gesture>,
    /// Time and place of the last tap on the viewer's photo (double taps).
    pub last_tap: Option<(f64, f64, f64)>,

    // ── animation ──
    pub snow: Snow,
    pub boot_fx: Option<Effect>,
    pub tab_fx: Option<Effect>,
    /// +1 / -1: direction of the last tab change, for the sweep animation.
    pub pending_tab_fx: Option<i8>,
    pub booted: bool,
}

impl App {
    pub fn new(theme_idx: usize, snow_on: bool, motion: bool) -> Self {
        Self {
            tab: 0,
            scroll: [0; TAB_COUNT],
            scroll_frac: 0.0,
            selected: [0; TAB_COUNT],
            follow_selection: false,
            theme_idx: theme_idx.min(THEMES.len() - 1),
            snow_on,
            help: false,
            viewer: None,
            zoom: Zoom::NONE,
            photo_count: gallery::gallery_photos().len(),
            photo_reveal: vec![None; gallery::photos().len()],
            cell_px: (9.0, 18.0),
            frame_ms: 16.0,
            motion,
            hits: Vec::new(),
            max_scroll: 0,
            page_height: 0,
            item_actions: Vec::new(),
            body_area: Rect::default(),
            screen: Rect::default(),
            photo_slots: Vec::new(),
            photo_clip: Rect::default(),
            viewer_box: None,
            hover: None,
            pointer_shown: false,
            wheel_acc: 0.0,
            touch_y: None,
            touch_moved: false,
            touch_start: None,
            kinetic: Kinetic::default(),
            glide_px: 0.0,
            swallow_click: false,
            touch_click: false,
            gesture: None,
            last_tap: None,
            snow: Snow::new(0x5EED_CAFE),
            boot_fx: None,
            tab_fx: None,
            pending_tab_fx: None,
            booted: false,
        }
    }

    pub fn theme(&self) -> &'static Theme {
        &THEMES[self.theme_idx]
    }

    /// Milliseconds since photo `i`'s preview appeared (`None`: not yet).
    /// Without motion every reveal counts as finished.
    pub fn reveal_ms(&self, i: usize) -> Option<f32> {
        if !self.motion || self.viewer.is_some() {
            return Some(f32::INFINITY);
        }
        self.photo_reveal.get(i).copied().flatten()
    }

    /// Cell width / height.
    pub fn cell_aspect(&self) -> f64 {
        let (w, h) = self.cell_px;
        if w > 0.0 && h > 0.0 {
            (w / h) as f64
        } else {
            0.5
        }
    }

    // ───────────────────────────── navigation ─────────────────────────────

    pub fn set_tab(&mut self, tab: usize) {
        let tab = tab % TAB_COUNT;
        self.viewer = None;
        if tab != self.tab {
            self.stop_glide();
            self.scroll_frac = 0.0;
            self.pending_tab_fx = Some(if tab > self.tab { 1 } else { -1 });
            // The reveal plays only on the first visit to a page: leaving it
            // marks all of its photos as seen, even those not scrolled to.
            let seen = match self.tab {
                GALLERY_TAB => 0..self.photo_count,
                ABOUT_TAB => self.photo_count..self.photo_reveal.len(),
                _ => 0..0,
            };
            for reveal in self.photo_reveal.iter_mut().take(seen.end).skip(seen.start) {
                *reveal = Some(f32::INFINITY);
            }
            self.tab = tab;
            self.hits.clear();
        }
    }

    fn next_tab(&mut self) {
        self.set_tab((self.tab + 1) % TAB_COUNT);
    }

    fn prev_tab(&mut self) {
        self.set_tab((self.tab + TAB_COUNT - 1) % TAB_COUNT);
    }

    /// Scrolls by whole rows (keys, wheel).
    pub fn scroll_by(&mut self, delta: isize) {
        self.scroll_frac = 0.0;
        let s = &mut self.scroll[self.tab];
        *s = s.saturating_add_signed(delta).min(self.max_scroll);
    }

    /// Scroll position in rows, including the part-row.
    fn scroll_pos(&self) -> f64 {
        self.scroll[self.tab] as f64 + self.scroll_frac
    }

    fn set_scroll_pos(&mut self, pos: f64) {
        let pos = pos.clamp(0.0, self.max_scroll as f64);
        let mut row = pos.floor();
        let mut frac = pos - row;
        // Float noise next to a row is that row.
        if frac < 1e-6 {
            frac = 0.0;
        } else if frac > 1.0 - 1e-6 {
            (row, frac) = (row + 1.0, 0.0);
        }
        self.scroll[self.tab] = row as usize;
        self.scroll_frac = frac;
    }

    /// Scrolls by `px` CSS px (touch). Returns whether the page moved (it
    /// does not past its top or bottom).
    fn scroll_px_by(&mut self, px: f64) -> bool {
        let before = self.scroll_pos();
        self.set_scroll_pos(before + px / self.row_px());
        self.scroll_pos() != before
    }

    fn has_items(&self) -> bool {
        !self.item_actions.is_empty()
    }

    fn move_selection(&mut self, delta: isize) {
        let n = self.item_actions.len();
        if n == 0 {
            return;
        }
        let sel = &mut self.selected[self.tab];
        *sel = sel.saturating_add_signed(delta).min(n - 1);
        self.follow_selection = true;
    }

    /// ⏎ on the selected item: open its link, or view its photo.
    fn activate_selected(&mut self) -> Option<Cmd> {
        let action = self
            .item_actions
            .get(self.selected[self.tab])
            .cloned()
            .flatten()?;
        self.apply(action)
    }

    fn view(&mut self, i: usize) {
        if i < self.photo_count {
            // No reveal in the viewer, and a photo seen there does not
            // replay it in the grid either.
            if let Some(reveal) = self.photo_reveal.get_mut(i) {
                *reveal = Some(f32::INFINITY);
            }
            self.stop_glide();
            if self.viewer != Some(i) {
                self.zoom = Zoom::NONE;
                self.last_tap = None;
            }
            self.viewer = Some(i);
            self.selected[GALLERY_TAB] = i;
            // Keep the grid underneath in step, for when the viewer closes.
            self.follow_selection = true;
        }
    }

    fn apply(&mut self, action: Action) -> Option<Cmd> {
        match action {
            Action::Tab(i) => {
                self.set_tab(i);
                None
            }
            Action::Open(url) => Some(Cmd::Open(url)),
            Action::Select(i) => {
                self.selected[self.tab] = i;
                None
            }
            Action::ToggleTheme => {
                self.theme_idx = (self.theme_idx + 1) % THEMES.len();
                Some(Cmd::ThemeChanged)
            }
            Action::SetTheme(i) => {
                if i == self.theme_idx || i >= THEMES.len() {
                    return None;
                }
                self.theme_idx = i;
                Some(Cmd::ThemeChanged)
            }
            Action::ToggleSnow => {
                self.snow_on = !self.snow_on;
                Some(Cmd::SnowChanged)
            }
            Action::ToggleHelp => {
                self.help = !self.help;
                None
            }
            Action::View(i) => {
                self.view(i);
                None
            }
            Action::ViewStep(delta) => {
                if let Some(i) = self.viewer
                    && self.photo_count > 0
                {
                    let n = self.photo_count as isize;
                    self.view((i as isize + delta).rem_euclid(n) as usize);
                }
                None
            }
            Action::CloseViewer | Action::Dismiss => {
                self.viewer = None;
                None
            }
            Action::PhotoClick if self.zoom.is_zoomed() => None,
            Action::PhotoClick => self.apply(Action::ViewStep(1)),
        }
    }

    // ─────────────────────────────── input ────────────────────────────────

    /// Handles a key press. Returns whether the key was used (so the browser
    /// default can be suppressed) and an optional side effect.
    pub fn on_key(&mut self, key: &KeyEvent) -> (bool, Option<Cmd>) {
        // Any key skips the boot animation and stops a touch glide.
        self.boot_fx = None;
        self.stop_glide();
        self.scroll_frac = 0.0;

        if self.help {
            return match key.code {
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter => {
                    self.help = false;
                    (true, None)
                }
                KeyCode::Char('t') => (true, self.apply(Action::ToggleTheme)),
                KeyCode::Char('s') => (true, self.apply(Action::ToggleSnow)),
                _ => (false, None),
            };
        }

        if self.viewer.is_some() {
            let step = |app: &mut Self, d| (true, app.apply(Action::ViewStep(d)));
            match key.code {
                KeyCode::Left | KeyCode::Up | KeyCode::Char('h' | 'k') | KeyCode::Backspace => {
                    return step(self, -1);
                }
                KeyCode::Right | KeyCode::Down | KeyCode::Char('l' | 'j' | ' ') => {
                    return step(self, 1);
                }
                KeyCode::Home | KeyCode::Char('g') => {
                    self.view(0);
                    return (true, None);
                }
                KeyCode::End | KeyCode::Char('G') => {
                    self.view(self.photo_count.saturating_sub(1));
                    return (true, None);
                }
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | 'o') => {
                    self.viewer = None;
                    return (true, None);
                }
                // Page switches (which close the viewer), t, s and ? work as usual.
                _ => {}
            }
        }

        let page = self.page_height.max(2) as isize;
        let mut cmd = None;
        match (&key.code, key.ctrl) {
            (KeyCode::Char(c @ '1'..='9'), false) => {
                let i = (*c as usize) - ('1' as usize);
                if i >= TAB_COUNT {
                    return (false, None);
                }
                self.set_tab(i);
            }
            (KeyCode::Tab, _) if key.shift => self.prev_tab(),
            (KeyCode::Tab, _) | (KeyCode::Right, _) | (KeyCode::Char('l'), false) => {
                self.next_tab()
            }
            (KeyCode::Left, _) | (KeyCode::Char('h'), false) => self.prev_tab(),
            (KeyCode::Down, _) | (KeyCode::Char('j'), false) => {
                if self.has_items() {
                    self.move_selection(1);
                } else {
                    self.scroll_by(1);
                }
            }
            (KeyCode::Up, _) | (KeyCode::Char('k'), false) => {
                if self.has_items() {
                    self.move_selection(-1);
                } else {
                    self.scroll_by(-1);
                }
            }
            (KeyCode::PageDown, _) | (KeyCode::Char(' '), false) | (KeyCode::Char('d'), true) => {
                self.scroll_by(page / 2)
            }
            (KeyCode::PageUp, _) | (KeyCode::Char('u'), true) => self.scroll_by(-page / 2),
            (KeyCode::Home, _) | (KeyCode::Char('g'), false) => {
                self.scroll[self.tab] = 0;
                if self.has_items() {
                    self.selected[self.tab] = 0;
                }
            }
            (KeyCode::End, _) | (KeyCode::Char('G'), false) => {
                self.scroll[self.tab] = self.max_scroll;
                if self.has_items() {
                    self.selected[self.tab] = self.item_actions.len() - 1;
                }
            }
            (KeyCode::Enter, _) | (KeyCode::Char('o'), false) => cmd = self.activate_selected(),
            (KeyCode::Char('t'), false) => cmd = self.apply(Action::ToggleTheme),
            (KeyCode::Char('s'), false) => cmd = self.apply(Action::ToggleSnow),
            (KeyCode::Char('?'), _) => self.help = true,
            (KeyCode::Esc, _) => {}
            _ => return (false, None),
        }
        (true, cmd)
    }

    pub fn on_mouse(&mut self, ev: &MouseEvent) -> Option<Cmd> {
        match ev.kind {
            MouseEventKind::Moved => {
                self.hover = Some((ev.col, ev.row));
                None
            }
            MouseEventKind::Exited => {
                self.hover = None;
                None
            }
            MouseEventKind::SingleClick(MouseButton::Left) => {
                self.boot_fx = None;
                self.hover = Some((ev.col, ev.row));
                let from_touch = std::mem::take(&mut self.touch_click);
                if std::mem::take(&mut self.swallow_click) {
                    return None; // the tap that stopped a glide
                }
                match self.hit_at(ev.col, ev.row) {
                    // A tap on the photo may be half of a double tap (zoom).
                    Some(Action::PhotoClick) if from_touch => None,
                    Some(action) => {
                        // Clicking inside the help popup only closes it via its own hits.
                        self.apply(action)
                    }
                    None if self.help => {
                        self.help = false;
                        None
                    }
                    None => None,
                }
            }
            _ => None,
        }
    }

    /// Mouse wheel / trackpad. `delta_px` is the DOM `deltaY` in pixels.
    pub fn on_wheel(&mut self, delta_px: f64) {
        const PX_PER_ROW: f64 = 24.0;
        if self.viewer.is_some() {
            return;
        }
        self.stop_glide();
        self.wheel_acc += delta_px;
        let rows = (self.wheel_acc / PX_PER_ROW).trunc();
        if rows != 0.0 {
            self.wheel_acc -= rows * PX_PER_ROW;
            self.scroll_by(rows as isize);
        }
    }

    /// Height of one row in CSS px: touch scrolling moves the page one row
    /// per row the finger travels, so the text stays under the finger.
    fn row_px(&self) -> f64 {
        match self.cell_px.1 as f64 {
            h if h > 0.0 => h,
            _ => 18.0,
        }
    }

    /// Fingers touch the screen. `touches` are all the fingers now on it, in
    /// CSS px from the canvas's top-left corner; `t_ms` is the event time.
    pub fn on_touch_start(&mut self, touches: &[(f64, f64)], t_ms: f64) {
        self.touch_click = false;
        match *touches {
            [] => {}
            [(x, y)] => {
                self.boot_fx = None;
                // Like a native scroll view, a tap on a moving page only
                // stops it (it is between rows: links are not where they
                // look).
                let gliding = self.kinetic.press(t_ms, y);
                self.swallow_click = gliding || self.scroll_frac != 0.0;
                self.glide_px = 0.0;
                self.touch_y = Some(y);
                self.touch_moved = false;
                self.touch_start = Some((x, y));
                self.gesture = None;
                self.start_pan((x, y));
            }
            [a, b, ..] => self.start_pinch(a, b),
        }
    }

    pub fn on_touch_move(&mut self, touches: &[(f64, f64)], t_ms: f64) {
        match (touches, self.gesture) {
            (&[a, b, ..], _) => self.pinch(a, b),
            (&[(x, y)], Some(Gesture::Pan { from, zoom })) => {
                if let Some((photo, clip)) = self.viewer_px() {
                    self.zoom = Zoom {
                        tx: zoom.tx + x - from.0,
                        ty: zoom.ty + y - from.1,
                        ..zoom
                    }
                    .clamped(photo, clip);
                }
            }
            (&[(_, y)], _) if self.viewer.is_none() => self.drag_scroll(y, t_ms),
            _ => {}
        }
    }

    /// The page follows one finger, pixel by pixel.
    fn drag_scroll(&mut self, y: f64, t_ms: f64) {
        let Some(prev) = self.touch_y else {
            return;
        };
        self.kinetic.track(t_ms, y);
        self.touch_y = Some(y);
        // Browsers hold touch moves back until the finger has moved a few
        // px (Chrome: about 15). The page starts moving from the first one,
        // rather than jumping to catch up.
        if std::mem::replace(&mut self.touch_moved, true) {
            self.scroll_px_by(prev - y);
        }
    }

    /// A finger lifted at `lifted`; `touches` are those still on the screen.
    /// A flick makes the page glide on. In the viewer, a double tap zooms,
    /// and (unless zoomed in) a horizontal swipe changes the photo and a
    /// swipe down closes it.
    pub fn on_touch_end(&mut self, touches: &[(f64, f64)], lifted: (f64, f64), t_ms: f64) {
        match *touches {
            [] => {}
            [p] => {
                // One finger of a pinch lifted: the other one moves the photo.
                self.gesture = None;
                self.start_pan(p);
                return;
            }
            [a, b, ..] => {
                self.start_pinch(a, b);
                return;
            }
        }
        self.gesture = None;
        self.touch_y = None;
        // None after a pinch: it was no tap, swipe or flick.
        let Some((sx, sy)) = self.touch_start.take() else {
            return;
        };
        let (dx, dy) = (lifted.0 - sx, lifted.1 - sy);
        let tap = dx.hypot(dy) <= TAP_PX;
        if tap {
            self.touch_click = true;
        } else {
            // A drag: the browser sends no click for it.
            self.swallow_click = false;
        }
        if self.viewer.is_none() {
            self.kinetic.release(t_ms);
            // Aim the glide to come to rest exactly on a row.
            let row = self.row_px();
            let pos = self.scroll_pos() * row;
            let rest = ((pos + self.kinetic.remaining()) / row).round() * row;
            self.kinetic.aim(rest - pos);
        } else if tap {
            self.viewer_tap(lifted, t_ms);
        } else if self.zoom.is_zoomed() {
            // The drag moved the zoomed photo.
        } else if dx.abs() > 40.0 && dx.abs() > 1.5 * dy.abs() {
            self.apply(Action::ViewStep(if dx < 0.0 { 1 } else { -1 }));
        } else if dy > 80.0 && dy > 1.5 * dx.abs() {
            self.viewer = None;
        }
    }

    /// The browser took the touch over (e.g. for a system gesture).
    pub fn on_touch_cancel(&mut self) {
        self.touch_y = None;
        self.touch_start = None;
        self.swallow_click = false;
        self.touch_click = false;
        self.gesture = None;
        self.kinetic.stop();
    }

    /// One finger on a zoomed photo in the viewer moves it around.
    fn start_pan(&mut self, from: (f64, f64)) {
        if self.viewer.is_some() && self.zoom.is_zoomed() {
            self.gesture = Some(Gesture::Pan {
                from,
                zoom: self.zoom,
            });
        }
    }

    /// Two fingers pinch, in the viewer or on a photo in the grid. They do
    /// not scroll, swipe or tap.
    fn start_pinch(&mut self, a: (f64, f64), b: (f64, f64)) {
        self.touch_y = None;
        self.touch_start = None;
        self.swallow_click = false;
        self.stop_glide();
        let apart = distance(a, b);
        self.gesture = if self.viewer.is_some() {
            Some(Gesture::Pinch {
                zoom: self.zoom,
                apart,
                anchor: None,
            })
        } else {
            self.grid_photo_at(midpoint(a, b))
                .map(|photo| Gesture::GridPinch { photo, apart })
        };
        self.pinch(a, b);
    }

    /// Two fingers at `a` and `b`: the photo point between them stays
    /// between them, zoomed by how much they spread.
    fn pinch(&mut self, a: (f64, f64), b: (f64, f64)) {
        let (mid, apart_now) = (midpoint(a, b), distance(a, b));
        match self.gesture {
            Some(Gesture::GridPinch { photo, apart }) => {
                if apart_now > apart * GRID_PINCH_OPENS {
                    self.view(photo);
                    self.gesture = Some(Gesture::Pinch {
                        zoom: Zoom::NONE,
                        apart: apart_now,
                        anchor: None,
                    });
                }
            }
            Some(Gesture::Pinch {
                zoom,
                apart,
                anchor,
            }) => {
                let Some((photo, clip)) = self.viewer_px() else {
                    return; // not drawn yet
                };
                match anchor {
                    Some(q) if apart > 0.0 => {
                        let scale = zoom.scale * apart_now / apart;
                        self.zoom = Zoom::anchored(scale, photo, clip, q, mid);
                    }
                    Some(_) => {}
                    None => {
                        self.gesture = Some(Gesture::Pinch {
                            zoom: self.zoom,
                            apart: apart_now,
                            anchor: Some(self.zoom.point_at(photo, mid)),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    /// A tap in the viewer. Two quick taps on the photo zoom in there, or
    /// back out.
    fn viewer_tap(&mut self, p: (f64, f64), t_ms: f64) {
        let Some((photo, clip)) = self.viewer_px() else {
            return;
        };
        // Zoomed in, the photo fills the image area.
        let target = if self.zoom.is_zoomed() { clip } else { photo };
        if !zoom::contains(target, p) {
            self.last_tap = None;
            return;
        }
        match self.last_tap.take() {
            Some((t0, x0, y0))
                if t_ms - t0 <= DOUBLE_TAP_MS && (p.0 - x0).hypot(p.1 - y0) <= DOUBLE_TAP_PX =>
            {
                self.zoom = if self.zoom.is_zoomed() {
                    Zoom::NONE
                } else {
                    let q = Zoom::NONE.point_at(photo, p);
                    Zoom::anchored(zoom::DOUBLE_TAP_SCALE, photo, clip, q, p)
                };
            }
            _ => self.last_tap = Some((t_ms, p.0, p.1)),
        }
    }

    /// The viewer's photo and image area in CSS px, if the viewer was drawn.
    fn viewer_px(&self) -> Option<(zoom::Box, zoom::Box)> {
        let (photo, clip) = self.viewer_box.filter(|_| self.viewer.is_some())?;
        let (cw, ch) = (self.cell_px.0 as f64, self.cell_px.1 as f64);
        let px = |r: Rect| {
            [
                r.x as f64 * cw,
                r.y as f64 * ch,
                r.width as f64 * cw,
                r.height as f64 * ch,
            ]
        };
        Some((px(photo), px(clip)))
    }

    /// The gallery photo shown in the grid at `p` (CSS px), if any.
    fn grid_photo_at(&self, p: (f64, f64)) -> Option<usize> {
        if self.tab != GALLERY_TAB || self.viewer.is_some() || self.help {
            return None;
        }
        let (cw, ch) = (self.cell_px.0 as f64, self.cell_px.1 as f64);
        if cw <= 0.0 || ch <= 0.0 || p.0 < 0.0 || p.1 < 0.0 {
            return None;
        }
        let (col, row) = ((p.0 / cw) as u16, (p.1 / ch) as u16);
        if !contains(self.photo_clip, col, row) {
            return None;
        }
        let row = row as i32;
        self.photo_slots
            .iter()
            .find(|s| {
                !s.prefetch
                    && s.photo < self.photo_count
                    && (s.x..s.x.saturating_add(s.w)).contains(&col)
                    && (s.y..s.y + s.h as i32).contains(&row)
            })
            .map(|s| s.photo)
    }

    /// Zoom at which to download the viewer's photo: the current one, once
    /// the fingers are off it (not every step of a pinch).
    pub fn zoom_for_download(&self) -> f64 {
        if self.gesture.is_some() {
            1.0
        } else {
            self.zoom.scale
        }
    }

    /// Once per frame: advances a glide by `dt_ms`, or lets a page that was
    /// left between two rows settle onto the nearest one.
    pub fn tick(&mut self, dt_ms: f64) {
        if self.kinetic.gliding() {
            let px = self.kinetic.step(dt_ms);
            if !self.scroll_px_by(px) {
                self.stop_glide(); // reached the top or the bottom
            }
        } else if self.scroll_frac != 0.0 && self.touch_y.is_none() {
            let pos = self.scroll_pos();
            let target = pos.round();
            let gap_px = (target - pos) * self.row_px();
            if gap_px.abs() < 0.5 {
                self.set_scroll_pos(target);
            } else {
                let step = 1.0 - (-dt_ms.max(0.0) / SETTLE_MS).exp();
                self.set_scroll_pos(pos + (target - pos) * step);
            }
        }
    }

    fn stop_glide(&mut self) {
        self.kinetic.stop();
        self.glide_px = 0.0;
    }

    // ───────────────────────────── hit-testing ─────────────────────────────

    pub fn add_hit(&mut self, rect: Rect, action: Action) {
        self.hits.push(Hit { rect, action });
    }

    /// Topmost (last registered) hit containing the cell.
    pub fn hit_at(&self, col: u16, row: u16) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|h| contains(h.rect, col, row))
            .map(|h| h.action.clone())
    }

    pub fn is_hovered(&self, rect: Rect) -> bool {
        self.hover.is_some_and(|(c, r)| contains(rect, c, r))
    }

    /// Whether the mouse is over something clickable (other than a whole item).
    pub fn hover_is_clickable(&self) -> bool {
        self.hover
            .and_then(|(c, r)| self.hit_at(c, r))
            .is_some_and(|a| !matches!(a, Action::Select(_) | Action::Dismiss))
    }
}

fn midpoint(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn contains(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x && col < rect.x + rect.width && row >= rect.y && row < rect.y + rect.height
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            ctrl: false,
            alt: false,
            shift: false,
        }
    }

    #[test]
    fn number_keys_and_arrows_switch_tabs() {
        let mut app = App::new(0, true, true);
        app.on_key(&key(KeyCode::Char('2')));
        assert_eq!(app.tab, 1);
        app.on_key(&key(KeyCode::Right));
        assert_eq!(app.tab, 2);
        app.on_key(&key(KeyCode::Right));
        assert_eq!(app.tab, 0, "wraps around");
        app.on_key(&key(KeyCode::Left));
        assert_eq!(app.tab, 2);
        let (used, _) = app.on_key(&key(KeyCode::Char('4')));
        assert!(!used, "no 4th tab");
        assert_eq!(TABS[ABOUT_TAB].0, "about");
        assert_eq!(TABS[GALLERY_TAB].0, "gallery");
    }

    #[test]
    fn shift_tab_goes_back() {
        let mut app = App::new(0, true, true);
        app.on_key(&KeyEvent {
            code: KeyCode::Tab,
            ctrl: false,
            alt: false,
            shift: true,
        });
        assert_eq!(app.tab, TAB_COUNT - 1);
    }

    #[test]
    fn scrolling_is_clamped() {
        let mut app = App::new(0, true, true);
        app.max_scroll = 3;
        app.page_height = 10;
        for _ in 0..10 {
            app.on_key(&key(KeyCode::Char('j')));
        }
        assert_eq!(app.scroll[0], 3);
        app.on_key(&key(KeyCode::Char('g')));
        assert_eq!(app.scroll[0], 0);
        app.on_key(&key(KeyCode::Up));
        assert_eq!(app.scroll[0], 0);
        app.on_wheel(24.0 * 2.5);
        assert_eq!(app.scroll[0], 2);
    }

    #[test]
    fn selection_moves_and_opens() {
        let mut app = App::new(0, true, true);
        app.item_actions = vec![
            Some(Action::Open("a".into())),
            None,
            Some(Action::Open("c".into())),
        ];
        app.on_key(&key(KeyCode::Down));
        assert_eq!(app.selected[0], 1);
        assert_eq!(app.on_key(&key(KeyCode::Enter)), (true, None));
        app.on_key(&key(KeyCode::Char('G')));
        assert_eq!(app.selected[0], 2);
        assert_eq!(
            app.on_key(&key(KeyCode::Enter)).1,
            Some(Cmd::Open("c".into()))
        );
    }

    #[test]
    fn t_toggles_dark_and_light() {
        use crate::theme::{DARK, LIGHT};
        let mut app = App::new(DARK, true, true);
        let (_, cmd) = app.on_key(&key(KeyCode::Char('t')));
        assert_eq!(cmd, Some(Cmd::ThemeChanged));
        assert_eq!(app.theme_idx, LIGHT);
        app.on_key(&key(KeyCode::Char('t')));
        assert_eq!(app.theme_idx, DARK);
    }

    #[test]
    fn clicking_the_active_mode_does_nothing() {
        use crate::theme::{DARK, LIGHT};
        let mut app = App::new(DARK, true, true);
        assert_eq!(app.apply(Action::SetTheme(DARK)), None);
        assert_eq!(app.apply(Action::SetTheme(LIGHT)), Some(Cmd::ThemeChanged));
        assert_eq!(app.theme_idx, LIGHT);
    }

    #[test]
    fn clicks_hit_the_topmost_region() {
        let mut app = App::new(0, true, true);
        app.add_hit(Rect::new(0, 0, 10, 5), Action::Select(3));
        app.add_hit(Rect::new(2, 1, 4, 1), Action::Open("u".into()));
        assert_eq!(app.hit_at(3, 1), Some(Action::Open("u".into())));
        assert_eq!(app.hit_at(8, 4), Some(Action::Select(3)));
        assert_eq!(app.hit_at(10, 0), None);
        let click = MouseEvent {
            kind: MouseEventKind::SingleClick(MouseButton::Left),
            col: 3,
            row: 1,
            ctrl: false,
            alt: false,
            shift: false,
        };
        assert_eq!(app.on_mouse(&click), Some(Cmd::Open("u".into())));
        assert!(app.hover_is_clickable());
    }

    fn gallery_app(photos: usize) -> App {
        let mut app = App::new(0, true, true);
        app.photo_count = photos;
        app.set_tab(GALLERY_TAB);
        app.item_actions = (0..photos).map(|i| Some(Action::View(i))).collect();
        app
    }

    #[test]
    fn enter_opens_the_viewer_and_arrows_step_through_photos() {
        let mut app = gallery_app(3);
        app.on_key(&key(KeyCode::Char('j')));
        app.on_key(&key(KeyCode::Enter));
        assert_eq!(app.viewer, Some(1));
        app.photo_reveal = vec![Some(5000.0); 3];
        app.on_key(&key(KeyCode::Right));
        assert_eq!(app.viewer, Some(2));
        app.photo_reveal[0] = Some(10.0);
        assert_eq!(app.photo_reveal[2], Some(f32::INFINITY), "seen in full");
        assert_eq!(
            app.reveal_ms(0),
            Some(f32::INFINITY),
            "no reveal while the viewer is open"
        );
        app.on_key(&key(KeyCode::Right));
        assert_eq!(app.viewer, Some(0), "wraps around");
        app.on_key(&key(KeyCode::Char('h')));
        assert_eq!(app.viewer, Some(2));
        assert_eq!(
            app.tab, GALLERY_TAB,
            "arrows do not switch pages in the viewer"
        );
        assert_eq!(app.selected[GALLERY_TAB], 2, "grid selection follows");
        app.on_key(&key(KeyCode::Esc));
        assert_eq!(app.viewer, None);
    }

    #[test]
    fn switching_pages_closes_the_viewer() {
        let mut app = gallery_app(2);
        app.apply(Action::View(1));
        app.on_key(&key(KeyCode::Char('1')));
        assert_eq!((app.tab, app.viewer), (0, None));
        app.set_tab(GALLERY_TAB);
        assert_eq!(app.viewer, None);
    }

    #[test]
    fn swipes_in_the_viewer() {
        let mut app = gallery_app(3);
        app.apply(Action::View(0));
        app.on_touch_start(&[(300.0, 400.0)], 0.0);
        app.on_touch_end(&[], (150.0, 420.0), 100.0);
        assert_eq!(app.viewer, Some(1), "swipe left: next");
        app.on_touch_start(&[(100.0, 400.0)], 0.0);
        app.on_touch_end(&[], (260.0, 380.0), 100.0);
        assert_eq!(app.viewer, Some(0), "swipe right: previous");
        app.on_touch_start(&[(100.0, 400.0)], 0.0);
        app.on_touch_end(&[], (105.0, 405.0), 100.0);
        assert_eq!(app.viewer, Some(0), "a tap is not a swipe");
        app.on_touch_start(&[(100.0, 300.0)], 0.0);
        app.on_touch_end(&[], (110.0, 450.0), 100.0);
        assert_eq!(app.viewer, None, "swipe down: close");
    }

    /// An app with a long page, 16 px rows, and a flick upwards at
    /// 2 px/ms (60 Hz touch events) that ends at `t`.
    fn flicked_app() -> (App, f64) {
        let mut app = App::new(0, true, true);
        app.cell_px = (8.0, 16.0);
        app.max_scroll = 1000;
        let mut t = 0.0;
        app.on_touch_start(&[(100.0, 800.0)], t);
        while t < 96.0 {
            t += 16.0;
            app.on_touch_move(&[(100.0, 800.0 - 2.0 * t)], t);
        }
        app.on_touch_end(&[], (100.0, 800.0 - 2.0 * t), t + 4.0);
        (app, t + 4.0)
    }

    /// Scroll position in rows, part-row included.
    fn pos(app: &App) -> f64 {
        app.scroll[app.tab] as f64 + app.scroll_frac
    }

    #[test]
    fn touch_scrolling_follows_the_finger_pixel_by_pixel() {
        let mut app = App::new(0, true, true);
        app.cell_px = (8.0, 16.0);
        app.max_scroll = 50;
        app.on_touch_start(&[(100.0, 515.0)], 0.0);
        app.on_touch_move(&[(100.0, 500.0)], 100.0);
        assert_eq!(pos(&app), 0.0, "no jump when the finger starts moving");
        app.on_touch_move(&[(100.0, 500.0 - 16.0 * 3.0 - 4.0)], 300.0);
        assert_eq!(pos(&app), 3.25, "52 px up: 3¼ rows down the page");
        assert_eq!(app.scroll[0], 3);
        app.on_touch_move(&[(100.0, 500.0 - 16.0 * 2.0 - 12.0)], 600.0);
        assert_eq!(pos(&app), 2.75);
        // Held between rows while the finger rests.
        app.tick(16.0);
        assert_eq!(pos(&app), 2.75);
        app.on_touch_end(&[], (100.0, 500.0 - 16.0 * 2.0 - 12.0), 1000.0);
        assert!(!app.kinetic.gliding(), "a slow drag does not glide");
        // Released: it settles onto the nearest row, smoothly.
        app.tick(16.0);
        assert!(pos(&app) > 2.75 && pos(&app) < 3.0, "{}", pos(&app));
        for _ in 0..60 {
            app.tick(16.0);
        }
        assert_eq!((app.scroll[0], app.scroll_frac), (3, 0.0));
    }

    #[test]
    fn touch_scrolling_stops_at_the_top_and_bottom() {
        let mut app = App::new(0, true, true);
        app.cell_px = (8.0, 16.0);
        app.max_scroll = 2;
        app.on_touch_start(&[(100.0, 500.0)], 0.0);
        app.on_touch_move(&[(100.0, 600.0)], 300.0);
        assert_eq!(pos(&app), 0.0);
        app.on_touch_move(&[(100.0, 100.0)], 600.0);
        assert_eq!((app.scroll[0], app.scroll_frac), (2, 0.0));
    }

    #[test]
    fn keys_and_the_wheel_scroll_whole_rows() {
        let mut app = App::new(0, true, true);
        app.cell_px = (8.0, 16.0);
        app.max_scroll = 50;
        app.page_height = 10;
        app.on_touch_start(&[(100.0, 500.0)], 0.0);
        app.on_touch_move(&[(100.0, 490.0)], 300.0);
        app.on_wheel(24.0);
        assert_eq!((app.scroll[0], app.scroll_frac), (1, 0.0));
        app.on_touch_move(&[(100.0, 480.0)], 600.0);
        assert_ne!(app.scroll_frac, 0.0);
        app.on_key(&key(KeyCode::Char('j')));
        assert_eq!(app.scroll_frac, 0.0);
    }

    #[test]
    fn a_flick_keeps_scrolling_after_the_finger_lifts() {
        let (mut app, _) = flicked_app();
        let lifted = pos(&app);
        // From the first move on (t = 16 ms).
        assert_eq!(lifted, (2.0 * 80.0) / 16.0, "followed the finger");
        let mut per_frame = Vec::new();
        for _ in 0..300 {
            let before = pos(&app);
            app.tick(16.0);
            per_frame.push(pos(&app) - before);
        }
        let glide = pos(&app) - lifted;
        // About 2 px/ms × 325 ms of 16 px rows.
        assert!((38.0..=42.0).contains(&glide), "glided {glide} rows");
        assert!(per_frame[0] > 1.0, "starts gliding at once");
        // (The last half pixel may be closed in one step.)
        assert!(
            per_frame.windows(2).all(|w| w[1] <= w[0] + 0.5 / 16.0),
            "and only slows down"
        );
        assert_eq!(app.scroll_frac, 0.0, "comes to rest on a row");
    }

    #[test]
    fn a_glide_stops_at_the_end_of_the_page() {
        let (mut app, _) = flicked_app();
        app.max_scroll = 20;
        for _ in 0..10 {
            app.tick(16.0);
        }
        assert_eq!((app.scroll[0], app.scroll_frac), (20, 0.0));
        assert!(!app.kinetic.gliding());
    }

    #[test]
    fn a_tap_on_a_gliding_page_only_stops_it() {
        let (mut app, t) = flicked_app();
        app.tick(16.0);
        app.add_hit(Rect::new(0, 0, 80, 40), Action::Open("u".into()));
        let tap = MouseEvent {
            kind: MouseEventKind::SingleClick(MouseButton::Left),
            col: 3,
            row: 1,
            ctrl: false,
            alt: false,
            shift: false,
        };
        app.on_touch_start(&[(100.0, 300.0)], t + 40.0);
        app.on_touch_end(&[], (100.0, 300.0), t + 120.0);
        let stopped = pos(&app);
        app.tick(16.0);
        assert!((pos(&app) - stopped).abs() < 0.5, "stopped (and settling)");
        assert_eq!(app.on_mouse(&tap), None, "the tap's click is swallowed");
        assert_eq!(app.on_mouse(&tap), Some(Cmd::Open("u".into())));

        // On a page at rest, a tap clicks.
        for _ in 0..60 {
            app.tick(16.0);
        }
        app.on_touch_start(&[(100.0, 300.0)], t + 1500.0);
        app.on_touch_end(&[], (100.0, 300.0), t + 1560.0);
        assert_eq!(app.on_mouse(&tap), Some(Cmd::Open("u".into())));
    }

    #[test]
    fn switching_pages_stops_a_glide() {
        let (mut app, _) = flicked_app();
        app.set_tab(1);
        app.tick(16.0);
        assert_eq!(app.scroll[1], 0);
    }

    #[test]
    fn reveal_plays_only_on_the_first_visit_unless_motion_is_off() {
        let mut app = gallery_app(2);
        // Photo 0 mid-reveal, photo 1 not scrolled to yet.
        app.photo_reveal = vec![Some(300.0), None];
        assert_eq!(app.reveal_ms(0), Some(300.0));
        app.set_tab(0);
        app.set_tab(GALLERY_TAB);
        assert_eq!(
            app.photo_reveal,
            vec![Some(f32::INFINITY); 2],
            "later visits show them at once"
        );

        let mut app = gallery_app(2);
        app.motion = false;
        assert_eq!(app.reveal_ms(1), Some(f32::INFINITY));
    }

    #[test]
    fn viewer_ignores_out_of_range_photos() {
        let mut app = gallery_app(0);
        app.apply(Action::View(0));
        assert_eq!(app.viewer, None);
        app.apply(Action::ViewStep(1));
        assert_eq!(app.viewer, None);
    }

    /// The viewer open on photo 0 of 3, drawn with 10 × 20 px cells: the
    /// photo is 400 × 300 px at (0, 200), in an image area 400 × 600 px at
    /// (0, 100).
    fn viewer_app() -> App {
        let mut app = gallery_app(3);
        app.apply(Action::View(0));
        app.cell_px = (10.0, 20.0);
        app.viewer_box = Some((Rect::new(0, 10, 40, 15), Rect::new(0, 5, 40, 30)));
        app
    }

    fn click(col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::SingleClick(MouseButton::Left),
            col,
            row,
            ctrl: false,
            alt: false,
            shift: false,
        }
    }

    #[test]
    fn pinching_zooms_the_photo_around_the_fingers() {
        let mut app = viewer_app();
        app.on_touch_start(&[(150.0, 350.0)], 0.0);
        app.on_touch_start(&[(150.0, 350.0), (250.0, 350.0)], 10.0);
        app.on_touch_move(&[(100.0, 350.0), (300.0, 350.0)], 50.0);
        assert_eq!(app.zoom.scale, 2.0, "fingers twice as far apart");
        let photo = [0.0, 200.0, 400.0, 300.0];
        let under = app.zoom.point_at(photo, (200.0, 350.0));
        assert!((under.0 - 200.0).abs() < 1e-9 && (under.1 - 150.0).abs() < 1e-9);
        assert_eq!(
            app.zoom_for_download(),
            1.0,
            "sharper photo after the pinch"
        );

        // One finger lifts; the other moves the photo.
        app.on_touch_end(&[(300.0, 350.0)], (100.0, 350.0), 60.0);
        let before = app.zoom;
        app.on_touch_move(&[(250.0, 340.0)], 80.0);
        assert_eq!(app.zoom.tx, before.tx - 50.0);
        app.on_touch_end(&[], (250.0, 340.0), 90.0);
        assert_eq!(app.viewer, Some(0), "not a swipe");
        assert_eq!(app.zoom_for_download(), 2.0);

        // Zoomed in, a swipe moves the photo instead of changing it.
        app.on_touch_start(&[(300.0, 300.0)], 200.0);
        app.on_touch_move(&[(150.0, 300.0)], 220.0);
        app.on_touch_end(&[], (150.0, 300.0), 230.0);
        assert_eq!(app.viewer, Some(0));

        // Another photo starts unzoomed.
        app.on_key(&key(KeyCode::Right));
        assert_eq!((app.viewer, app.zoom), (Some(1), Zoom::NONE));
    }

    #[test]
    fn double_tap_zooms_in_and_back_out() {
        let mut app = viewer_app();
        app.add_hit(Rect::new(0, 10, 40, 15), Action::PhotoClick);
        let tap = |app: &mut App, t: f64| {
            app.on_touch_start(&[(200.0, 350.0)], t);
            app.on_touch_end(&[], (202.0, 351.0), t + 60.0);
            app.on_mouse(&click(20, 17))
        };
        assert_eq!(tap(&mut app, 0.0), None);
        assert_eq!(app.viewer, Some(0), "a tap on the photo does not step");
        assert!(!app.zoom.is_zoomed());
        tap(&mut app, 200.0);
        assert_eq!(app.zoom.scale, zoom::DOUBLE_TAP_SCALE);
        tap(&mut app, 1000.0);
        tap(&mut app, 1200.0);
        assert_eq!(app.zoom, Zoom::NONE, "double tap again: back out");

        // Too slow for a double tap.
        tap(&mut app, 2000.0);
        tap(&mut app, 2500.0);
        assert!(!app.zoom.is_zoomed());

        // A mouse click on the photo still shows the next one.
        app.on_mouse(&click(20, 17));
        assert_eq!(app.viewer, Some(1));
    }

    #[test]
    fn spreading_two_fingers_on_a_grid_photo_opens_and_zooms_it() {
        let mut app = gallery_app(3);
        app.cell_px = (10.0, 20.0);
        app.photo_clip = Rect::new(0, 5, 40, 30);
        app.photo_slots = vec![PhotoSlot {
            photo: 1,
            x: 0,
            y: 10,
            w: 40,
            h: 15,
            prefetch: false,
        }];
        app.on_touch_start(&[(150.0, 300.0), (250.0, 300.0)], 0.0);
        app.on_touch_move(&[(148.0, 300.0), (253.0, 300.0)], 16.0);
        assert_eq!(app.viewer, None, "a small wobble does nothing");
        app.on_touch_move(&[(130.0, 300.0), (270.0, 300.0)], 32.0);
        assert_eq!(app.viewer, Some(1));
        // The viewer is drawn, then the pinch zooms on from there.
        app.viewer_box = Some((Rect::new(0, 10, 40, 15), Rect::new(0, 5, 40, 30)));
        app.on_touch_move(&[(130.0, 300.0), (270.0, 300.0)], 48.0);
        app.on_touch_move(&[(60.0, 300.0), (340.0, 300.0)], 64.0);
        assert_eq!(app.zoom.scale, 2.0);
        app.on_touch_end(&[(340.0, 300.0)], (60.0, 300.0), 80.0);
        app.on_touch_end(&[], (340.0, 300.0), 90.0);
        assert_eq!(app.scroll[GALLERY_TAB], 0, "pinching does not scroll");
        assert!(!app.kinetic.gliding());

        // Two fingers off the photos neither open nor zoom anything.
        let mut app = gallery_app(3);
        app.on_touch_start(&[(150.0, 30.0), (250.0, 30.0)], 0.0);
        app.on_touch_move(&[(50.0, 30.0), (350.0, 30.0)], 16.0);
        assert_eq!((app.viewer, app.zoom), (None, Zoom::NONE));
    }

    #[test]
    fn help_swallows_navigation() {
        let mut app = App::new(0, true, true);
        app.on_key(&key(KeyCode::Char('?')));
        assert!(app.help);
        app.on_key(&key(KeyCode::Char('2')));
        assert_eq!(app.tab, 0);
        app.on_key(&key(KeyCode::Esc));
        assert!(!app.help);
    }
}
