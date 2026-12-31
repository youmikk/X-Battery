//! Native handle and settings preview for the user's supplied pillar artwork.
use crate::ui::gfx::{Painter, R};
use crate::win32::Handle;
use std::{mem, ptr};
use winapi::um::{
    wingdi::*,
    winuser::{CreateIconIndirect, ICONINFO},
};

#[path = "pillars_art.rs"]
mod art;
pub(super) use art::Pillar;

pub(super) fn render(size: i32, pillars: &[Pillar], light: bool) -> Option<Handle> {
    if !(1..=256).contains(&size) {
        return None;
    }
    let pixels = art::pixels(size as usize, pillars, light);
    let mut info: BITMAPINFO = unsafe { mem::zeroed() };
    info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = size;
    info.bmiHeader.biHeight = -size;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = ptr::null_mut();
    unsafe {
        let bitmap = CreateDIBSection(
            ptr::null_mut(),
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            ptr::null_mut(),
            0,
        );
        if bitmap.is_null() {
            return None;
        }
        if bits.is_null() {
            DeleteObject(bitmap.cast());
            return None;
        }
        ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
        let mask_bits = vec![0u8; (size as usize).div_ceil(16) * 2 * size as usize];
        let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr().cast());
        if mask.is_null() {
            DeleteObject(bitmap.cast());
            return None;
        }
        let icon = CreateIconIndirect(&mut ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: bitmap,
        });
        DeleteObject(mask.cast());
        DeleteObject(bitmap.cast());
        (!icon.is_null()).then_some(icon.cast())
    }
}

pub(super) fn paint(p: &mut Painter, pillars: &[Pillar], x: f32, y: f32) {
    let size = (32.0 * p.device_scale()).round().clamp(1.0, 256.0) as i32;
    let light = p.t.bg == crate::ui::theme::LIGHT.bg;
    let pixels = art::pixels(size as usize, pillars, light);
    let mut bitmap = ptr::null_mut();
    unsafe {
        if crate::ui::gfx::GdipCreateBitmapFromScan0(
            size,
            size,
            size * 4,
            0x000E200B,
            pixels.as_ptr().cast(),
            &mut bitmap,
        ) != 0
        {
            return;
        }
        p.image_rounded(bitmap, R::new(x, y, 32.0, 32.0), 0.0);
        crate::ui::gfx::GdipDisposeImage(bitmap);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_pillars_keep_alpha_and_the_selected_preview_colors_at_each_dpi() {
        assert_eq!(art::level_color(50), 0x00d6a124);
        assert_eq!(art::level_color(80), 0x0054c562);
        for size in [16, 20, 24, 32, 40, 48] {
            for light in [true, false] {
                for pillars in [
                    vec![],
                    vec![Pillar::mouse(None, true)],
                    vec![Pillar::mouse(Some(62), true)],
                    vec![Pillar::keyboard(Some(35), true)],
                    vec![
                        Pillar::mouse(Some(50), true),
                        Pillar::keyboard(Some(80), true),
                    ],
                ] {
                    let pixels = art::pixels(size as usize, &pillars, light);
                    assert_eq!(pixels.len(), (size * size) as usize);
                    assert!(pixels
                        .iter()
                        .all(|p| [0, 8, 16].into_iter().all(|s| (p >> s) & 255 <= p >> 24)));
                    let handle = render(size, &pillars, light).expect("native pillar icon");
                    unsafe {
                        crate::win32::DestroyIcon(handle);
                    }
                }
            }
        }
    }
}
