# Taskbar device artwork

The mouse, keyboard, headset and gamepad symbols come from the user's supplied
`通版外设电量-Win10任务栏修复-源码和程序.zip`, Quiet Battery `src/glyph.rs` and
`src/glyph_art.rs`. Original contours, wireless marks, stroke rendering, aspect
ratios and the common 21 px logical height are retained.

`glyph_art.rs` is an unchanged copy of the reference contour data.
`src/taskbar_widget/icons.rs` adapts the reference renderer to X-Battery's four
device kinds. Both retain the original PolyForm Noncommercial 1.0.0 license and
required notice in this directory. They are not relicensed under the surrounding
project's GPL. This is the user's personal local customization.

The taskbar strip uses the reference band's 40 px base height: 21 px artwork,
16 px regular Segoe UI text (enlarged from the reference's 14 px at the user's
request), 11 px side padding, 6 px icon/text gap and 20 px
device separation. These dimensions scale with the actual taskbar height.
Percentages use the reference green/amber/red palette at the 60/20 thresholds;
their GDI rendering is reconstructed over black and white for a transparent
layered window, preserving native font metrics. Charging marks and interactions
continue to use X-Battery's code. The headset adds a matching wireless mark.
The former `stacked` tray style now uses the reference's mouse/keyboard pillar
renderer from `src/icons.rs`, imported as `src/tray_icon/pillars_art.rs` under
the same PolyForm license. The native handle and preview adapter is
`src/tray_icon/pillars.rs`. A single connected pinned device is centered; two
are shown side by side. Original 60/20 percent color thresholds are retained;
the medium-charge cyan and high-charge green match the user's selected
`docs/images/tray-bars.png` preview rather than the later amber palette.
The application icon and icons inside the main window are unchanged.

The hover detail card's rounded panel/shadow in `src/taskbar_widget/hover_card.rs`
also adapts Quiet Battery's `band_hover.rs` under the same retained license.
The card layout and battery-life statistics use the supplied BatteryHub source;
its GPL license is retained under `vendor/batteryhub-reader/`.

Regenerate the imported files using:

```powershell
python tools/import-taskbar-icons.py path/to/reference
```
