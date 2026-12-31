"""Import the user's Quiet Battery artwork without redrawing its contours.

Usage: python tools/import-taskbar-icons.py path/to/reference
The reference directory must contain glyph.rs, glyph_art.rs, LICENSE and NOTICE.
"""

from pathlib import Path
import argparse
import re
import shutil


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("reference", type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
assets = root / "assets" / "taskbar-icons"
assets.mkdir(parents=True, exist_ok=True)
for name in ("glyph_art.rs", "LICENSE", "NOTICE"):
    shutil.copyfile(args.reference / name, assets / name)

source = (args.reference / "glyph.rs").read_text(encoding="utf-8")
source = source.replace(
    "use crate::device::DeviceKind;\nuse crate::glyph_art::{Artwork, GAMEPAD, KEYBOARD, MOUSE};",
    'use crate::tray_prefs::TrayKind as DeviceKind;\n'
    '#[path = "../../assets/taskbar-icons/glyph_art.rs"]\n'
    'mod art;\nuse art::{Artwork, GAMEPAD, KEYBOARD, MOUSE};',
)
source = source.replace("DeviceKind::Mouse | DeviceKind::Trackball", "DeviceKind::Mouse")
source = source.replace("DeviceKind::Headset | DeviceKind::Earbuds", "DeviceKind::Headset")
source = re.sub(
    r"DeviceKind::Keyboard\s*\| DeviceKind::Numpad\s*\| DeviceKind::Touchpad\s*\| DeviceKind::Tablet",
    "DeviceKind::Keyboard", source,
)
source = re.sub(
    r"const KINDS: \[DeviceKind; 16\] = \[.*?\n    \];",
    "const KINDS: [DeviceKind; 4] = [\n"
    "        DeviceKind::Mouse, DeviceKind::Keyboard,\n"
    "        DeviceKind::Headset, DeviceKind::Gamepad,\n    ];",
    source, flags=re.S,
)
source = source.replace("QB_DUMP_GLYPHS", "XB_DUMP_GLYPHS")
source = source.replace("    canvas.finish()\n}", """    let mut pixels = canvas.finish();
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
}""")
source = (
    "//! Adapted from the user's Quiet Battery reference, src/glyph.rs.\n"
    "//! This module and its contours retain the PolyForm Noncommercial license.\n"
    "//! See assets/taskbar-icons/LICENSE and NOTICE.\n"
    + source
)
(root / "src" / "taskbar_widget" / "icons.rs").write_text(source, encoding="utf-8")
print("Imported mouse, keyboard, headset and gamepad artwork with original notices.")

tray_source = (args.reference / "icons.rs").read_text(encoding="utf-8")
def section(start: str, end: str) -> str:
    return tray_source[tray_source.index(start):tray_source.index(end)]

meter = (
    "//! Original Quiet Battery pillar rasterizer from the user's reference.\n"
    "//! Retains PolyForm Noncommercial 1.0.0; see assets/taskbar-icons/.\n"
    "#![allow(dead_code)]\n"
    "#[derive(Clone, Copy)]\npub(super) enum Appearance { Light, Dark, HighContrast { foreground: u32, face: u32 } }\n"
    "impl Appearance {\n"
    + section("    pub(crate) fn colors", "/// Exactly one")
    + section("/// One pillar of the notification-area artwork.", "fn ring_pixels")
    + section("fn bar_pixels", "pub struct SymbolIcon")
    + section("fn premultiplied", "struct OwnedIcon")
    + "\npub(super) fn pixels(n: usize, pillars: &[Pillar], light: bool) -> Vec<u32> {\n"
    "    bar_pixels(n, pillars, if light { Appearance::Light } else { Appearance::Dark })\n}\n"
)
# Match the user's selected tray-bars.png palette (cyan at medium charge).
meter = meter.replace("0x0062c554 // green", "0x0054c562 // green from the selected preview")
meter = meter.replace("0x0025b0ea // amber", "0x00d6a124 // cyan from the selected preview")
meter = meter.replace("0x00eaf8ff", "0x00d5d0c3")
(root / "src" / "tray_icon" / "pillars_art.rs").write_text(meter, encoding="utf-8")
print("Imported the original mouse/keyboard pillar rasterizer.")
