//! Mouse/keyboard coverage from the user's supplied peripheral-monitor artwork.
//! Asset attribution and original license are in assets/peripheral-icons/.
use super::{DeviceKind, Mask};

const MOUSE: &[u8] = include_bytes!("../../../assets/peripheral-icons/mouse.edges");
const KEYBOARD: &[u8] = include_bytes!("../../../assets/peripheral-icons/keyboard.edges");

pub(super) fn draw(kind: DeviceKind, height: i32) -> Mask {
    let bytes = match kind {
        DeviceKind::Mouse => MOUSE,
        DeviceKind::Keyboard => KEYBOARD,
        _ => unreachable!("peripheral artwork only covers mouse and keyboard"),
    };
    let number = |data: &[u8]| f32::from_le_bytes(data.try_into().expect("embedded coordinate"));
    let ratio = number(&bytes[4..8]);
    let h = height.clamp(1, 512);
    let w = (ratio * h as f32 - 0.0001).ceil().max(1.0) as i32;
    let margin = (w as f32 - ratio * h as f32) * 0.5;
    let edges: Vec<[f32; 4]> = bytes[12..].chunks_exact(16).map(|edge| std::array::from_fn(|i| number(&edge[i * 4..i * 4 + 4]))).collect();
    let mut coverage = vec![0.0f32; (w * h) as usize];
    let mut intersections = Vec::with_capacity(edges.len());
    // Integrate narrow horizontal slices, retaining fractional pixel coverage.
    // Re-render at the destination DPI instead of stretching a small bitmap.
    const SLICES: i32 = 32;
    for line in 0..h * SLICES {
        let y = (line as f32 + 0.5) / (h * SLICES) as f32;
        intersections.clear();
        for &[x0, y0, x1, y1] in &edges {
            if (y0 <= y) != (y1 <= y) {
                intersections.push((x0 + (y - y0) * (x1 - x0) / (y1 - y0)) * h as f32 + margin);
            }
        }
        intersections.sort_by(f32::total_cmp);
        let row = (line / SLICES) * w;
        for pair in intersections.chunks_exact(2) {
            let start = pair[0].clamp(0.0, w as f32);
            let end = pair[1].clamp(0.0, w as f32);
            for column in start.floor() as i32..end.ceil() as i32 {
                coverage[(row + column) as usize] += (end.min(column as f32 + 1.0) - start.max(column as f32)).max(0.0) / SLICES as f32;
            }
        }
    }
    Mask { w, h, a: coverage.into_iter().map(|a| (a * 255.0).round().clamp(0.0, 255.0) as u8).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplied_artwork_retains_proportions_and_smooth_edges_across_dpi() {
        for size in [13, 17, 21, 26, 32, 42, 63, 84] {
            let mouse = draw(DeviceKind::Mouse, size);
            let keyboard = draw(DeviceKind::Keyboard, size);
            for mask in [&mouse, &keyboard] {
                assert_eq!(mask.a.len(), (mask.w * mask.h) as usize);
                assert_eq!(mask.h, size);
                assert!(mask.a.iter().any(|&a| a >= 128));
                assert!(mask.a.iter().any(|&a| (1..240).contains(&a)));
                assert!(mask.a.contains(&0));
            }
            assert!(mouse.w < keyboard.w);
            assert!((mouse.w as f32 / size as f32 - 0.857143).abs() <= 1.0 / size as f32);
            assert!((keyboard.w as f32 / size as f32 - 1.095238).abs() <= 1.0 / size as f32);
        }
    }
}
