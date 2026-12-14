//! A tiny snowfall particle system. Flakes are drawn only into empty cells
//! that carry the page background, so they fall "behind" the text.

use ratzilla::ratatui::{buffer::Buffer, layout::Rect, style::Color};

use crate::theme::Theme;

/// One flake per this many cells.
const CELLS_PER_FLAKE: usize = 140;

struct Flake {
    x: f32,
    y: f32,
    /// Rows per second.
    speed: f32,
    phase: f32,
    /// 0 = far (small, dim), 2 = near (big, bright).
    depth: u8,
}

pub struct Snow {
    flakes: Vec<Flake>,
    rng: u64,
    size: (u16, u16),
    time: f32,
}

impl Snow {
    pub fn new(seed: u64) -> Self {
        Self {
            flakes: Vec::new(),
            rng: seed | 1,
            size: (0, 0),
            time: 0.0,
        }
    }

    /// xorshift64* → [0, 1)
    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 40) as f32 / (1u64 << 24) as f32
    }

    fn spawn(&mut self, w: f32, h: f32, anywhere: bool) -> Flake {
        let r = self.rand();
        let depth = if r < 0.55 {
            0
        } else if r < 0.85 {
            1
        } else {
            2
        };
        let base = [1.2, 2.2, 3.4][depth as usize];
        Flake {
            x: self.rand() * w,
            y: if anywhere {
                self.rand() * h
            } else {
                -self.rand() * 3.0
            },
            speed: base + self.rand() * 1.2,
            phase: self.rand() * std::f32::consts::TAU,
            depth,
        }
    }

    /// Advances the simulation by `dt` seconds within `area`.
    pub fn update(&mut self, dt: f32, area: Rect) {
        let (w, h) = (area.width as f32, area.height as f32);
        if (area.width, area.height) != self.size {
            self.size = (area.width, area.height);
            let target = (area.width as usize * area.height as usize) / CELLS_PER_FLAKE;
            self.flakes.truncate(target);
            while self.flakes.len() < target {
                let f = self.spawn(w, h, true);
                self.flakes.push(f);
            }
            for f in &mut self.flakes {
                f.x = f.x.min(w - 1.0).max(0.0);
            }
        }
        self.time += dt;
        for i in 0..self.flakes.len() {
            let f = &mut self.flakes[i];
            f.y += f.speed * dt;
            if f.y >= h {
                self.flakes[i] = self.spawn(w, h, false);
            }
        }
    }

    /// Draws the flakes of `area` (where they fall) that are inside `buf`
    /// (which may cover only part of it).
    pub fn render(&self, buf: &mut Buffer, area: Rect, theme: &Theme) {
        let inside = buf.area.intersection(area);
        for f in &self.flakes {
            // Gentle sideways sway.
            let sway = (self.time * 0.6 + f.phase).sin() * (0.6 + f.depth as f32 * 0.4);
            let x = (f.x + sway).round();
            let y = f.y.floor();
            if x < 0.0 || y < 0.0 || x >= area.width as f32 || y >= area.height as f32 {
                continue;
            }
            let (cx, cy) = (area.x + x as u16, area.y + y as u16);
            if cx < inside.x || cx >= inside.right() || cy < inside.y || cy >= inside.bottom() {
                continue;
            }
            // Only land in open space: the cell and both horizontal neighbours
            // must be empty, so a flake never sits between two words.
            let is_open = |buf: &Buffer, x: u16| {
                if x < inside.x || x >= inside.right() {
                    return true;
                }
                let c = &buf[(x, cy)];
                c.symbol() == " " && (c.bg == theme.bg || c.bg == Color::Reset)
            };
            if !(is_open(buf, cx) && is_open(buf, cx.wrapping_sub(1)) && is_open(buf, cx + 1)) {
                continue;
            }
            let cell = &mut buf[(cx, cy)];
            let (sym, fg) = match f.depth {
                0 => ("·", theme.dim),
                1 => ("•", theme.accent),
                _ => ("❄", theme.fg),
            };
            cell.set_symbol(sym).set_fg(fg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::NORD;

    #[test]
    fn density_follows_area_and_flakes_stay_inside() {
        let area = Rect::new(0, 0, 70, 20);
        let mut snow = Snow::new(42);
        for _ in 0..200 {
            snow.update(0.05, area);
        }
        assert_eq!(snow.flakes.len(), 70 * 20 / CELLS_PER_FLAKE);
        assert!(snow.flakes.iter().all(|f| f.y < 20.0 && f.x < 70.0));
    }

    #[test]
    fn never_lands_between_words() {
        let area = Rect::new(0, 0, 3, 1);
        let mut buf = Buffer::empty(area);
        buf.set_string(0, 0, "a b", ratzilla::ratatui::style::Style::new());
        let mut snow = Snow::new(1);
        snow.flakes = vec![Flake {
            x: 1.0,
            y: 0.0,
            speed: 0.0,
            phase: 0.0,
            depth: 2,
        }];
        snow.render(&mut buf, area, &NORD);
        assert_eq!(buf[(1, 0)].symbol(), " ");
    }

    #[test]
    fn draws_only_inside_the_buffer() {
        let area = Rect::new(0, 0, 30, 10);
        let mut snow = Snow::new(3);
        snow.update(0.1, area);
        let part = Rect::new(5, 2, 10, 3);
        let mut buf = Buffer::empty(part);
        snow.render(&mut buf, area, &NORD);
        let mut full = Buffer::empty(area);
        snow.render(&mut full, area, &NORD);
        // Every flake inside the part is drawn there too, nothing else.
        for y in part.top()..part.bottom() {
            for x in part.left() + 1..part.right() - 1 {
                assert_eq!(buf[(x, y)].symbol(), full[(x, y)].symbol(), "{x},{y}");
            }
        }
    }

    #[test]
    fn never_overwrites_text() {
        let area = Rect::new(0, 0, 30, 10);
        let mut buf = Buffer::empty(area);
        for y in 0..10 {
            buf.set_string(0, y, "x".repeat(30), ratzilla::ratatui::style::Style::new());
        }
        let mut snow = Snow::new(7);
        snow.update(0.1, area);
        snow.render(&mut buf, area, &NORD);
        assert!(buf.content.iter().all(|c| c.symbol() == "x"));
    }
}
