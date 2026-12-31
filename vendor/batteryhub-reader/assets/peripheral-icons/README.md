# User-supplied peripheral artwork

`mouse.edges` and `keyboard.edges` contain only the mouse and keyboard contour
coordinates from the user's supplied Quiet Battery taskbar-embedded source,
`src/glyph_art.rs`. They preserve the original aspect ratios and wireless marks.
`scripts/import-peripheral-icons.py` converts those coordinates without redrawing
the artwork. The binary format is little-endian: `QBGP`, width/height as float32,
edge count as uint32, followed by `(x0, y0, x1, y1)` float32 edges.

The original artwork's PolyForm Noncommercial license and required notice are
retained in this directory. It has not been relicensed under BatteryHub's GPL.
BatteryHub's code keeps its upstream license. These assets were added at the
user's request for their personal local build.

The application EXE icon is unchanged. The taskbar's default mouse/keyboard
symbols and their hover-card symbols use these data assets, rendered at the
destination DPI by `src/bin/taskbar/peripheral_icons.rs` and tinted by the
existing BatteryHub drawing pipeline. Explicitly chosen custom icons retain
their priority. Other kinds of devices keep their upstream symbols.
