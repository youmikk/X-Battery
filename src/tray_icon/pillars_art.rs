//! Original Quiet Battery pillar rasterizer from the user's reference.
//! Retains PolyForm Noncommercial 1.0.0; see assets/taskbar-icons/.
#![allow(dead_code)]
#[derive(Clone, Copy)]
pub(super) enum Appearance {
    Light,
    Dark,
    HighContrast { foreground: u32, face: u32 },
}
impl Appearance {
    pub(crate) fn colors(self) -> (u32, u32, u32) {
        match self {
            Self::Light => (0x002f3330, 0x004367b5, 0x00ecf2f5),
            Self::Dark => (0x00d5d0c3, 0x0077b4f1, 0x00252726),
            Self::HighContrast { foreground, face } => (foreground, foreground, face),
        }
    }
}

/// One pillar of the notification-area artwork.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pillar {
    pub percent: Option<u8>,
    pub connected: bool,
    /// `true` draws the key slab, `false` the rounded mouse silhouette.
    pub keyboard: bool,
}
impl Pillar {
    pub fn mouse(percent: Option<u8>, connected: bool) -> Self {
        Self {
            percent,
            connected,
            keyboard: false,
        }
    }
    pub fn keyboard(percent: Option<u8>, connected: bool) -> Self {
        Self {
            percent,
            connected,
            keyboard: true,
        }
    }
}

/// Win32 COLORREF values, matching the tray and taskbar palette.
pub fn level_color(percent: u8) -> u32 {
    if percent >= 60 {
        0x0054c562 // green from the selected preview
    } else if percent >= 20 {
        0x00d6a124 // cyan from the selected preview
    } else {
        0x004a4ae8 // red
    }
}

fn bar_pixels(n: usize, pillars: &[Pillar], appearance: Appearance) -> Vec<u32> {
    let (rim, _, _) = appearance.colors();
    let mut image = vec![0u32; n * n];
    let f = n as f32;
    // The silhouettes fill nearly the whole tile so both stay legible at the
    // 16px tray size; only a hairline margin is kept.
    let pad = (f * 0.02).max(0.5);
    let top = pad;
    let height = (f - pad * 2.0).max(4.0);
    if pillars.is_empty() {
        // Nothing monitored: a faint dot keeps the icon from looking broken.
        let dot = premultiplied(rim, 128);
        let center = (f - 1.0) / 2.0;
        for y in 0..n {
            for x in 0..n {
                let dx = x as f32 - center;
                let dy = y as f32 - center;
                if (dx * dx + dy * dy).sqrt() <= (f * 0.16).max(1.0) {
                    image[y * n + x] = dot;
                }
            }
        }
        return image;
    }
    let slot = |left, width| PillarBox {
        n,
        left,
        width,
        top,
        height,
        rim,
    };
    if pillars.len() == 1 {
        // A lone device owns a single centred pillar. Narrower than the tile so
        // the mouse still looks like a mouse instead of a wide slab.
        let width = (f - pad * 2.0) * 0.74;
        paint_pillar(&mut image, slot((f - width) / 2.0, width), &pillars[0]);
    } else {
        // Equal-ish halves with a hairline gap; the keyboard is a touch wider
        // because real key slabs are.
        let gap = (f * 0.06).max(1.0);
        let usable = f - pad * 2.0 - gap;
        let mouse_w = (usable * 0.47).round().max(3.0);
        let keyboard_w = (usable - mouse_w).max(3.0);
        paint_pillar(&mut image, slot(pad, mouse_w), &pillars[0]);
        paint_pillar(
            &mut image,
            slot(pad + mouse_w + gap, keyboard_w),
            &pillars[1],
        );
    }
    image
}

/// Where one pillar goes inside the tile.
struct PillarBox {
    n: usize,
    left: f32,
    width: f32,
    top: f32,
    height: f32,
    rim: u32,
}
/// Paints a keyboard face or a rounded mouse within its battery pillar.
fn paint_pillar(image: &mut [u32], slot: PillarBox, pillar: &Pillar) {
    let PillarBox {
        n,
        left,
        width,
        top,
        height,
        rim,
    } = slot;
    let cx = left + width / 2.0;
    let cy = top + height / 2.0;
    let hw = width / 2.0 - 0.1;
    let hh = height / 2.0 - 0.1;
    let keyboard = pillar.keyboard;
    let detail_alpha = match (keyboard, pillar.connected) {
        (true, true) => 210,
        (true, false) => 95,
        (false, _) => 168,
    };
    let detail_color = premultiplied(0x00101010, detail_alpha);
    let mouse_divider_y = top + height * 0.36;
    let mouse_divider_half_height = (height * 0.018).max(0.46);
    let mouse_seam_half_height = height * 0.13;
    let track = premultiplied(rim, if pillar.connected { 100 } else { 52 });
    let filled = pillar
        .percent
        .filter(|_| pillar.connected)
        .map(|p| p.min(100));
    for y in 0..n {
        for x in 0..n {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let t = ((py - top) / height).clamp(0.0, 1.0);
            let (half, radius) = if keyboard {
                (hw, hw * 0.30)
            } else {
                // Keep a rounded crown and a fuller palm rest.
                let half = hw * (1.0 - 0.06 * t * t);
                (half, half * (0.98 - 0.23 * t))
            };
            let body = round_rect(px, py, cx, cy, half, hh, radius);
            let coverage = (0.5 - body).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            let color = match filled {
                Some(percent) => {
                    let fill_top = top + height * (1.0 - f32::from(percent) / 100.0);
                    // One-pixel feather on the meniscus so 43% does not snap
                    // to a whole pixel row.
                    let amount = (py - fill_top).clamp(0.0, 1.0);
                    blend(track, premultiplied(level_color(percent), 255), amount)
                }
                None => track,
            };
            let detail_coverage = if keyboard {
                keyboard_lines(&slot, px, py, body)
            } else {
                let seam = round_rect(
                    px,
                    py,
                    cx,
                    mouse_divider_y - mouse_seam_half_height,
                    0.55,
                    mouse_seam_half_height,
                    0.55,
                );
                let divider = round_rect(
                    px,
                    py,
                    cx,
                    mouse_divider_y,
                    width * 0.39,
                    mouse_divider_half_height,
                    mouse_divider_half_height,
                );
                0.5 - seam.min(divider)
            };
            let color = over(with_coverage(detail_color, detail_coverage), color);
            image[y * n + x] = over(with_coverage(color, coverage), image[y * n + x]);
        }
    }
}

/// Two keys sit beside the spacebar, with five matching keys on the right.
fn keyboard_lines(slot: &PillarBox, px: f32, py: f32, body: f32) -> f32 {
    let stroke = (slot.height * 0.022).max(0.65);
    let border = (0.5 + body + stroke).clamp(0.0, 1.0);
    let center_y = slot.top + slot.height * 0.5;
    let on_left = px < slot.left + slot.width * 0.5;
    let column_x = if on_left { 0.28 } else { 0.72 };
    let mut key_x = slot.left + slot.width * column_x;
    let key_span = slot.height * 0.30;
    let offset_y = py - center_y;
    let key_offset = if on_left {
        offset_y.signum() * key_span
    } else {
        let spacing = key_span * 0.5;
        (offset_y / spacing).round().clamp(-2.0, 2.0) * spacing
    };
    let mut key_y = center_y + key_offset;
    let key_half_width = (slot.width * 0.081).max(0.52);
    let key_half_height = (slot.height * 0.037).max(0.54);
    if slot.n <= 20 {
        // Center subpixel-sized keys on a pixel to keep the rows distinct.
        key_x = key_x.floor() + 0.5;
        key_y = key_y.floor() + 0.5;
    }
    let key = round_rect(
        px,
        py,
        key_x,
        key_y,
        key_half_width,
        key_half_height,
        key_half_width,
    );
    let spacebar = if on_left {
        let half_width = key_half_width * 0.90;
        let outline = round_rect(
            px,
            py,
            key_x,
            center_y,
            half_width,
            slot.height * 0.19,
            half_width,
        );
        (0.5 - outline).clamp(0.0, 1.0) - (0.5 - outline - stroke).clamp(0.0, 1.0)
    } else {
        0.0
    };
    border.max(0.5 - key).max(spacebar)
}

/// Signed distance from a point to a rounded rectangle, negative inside.
fn round_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, radius: f32) -> f32 {
    let r = radius.min(hw).min(hh).max(0.0);
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// Linear interpolation between two premultiplied pixels.
fn blend(from: u32, to: u32, amount: f32) -> u32 {
    let a = amount.clamp(0.0, 1.0);
    let mix = |shift: u32| {
        let start = ((from >> shift) & 255) as f32;
        let end = ((to >> shift) & 255) as f32;
        (start + (end - start) * a).round() as u32
    };
    (mix(24) << 24) | (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

/// Scale a premultiplied pixel by an anti-aliasing coverage value.
fn with_coverage(color: u32, coverage: f32) -> u32 {
    let a = (color >> 24) as f32 * coverage.clamp(0.0, 1.0);
    let scale = if color >> 24 == 0 {
        0.0
    } else {
        a / (color >> 24) as f32
    };
    let r = ((color >> 16) & 255) as f32 * scale;
    let g = ((color >> 8) & 255) as f32 * scale;
    let b = (color & 255) as f32 * scale;
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// Source-over compositing for premultiplied ARGB pixels.
fn over(source: u32, destination: u32) -> u32 {
    let sa = source >> 24;
    let da = destination >> 24;
    if sa == 0 {
        return destination;
    }
    let inverse = 255 - sa;
    let blend = |shift: u32| {
        (((source >> shift) & 255) + ((destination >> shift) & 255) * inverse / 255).min(255)
    };
    let a = (sa + da * inverse / 255).min(255);
    (a << 24) | (blend(16) << 16) | (blend(8) << 8) | blend(0)
}
/// The warm paper window uses the light palette; high contrast uses system colors.
fn premultiplied(color: u32, alpha: u8) -> u32 {
    let a = u32::from(alpha);
    let r = (color & 255) * a / 255;
    let g = ((color >> 8) & 255) * a / 255;
    let b = ((color >> 16) & 255) * a / 255;
    (a << 24) | (r << 16) | (g << 8) | b
}

pub(super) fn pixels(n: usize, pillars: &[Pillar], light: bool) -> Vec<u32> {
    bar_pixels(
        n,
        pillars,
        if light {
            Appearance::Light
        } else {
            Appearance::Dark
        },
    )
}
