//! Adapted from the user's Quiet Battery reference, src/glyph.rs.
//! This module and its contours retain the PolyForm Noncommercial license.
//! See assets/taskbar-icons/LICENSE and NOTICE.
//! Taskbar glyphs preserving the supplied reference's proportions.
//!
//! Reference contours are extracted at subpixel precision and integrated at
//! the final display size. Each device keeps its own width in a shared 21 px
//! height, so the mouse, keyboard, gamepad and wireless marks retain their
//! original proportions. The fallback symbols use smooth constant-width strokes.
use crate::tray_prefs::TrayKind as DeviceKind;
#[path = "../../assets/taskbar-icons/glyph_art.rs"]
mod art;
use art::{Artwork, GAMEPAD, KEYBOARD, MOUSE};
use std::f32::consts::PI;

const SAMPLES: i32 = 8;
const STROKE: f32 = 0.05;
type Point = [f32; 2];

fn artwork(kind: DeviceKind) -> Option<&'static Artwork> {
    match kind {
        DeviceKind::Mouse => Some(&MOUSE),
        DeviceKind::Keyboard => Some(&KEYBOARD),
        DeviceKind::Gamepad => Some(&GAMEPAD),
        _ => None,
    }
}

pub(crate) fn width(kind: DeviceKind, size: i32) -> i32 {
    let size = size.max(1);
    artwork(kind).map_or(size, |art| (art.width * size as f32 - 0.0001).ceil() as i32)
}

/// Row-major coverage (0..=1); width(kind, size) columns by size rows.
pub(crate) fn draw(kind: DeviceKind, size: i32) -> Vec<f32> {
    let n = size.max(1);
    if let Some(art) = artwork(kind) {
        return fill(art, n, width(kind, n));
    }
    let mut canvas = Canvas::new(n);
    match kind {
        DeviceKind::Headset => headset(&mut canvas),
        _ => generic(&mut canvas),
    }
    let mut pixels = canvas.finish();
    if kind == DeviceKind::Headset {
        // Use the same wireless contours as the keyboard, centered above the
        // headset without changing the reference's outline or stroke weight.
        let signal_width = (KEYBOARD.width * n as f32 - 0.0001).ceil() as i32;
        let signal = fill(&KEYBOARD, n, signal_width);
        let offset = (signal_width - n) / 2;
        for y in 0..(n as f32 * 0.25).ceil() as i32 {
            for x in 0..n {
                let sx = x + offset;
                if (0..signal_width).contains(&sx) {
                    let i = (y * n + x) as usize;
                    pixels[i] = pixels[i].max(signal[(y * signal_width + sx) as usize]);
                }
            }
        }
    }
    pixels
}

/// Even-odd spans: 32 vertical subpixel samples and exact horizontal overlap.
fn fill(art: &Artwork, size: i32, width: i32) -> Vec<f32> {
    const ROW_SAMPLES: i32 = 32;
    let mut coverage = vec![0.0; (size * width) as usize];
    let pad = (width as f32 - art.width * size as f32) * 0.5;
    let mut crossings = Vec::new();
    for row in 0..size {
        for sample in 0..ROW_SAMPLES {
            let y = (row as f32 + (sample as f32 + 0.5) / ROW_SAMPLES as f32) / size as f32;
            crossings.clear();
            for contour in art.contours {
                for i in 0..contour.len() {
                    let (x1, y1) = contour[i];
                    let (x2, y2) = contour[(i + 1) % contour.len()];
                    if (y1 <= y) != (y2 <= y) {
                        crossings.push((x1 + (x2 - x1) * (y - y1) / (y2 - y1)) * size as f32 + pad);
                    }
                }
            }
            crossings.sort_by(f32::total_cmp);
            for span in crossings.chunks_exact(2) {
                let left = span[0].clamp(0.0, width as f32);
                let right = span[1].clamp(0.0, width as f32);
                for x in left.floor() as i32..right.ceil() as i32 {
                    let overlap = (right.min((x + 1) as f32) - left.max(x as f32)).max(0.0);
                    coverage[(row * width + x) as usize] += overlap / ROW_SAMPLES as f32;
                }
            }
        }
    }
    coverage
}

struct Canvas {
    n: i32,
    coverage: Vec<f32>,
}

impl Canvas {
    fn new(size: i32) -> Self {
        let n = size * SAMPLES;
        Self {
            n,
            coverage: vec![0.0; (n * n) as usize],
        }
    }

    /// Keep the union at subpixel resolution, before reducing to output pixels.
    fn splat<F: Fn(Point) -> f32>(&mut self, distance: F) {
        self.splat_bounds([0, 0, self.n, self.n], distance);
    }

    fn splat_bounds<F: Fn(Point) -> f32>(&mut self, bounds: [i32; 4], distance: F) {
        let n = self.n as f32;
        for y in bounds[1]..bounds[3] {
            for x in bounds[0]..bounds[2] {
                let point = [(x as f32 + 0.5) / n, (y as f32 + 0.5) / n];
                let alpha = (0.5 - distance(point) * n).clamp(0.0, 1.0);
                let slot = &mut self.coverage[(y * self.n + x) as usize];
                *slot = slot.max(alpha);
            }
        }
    }

    fn finish(self) -> Vec<f32> {
        let size = self.n / SAMPLES;
        let mut pixels = vec![0.0; (size * size) as usize];
        for y in 0..self.n {
            for x in 0..self.n {
                pixels[((y / SAMPLES) * size + x / SAMPLES) as usize] +=
                    self.coverage[(y * self.n + x) as usize] / (SAMPLES * SAMPLES) as f32;
            }
        }
        pixels
    }

    /// Rasterize only each segment's bounds, keeping the subpixel union so
    /// adjacent segments have the same round joins as one distance field.
    fn stroke(&mut self, points: &[Point], weight: f32) {
        let half = weight * 0.5;
        let n = self.n as f32;
        let margin = half + 0.5 / n;
        for pair in points.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let bounds = [
                ((a[0].min(b[0]) - margin) * n).floor() as i32,
                ((a[1].min(b[1]) - margin) * n).floor() as i32,
                ((a[0].max(b[0]) + margin) * n).ceil() as i32,
                ((a[1].max(b[1]) + margin) * n).ceil() as i32,
            ]
            .map(|value| value.clamp(0, self.n));
            self.splat_bounds(bounds, |point| segment_distance(point, a, b) - half);
        }
    }

    fn line(&mut self, from: Point, to: Point, weight: f32) {
        self.stroke(&[from, to], weight);
    }

    fn rect(&mut self, center: Point, half: Point, radius: f32, weight: f32) {
        self.splat(|point| rounded_rect(point, center, half, radius).abs() - weight * 0.5);
    }

    fn arc(&mut self, center: Point, radius: f32, from: f32, to: f32, weight: f32) {
        let steps = ((to - from).abs() * radius * self.n as f32 / SAMPLES as f32)
            .ceil()
            .max(12.0) as i32;
        let points: Vec<_> = (0..=steps)
            .map(|step| {
                let angle = from + (to - from) * step as f32 / steps as f32;
                [
                    center[0] + radius * angle.cos(),
                    center[1] + radius * angle.sin(),
                ]
            })
            .collect();
        self.stroke(&points, weight);
    }
}

fn distance(a: Point, b: Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn segment_distance(point: Point, a: Point, b: Point) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [point[0] - a[0], point[1] - a[1]];
    let length = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if length <= f32::EPSILON {
        0.0
    } else {
        ((ap[0] * ab[0] + ap[1] * ab[1]) / length).clamp(0.0, 1.0)
    };
    distance(point, [a[0] + ab[0] * t, a[1] + ab[1] * t])
}

fn rounded_rect(point: Point, center: Point, half: Point, radius: f32) -> f32 {
    let r = radius.min(half[0]).min(half[1]).max(0.0);
    let qx = (point[0] - center[0]).abs() - (half[0] - r);
    let qy = (point[1] - center[1]).abs() - (half[1] - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

fn headset(canvas: &mut Canvas) {
    canvas.arc([0.5, 0.59], 0.29, PI * 1.02, PI * 1.98, STROKE);
    for x in [0.225, 0.775] {
        canvas.rect([x, 0.71], [0.065, 0.13], 0.05, STROKE);
    }
}

fn generic(canvas: &mut Canvas) {
    canvas.rect([0.5, 0.54], [0.305, 0.305], 0.07, STROKE);
    canvas.line([0.30, 0.405], [0.70, 0.405], STROKE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_1_SQRT_2;
    const KINDS: [DeviceKind; 4] = [
        DeviceKind::Mouse,
        DeviceKind::Keyboard,
        DeviceKind::Headset,
        DeviceKind::Gamepad,
    ];

    fn coverage(kind: DeviceKind, size: i32) -> Vec<f32> {
        draw(kind, size)
    }

    #[test]
    fn equal_length_strokes_keep_their_weight_when_rotated() {
        for size in [16, 21, 26, 32, 42] {
            let mut horizontal = Canvas::new(size);
            horizontal.line([0.2, 0.5], [0.8, 0.5], STROKE);
            let mut diagonal = Canvas::new(size);
            let offset = 0.3 * FRAC_1_SQRT_2;
            diagonal.line(
                [0.5 - offset, 0.5 - offset],
                [0.5 + offset, 0.5 + offset],
                STROKE,
            );
            let a: f32 = horizontal.finish().iter().sum();
            let b: f32 = diagonal.finish().iter().sum();
            assert!(
                (a - b).abs() / a < 0.03,
                "uneven stroke weight at {size}px: {a} vs {b}"
            );
        }
    }

    #[test]
    fn glyphs_are_antialiased_inside_the_tile_and_never_blank() {
        for size in [16, 20, 21, 24, 26, 32, 36, 42, 54] {
            for kind in KINDS {
                let image = coverage(kind, size);
                assert_eq!(image.len(), (width(kind, size) * size) as usize);
                // Small strokes are thinner than a pixel at 16 px, so full
                // coverage is not the bar; the glyph still has to be visible.
                assert!(
                    image.iter().any(|a| *a > 0.55),
                    "{kind:?} at {size}px paints nothing"
                );
                assert!(
                    image.iter().any(|a| (0.05..0.9).contains(a)),
                    "{kind:?} at {size}px has no antialiased edge"
                );
                // The reference has a one-pixel margin at 42 px. At 16 px this
                // is subpixel padding: partial edge coverage is expected, but
                // an opaque edge would mean clipping into the label's gap.
                let w = width(kind, size) as usize;
                let h = size as usize;
                let horizontal = (0..w).flat_map(|x| [x, (h - 1) * w + x]);
                let vertical = (0..h).flat_map(|y| [y * w, y * w + w - 1]);
                for index in horizontal.chain(vertical) {
                    assert!(image[index] < 0.8, "{kind:?} at {size}px clips its edge");
                }
            }
        }
    }

    #[test]
    fn the_four_families_do_not_share_a_drawing() {
        let mut seen = std::collections::HashMap::new();
        for kind in KINDS {
            let image = coverage(kind, 24);
            let family = match kind {
                DeviceKind::Mouse => "mouse",
                DeviceKind::Keyboard => "keyboard",
                DeviceKind::Gamepad => "gamepad",
                DeviceKind::Headset => "headset",
                _ => "generic",
            };
            for (other, drawing) in &seen {
                if *other != family {
                    assert_ne!(*drawing, image, "{family} collides with {other}");
                }
            }
            if let Some(previous) = seen.insert(family, image.clone()) {
                assert_eq!(previous, image, "{family} must be one drawing");
            }
        }
    }

    /// `XB_DUMP_GLYPHS=dir cargo test dump -- --nocapture` writes every glyph as
    /// a PPM, so the shapes can be eyeballed without running the taskbar band.
    #[test]
    fn dump_glyphs() {
        let Ok(directory) = std::env::var("XB_DUMP_GLYPHS") else {
            return;
        };
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        for size in [21, 24, 26, 32, 42] {
            for kind in KINDS {
                let image = coverage(kind, size);
                let w = width(kind, size);
                let mut ppm = format!("P6\n{w} {size}\n255\n").into_bytes();
                for alpha in image.iter() {
                    let value = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                    ppm.extend_from_slice(&[value, value, value]);
                }
                std::fs::write(directory.join(format!("{kind:?}_{size}.ppm")), ppm).unwrap();
            }
        }
    }
}
