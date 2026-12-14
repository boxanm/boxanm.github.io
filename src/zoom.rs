//! Zooming into the photo in the viewer (pinch, double tap) and moving the
//! zoomed photo around (drag).
//!
//! The photo's `<picture>` element keeps its place over its cells; the zoom
//! is a CSS transform on it (`overlay.rs`), clipped to the viewer's image
//! area. Browser-free: all positions are CSS px relative to the canvas.

/// Furthest zoom, relative to the photo fitted in the viewer.
pub const MAX_SCALE: f64 = 4.0;
/// Zoom of a double tap.
pub const DOUBLE_TAP_SCALE: f64 = 2.5;

/// left, top, width, height in CSS px.
pub type Box = [f64; 4];

/// The zoomed photo is scaled by `scale` about its top-left corner, then
/// moved by `tx`, `ty` (CSS px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoom {
    pub scale: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Zoom {
    pub const NONE: Zoom = Zoom {
        scale: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    pub fn is_zoomed(&self) -> bool {
        self.scale > 1.001
    }

    /// The point of the (unzoomed) photo shown at `p`, in px from the
    /// photo's top-left corner.
    pub fn point_at(&self, photo: Box, p: (f64, f64)) -> (f64, f64) {
        (
            (p.0 - photo[0] - self.tx) / self.scale,
            (p.1 - photo[1] - self.ty) / self.scale,
        )
    }

    /// Zoomed by `scale`, with the photo point `q` (see [`Self::point_at`])
    /// shown at `p` (as far as [`Self::clamped`] allows).
    pub fn anchored(scale: f64, photo: Box, clip: Box, q: (f64, f64), p: (f64, f64)) -> Zoom {
        let scale = scale.clamp(1.0, MAX_SCALE);
        Zoom {
            scale,
            tx: p.0 - photo[0] - q.0 * scale,
            ty: p.1 - photo[1] - q.1 * scale,
        }
        .clamped(photo, clip)
    }

    /// Keeps the zoomed photo where it can be seen: along an axis where it is
    /// larger than the image area `clip` it covers the area (no empty margin
    /// opens on one side), and where it is smaller it stays centred on the
    /// unzoomed photo.
    pub fn clamped(self, photo: Box, clip: Box) -> Zoom {
        let scale = self.scale.clamp(1.0, MAX_SCALE);
        let axis = |t: f64, start: f64, len: f64, clip_start: f64, clip_len: f64| {
            let shown = len * scale;
            if shown <= clip_len {
                -(scale - 1.0) * len / 2.0
            } else {
                t.clamp(clip_start + clip_len - shown - start, clip_start - start)
            }
        };
        Zoom {
            scale,
            tx: axis(self.tx, photo[0], photo[2], clip[0], clip[2]),
            ty: axis(self.ty, photo[1], photo[3], clip[1], clip[3]),
        }
    }

    /// The CSS `transform` (with `transform-origin: 0 0`).
    pub fn css(&self) -> String {
        if self.is_zoomed() {
            format!(
                "translate({:.2}px, {:.2}px) scale({:.4})",
                self.tx, self.ty, self.scale
            )
        } else {
            "none".to_string()
        }
    }
}

pub fn contains(b: Box, p: (f64, f64)) -> bool {
    p.0 >= b[0] && p.0 < b[0] + b[2] && p.1 >= b[1] && p.1 < b[1] + b[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wide photo across the full width of a tall image area (a phone).
    const CLIP: Box = [0.0, 100.0, 400.0, 600.0];
    const PHOTO: Box = [0.0, 250.0, 400.0, 300.0];

    /// Where the zoomed photo is shown.
    fn shown(z: Zoom, photo: Box) -> Box {
        [
            photo[0] + z.tx,
            photo[1] + z.ty,
            photo[2] * z.scale,
            photo[3] * z.scale,
        ]
    }

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
    }

    #[test]
    fn zooming_keeps_the_point_under_the_fingers() {
        let p = (200.0, 400.0);
        let q = Zoom::NONE.point_at(PHOTO, p);
        let z = Zoom::anchored(2.0, PHOTO, CLIP, q, p);
        assert_eq!(z.scale, 2.0);
        assert!(close(z.point_at(PHOTO, p), q));
        // The fingers move: the point follows them.
        let z = Zoom::anchored(3.0, PHOTO, CLIP, q, (220.0, 420.0));
        assert!(close(z.point_at(PHOTO, (220.0, 420.0)), q));
    }

    #[test]
    fn the_zoomed_photo_covers_the_area_and_never_leaves_a_margin() {
        // Pinch near the photo's left edge, fingers moving right: the photo
        // stops at the area's left edge.
        let q = Zoom::NONE.point_at(PHOTO, (10.0, 400.0));
        let z = Zoom::anchored(2.0, PHOTO, CLIP, q, (100.0, 400.0));
        let [x, y, w, h] = shown(z, PHOTO);
        assert_eq!(x, 0.0, "flush with the left edge");
        assert!(x + w >= CLIP[0] + CLIP[2]);
        // 600 px tall, exactly the area: it fills it.
        assert_eq!((y, h), (100.0, 600.0));

        // Dragged far away, it stays put at the edges.
        let z = Zoom {
            tx: 5000.0,
            ty: -5000.0,
            ..z
        }
        .clamped(PHOTO, CLIP);
        let [x, y, w, h] = shown(z, PHOTO);
        assert_eq!(x, 0.0);
        assert_eq!(y + h, 700.0);
        assert_eq!(w, 800.0);
    }

    #[test]
    fn a_photo_smaller_than_the_area_stays_centred() {
        let z = Zoom {
            scale: 1.5,
            tx: 0.0,
            ty: 0.0,
        }
        .clamped(PHOTO, CLIP);
        let [_, y, _, h] = shown(z, PHOTO);
        // 450 px tall in a 600 px area: centred where the photo was.
        assert_eq!(y + h / 2.0, PHOTO[1] + PHOTO[3] / 2.0);
    }

    #[test]
    fn scale_is_limited() {
        let q = (0.0, 0.0);
        assert_eq!(
            Zoom::anchored(10.0, PHOTO, CLIP, q, (0.0, 250.0)).scale,
            MAX_SCALE
        );
        assert_eq!(
            Zoom::anchored(0.2, PHOTO, CLIP, q, (0.0, 250.0)),
            Zoom::NONE
        );
    }

    #[test]
    fn css_transform() {
        assert_eq!(Zoom::NONE.css(), "none");
        let z = Zoom {
            scale: 2.0,
            tx: -10.0,
            ty: 5.5,
        };
        assert_eq!(z.css(), "translate(-10.00px, 5.50px) scale(2.0000)");
    }
}
