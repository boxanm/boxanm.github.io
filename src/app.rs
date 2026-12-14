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
    pub scroll: [usize; TAB_COUNT],
    pub selected: [usize; TAB_COUNT],
    /// Scroll the selected item into view on the next render.
    pub follow_selection: bool,
    pub theme_idx: usize,
    pub snow_on: bool,
    pub help: bool,
    /// Photo shown in the viewer (gallery page), if any.
    pub viewer: Option<usize>,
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
    /// Photos drawn this frame, and the area they are clipped to.
    pub photo_slots: Vec<PhotoSlot>,
    pub photo_clip: Rect,

    // ── pointer / gestures ──
    pub hover: Option<(u16, u16)>,
    pub pointer_shown: bool,
    pub wheel_acc: f64,
    /// Finger y at which the touch scroll position was last anchored.
    pub touch_y: Option<f64>,
    /// Where the current touch started (for swipes in the viewer).
    pub touch_start: Option<(f64, f64)>,
    /// Momentum after a flick.
    pub kinetic: Kinetic,
    /// Glide distance not yet scrolled (less than one row), in px.
    pub glide_px: f64,
    /// The current touch stopped a glide, so the click that the browser
    /// sends for it must not also open or select anything.
    pub swallow_click: bool,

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
            selected: [0; TAB_COUNT],
            follow_selection: false,
            theme_idx: theme_idx.min(THEMES.len() - 1),
            snow_on,
            help: false,
            viewer: None,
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
            photo_slots: Vec::new(),
            photo_clip: Rect::default(),
            hover: None,
            pointer_shown: false,
            wheel_acc: 0.0,
            touch_y: None,
            touch_start: None,
            kinetic: Kinetic::default(),
            glide_px: 0.0,
            swallow_click: false,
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

    pub fn scroll_by(&mut self, delta: isize) {
        let s = &mut self.scroll[self.tab];
        *s = s.saturating_add_signed(delta).min(self.max_scroll);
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
        }
    }

    // ─────────────────────────────── input ────────────────────────────────

    /// Handles a key press. Returns whether the key was used (so the browser
    /// default can be suppressed) and an optional side effect.
    pub fn on_key(&mut self, key: &KeyEvent) -> (bool, Option<Cmd>) {
        // Any key skips the boot animation and stops a touch glide.
        self.boot_fx = None;
        self.stop_glide();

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
                if std::mem::take(&mut self.swallow_click) {
                    return None; // the tap that stopped a glide
                }
                match self.hit_at(ev.col, ev.row) {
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

    /// A finger touches the screen at `x`, `y` (CSS px) at time `t_ms`.
    pub fn on_touch_start(&mut self, x: f64, y: f64, t_ms: f64) {
        // Like a native scroll view, a tap on a gliding page only stops it.
        self.swallow_click = self.kinetic.press(t_ms, y);
        self.glide_px = 0.0;
        self.touch_y = Some(y);
        self.touch_start = Some((x, y));
    }

    pub fn on_touch_move(&mut self, y: f64, t_ms: f64) {
        if self.viewer.is_some() {
            return;
        }
        self.kinetic.track(t_ms, y);
        if let Some(prev) = self.touch_y {
            let row = self.row_px();
            let rows = ((prev - y) / row).trunc();
            if rows != 0.0 {
                self.scroll_by(rows as isize);
                self.touch_y = Some(prev - rows * row);
            }
        }
    }

    /// End of a touch. A flick makes the page glide on. In the viewer, a
    /// horizontal swipe changes the photo and a swipe down closes it.
    pub fn on_touch_end(&mut self, x: f64, y: f64, t_ms: f64) {
        self.touch_y = None;
        let Some((sx, sy)) = self.touch_start.take() else {
            return;
        };
        let (dx, dy) = (x - sx, y - sy);
        if dx.hypot(dy) > 10.0 {
            // A drag, not a tap: the browser sends no click for it.
            self.swallow_click = false;
        }
        if self.viewer.is_none() {
            self.kinetic.release(t_ms);
            return;
        }
        if dx.abs() > 40.0 && dx.abs() > 1.5 * dy.abs() {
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
        self.kinetic.stop();
    }

    /// Once per frame: advances a glide by `dt_ms`.
    pub fn tick(&mut self, dt_ms: f64) {
        if !self.kinetic.gliding() {
            return;
        }
        self.glide_px += self.kinetic.step(dt_ms);
        let row = self.row_px();
        let rows = (self.glide_px / row).trunc();
        if rows != 0.0 {
            self.glide_px -= rows * row;
            let before = self.scroll[self.tab];
            self.scroll_by(rows as isize);
            if self.scroll[self.tab] == before {
                self.stop_glide(); // reached the top or the bottom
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
        app.on_touch_start(300.0, 400.0, 0.0);
        app.on_touch_end(150.0, 420.0, 100.0);
        assert_eq!(app.viewer, Some(1), "swipe left: next");
        app.on_touch_start(100.0, 400.0, 0.0);
        app.on_touch_end(260.0, 380.0, 100.0);
        assert_eq!(app.viewer, Some(0), "swipe right: previous");
        app.on_touch_start(100.0, 400.0, 0.0);
        app.on_touch_end(105.0, 405.0, 100.0);
        assert_eq!(app.viewer, Some(0), "a tap is not a swipe");
        app.on_touch_start(100.0, 300.0, 0.0);
        app.on_touch_end(110.0, 450.0, 100.0);
        assert_eq!(app.viewer, None, "swipe down: close");
    }

    /// An app with a long page, 16 px rows, and a flick upwards at
    /// 2 px/ms (60 Hz touch events) that ends at `t`.
    fn flicked_app() -> (App, f64) {
        let mut app = App::new(0, true, true);
        app.cell_px = (8.0, 16.0);
        app.max_scroll = 1000;
        let mut t = 0.0;
        app.on_touch_start(100.0, 800.0, t);
        while t < 96.0 {
            t += 16.0;
            app.on_touch_move(800.0 - 2.0 * t, t);
        }
        app.on_touch_end(100.0, 800.0 - 2.0 * t, t + 4.0);
        (app, t + 4.0)
    }

    #[test]
    fn touch_scrolling_follows_the_finger_row_by_row() {
        let mut app = App::new(0, true, true);
        app.cell_px = (8.0, 16.0);
        app.max_scroll = 50;
        app.on_touch_start(100.0, 500.0, 0.0);
        app.on_touch_move(500.0 - 16.0 * 3.0 - 5.0, 300.0);
        assert_eq!(app.scroll[0], 3, "three rows up: three rows down the page");
        app.on_touch_move(500.0 - 16.0 * 4.0, 600.0);
        assert_eq!(app.scroll[0], 4, "the part-row carried over");
        app.on_touch_move(500.0 - 16.0 * 2.0, 900.0);
        assert_eq!(app.scroll[0], 2);
        app.on_touch_end(100.0, 500.0 - 16.0 * 2.0, 1000.0);
        app.tick(16.0);
        assert_eq!(app.scroll[0], 2, "a slow drag does not glide");
    }

    #[test]
    fn a_flick_keeps_scrolling_after_the_finger_lifts() {
        let (mut app, _) = flicked_app();
        let lifted = app.scroll[0];
        assert_eq!(lifted, (2 * 96) / 16, "followed the finger");
        let mut per_frame = Vec::new();
        for _ in 0..200 {
            let before = app.scroll[0];
            app.tick(16.0);
            per_frame.push(app.scroll[0] - before);
        }
        let glide = app.scroll[0] - lifted;
        // About 2 px/ms × 325 ms of 16 px rows.
        assert!((35..=42).contains(&glide), "glided {glide} rows");
        assert!(per_frame[0] >= 1, "starts gliding at once");
        assert_eq!(per_frame[199], 0, "and comes to rest");
    }

    #[test]
    fn a_glide_stops_at_the_end_of_the_page() {
        let (mut app, _) = flicked_app();
        app.max_scroll = 20;
        for _ in 0..10 {
            app.tick(16.0);
        }
        assert_eq!(app.scroll[0], 20);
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
        app.on_touch_start(100.0, 300.0, t + 40.0);
        app.on_touch_end(100.0, 300.0, t + 120.0);
        let stopped = app.scroll[0];
        app.tick(16.0);
        assert_eq!(app.scroll[0], stopped, "stopped");
        assert_eq!(app.on_mouse(&tap), None, "the tap's click is swallowed");
        assert_eq!(app.on_mouse(&tap), Some(Cmd::Open("u".into())));

        // On a page at rest, a tap clicks.
        app.on_touch_start(100.0, 300.0, t + 500.0);
        app.on_touch_end(100.0, 300.0, t + 560.0);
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
