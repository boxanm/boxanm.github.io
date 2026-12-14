//! Kinetic (momentum) scrolling for touch screens: after a flick the page
//! keeps gliding and slows down smoothly, like a native scroll view.
//!
//! Browser-free: `App` feeds it finger positions with their event times and
//! asks it, once per frame, how far to scroll.

/// The glide loses about 63% of its speed every this many ms (exponential
/// decay, as in native scroll views).
const TIME_CONSTANT_MS: f64 = 325.0;
/// The release speed is measured over the finger's last this many ms.
const VELOCITY_WINDOW_MS: f64 = 80.0;
/// A finger that rested this long before lifting does not flick.
const REST_MS: f64 = 40.0;
/// Slower releases (px per ms) do not glide.
const MIN_FLING_SPEED: f64 = 0.25;
/// A glide stops once it has less than this far (px) left to go.
const STOP_PX: f64 = 0.5;
/// Upper bound on the glide speed (px per ms).
const MAX_SPEED: f64 = 8.0;

#[derive(Debug, Default)]
pub struct Kinetic {
    /// Recent finger positions: (event time in ms, y in px).
    samples: Vec<(f64, f64)>,
    /// Speed of the current glide in px per ms. Positive scrolls down
    /// (towards the end of the page), like a finger moving up.
    velocity: f64,
}

impl Kinetic {
    /// A finger touches the screen: any glide stops (like a tap on a native
    /// scroll view). Returns whether a glide was running.
    pub fn press(&mut self, t_ms: f64, y: f64) -> bool {
        let was_gliding = self.gliding();
        self.velocity = 0.0;
        self.samples.clear();
        self.samples.push((t_ms, y));
        was_gliding
    }

    /// The finger moved.
    pub fn track(&mut self, t_ms: f64, y: f64) {
        // Keep the last VELOCITY_WINDOW_MS, plus the sample just before it,
        // so that browsers with slow touch events still give two points.
        let start = t_ms - VELOCITY_WINDOW_MS;
        let old = self.samples.iter().take_while(|&&(t, _)| t < start).count();
        self.samples.drain(..old.saturating_sub(1));
        self.samples.push((t_ms, y));
    }

    /// The finger lifted: glide on at its speed, if it was fast enough and
    /// still moving.
    pub fn release(&mut self, t_ms: f64) {
        let samples = std::mem::take(&mut self.samples);
        let Some(&(t1, y1)) = samples.last() else {
            return;
        };
        // Speed over the last VELOCITY_WINDOW_MS (or the closest span).
        let start = t_ms - VELOCITY_WINDOW_MS;
        let first = samples.iter().rposition(|&(t, _)| t <= start).unwrap_or(0);
        let (t0, y0) = samples[first];
        if t1 - t0 < 1.0 || t_ms - t1 > REST_MS {
            return;
        }
        let v = (y0 - y1) / (t1 - t0);
        if v.abs() >= MIN_FLING_SPEED {
            self.velocity = v.clamp(-MAX_SPEED, MAX_SPEED);
        }
    }

    /// Advances the glide by `dt_ms` and returns how far to scroll, in px
    /// (positive: down).
    pub fn step(&mut self, dt_ms: f64) -> f64 {
        if !self.gliding() || dt_ms <= 0.0 {
            return 0.0;
        }
        let decay = (-dt_ms / TIME_CONSTANT_MS).exp();
        let distance = self.velocity * TIME_CONSTANT_MS * (1.0 - decay);
        self.velocity *= decay;
        if self.remaining().abs() < STOP_PX {
            self.velocity = 0.0;
        }
        distance
    }

    /// How far the current glide will still go, in px (positive: down).
    pub fn remaining(&self) -> f64 {
        self.velocity * TIME_CONSTANT_MS
    }

    /// Adjusts the glide's speed so that it comes to rest after `distance`
    /// px (e.g. exactly on a row). Only meant for small corrections.
    pub fn aim(&mut self, distance: f64) {
        if self.gliding() {
            self.velocity = distance / TIME_CONSTANT_MS;
        }
    }

    pub fn stop(&mut self) {
        self.velocity = 0.0;
        self.samples.clear();
    }

    pub fn gliding(&self) -> bool {
        self.velocity != 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A finger moving `speed` px/ms upwards for 100 ms, at 60 Hz.
    fn flick(k: &mut Kinetic, speed: f64) -> f64 {
        let mut t = 0.0;
        k.press(t, 1000.0);
        while t < 100.0 {
            t += 16.0;
            k.track(t, 1000.0 - speed * t);
        }
        t
    }

    #[test]
    fn a_flick_glides_and_slows_down_to_a_stop() {
        let mut k = Kinetic::default();
        let t = flick(&mut k, 2.0);
        k.release(t + 5.0);
        assert!(k.gliding());
        let steps: Vec<f64> = (0..400).map(|_| k.step(16.0)).collect();
        assert!(
            steps[0] > 25.0 && steps[0] < 32.0,
            "starts at the finger's speed"
        );
        assert!(steps.windows(2).all(|w| w[1] <= w[0]), "only slows down");
        assert!(!k.gliding(), "stops eventually");
        // Total glide ≈ speed × time constant.
        let total: f64 = steps.iter().sum();
        assert!((total - 2.0 * TIME_CONSTANT_MS).abs() < 20.0, "{total}");
    }

    #[test]
    fn flicking_down_glides_up() {
        let mut k = Kinetic::default();
        let t = flick(&mut k, -1.5);
        k.release(t);
        assert!(k.step(16.0) < 0.0);
    }

    #[test]
    fn slow_drags_and_resting_fingers_do_not_glide() {
        let mut k = Kinetic::default();
        let t = flick(&mut k, 0.1);
        k.release(t);
        assert!(!k.gliding(), "too slow");

        let t = flick(&mut k, 2.0);
        k.release(t + 100.0);
        assert!(!k.gliding(), "the finger stopped before lifting");

        k.press(0.0, 500.0);
        k.release(10.0);
        assert!(!k.gliding(), "a tap");
    }

    #[test]
    fn a_touch_stops_the_glide() {
        let mut k = Kinetic::default();
        let t = flick(&mut k, 3.0);
        k.release(t);
        k.step(16.0);
        assert!(k.press(t + 50.0, 400.0), "reports that it stopped a glide");
        assert_eq!(k.step(16.0), 0.0);
        assert!(!k.press(t + 90.0, 400.0));
    }

    #[test]
    fn slow_touch_event_rates_still_glide() {
        // One touch event every 50 ms: only one falls in the window.
        let mut k = Kinetic::default();
        k.press(0.0, 600.0);
        for i in 1..=4 {
            k.track(50.0 * i as f64, 600.0 - 40.0 * i as f64);
        }
        k.release(230.0);
        let first = k.step(16.0);
        assert!(first > 0.0, "glides at 0.8 px/ms: {first}");
        assert!((first - 0.8 * 16.0).abs() < 1.0, "{first}");
    }

    #[test]
    fn a_glide_can_be_aimed_at_a_resting_point() {
        let mut k = Kinetic::default();
        let t = flick(&mut k, 2.0);
        k.release(t);
        assert!((k.remaining() - 650.0).abs() < 1e-6);
        k.aim(640.0);
        let total: f64 = (0..1000).map(|_| k.step(16.0)).sum();
        assert!(total < 640.0 && total > 636.0, "{total}");
    }

    #[test]
    fn speed_is_capped() {
        let mut k = Kinetic::default();
        let t = flick(&mut k, 50.0);
        k.release(t);
        assert!(k.step(1.0) <= MAX_SPEED);
    }
}
