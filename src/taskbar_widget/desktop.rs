//! Standalone, non-activating desktop surface. All operations run on the GUI thread.
use super::*;
use crate::device::{BatteryPercent, DeviceReading};
use crate::settings::{DesktopSettings, DisplayArea, Settings, WidgetStyle};
use crate::tray_prefs::TrayKind;
use crate::ui::{
    feedback::text,
    gfx::{self, with_alpha, Align, Painter, R},
    panel_icons, theme,
};
use winapi::um::winuser as wu;

pub(crate) const CALLBACK: u32 = 0x8000 + 109;
pub(crate) const MOVED: usize = 1;
pub(crate) const HOME: usize = 2;
pub(crate) const SETTINGS: usize = 3;
pub(crate) const LOCK: usize = 4;
pub(crate) const TOPMOST: usize = 5;
pub(crate) const HOVER_CHANGED: usize = 6;
pub(crate) const RESIZED: usize = 7;
const TOOLS: f32 = 24.;
const MINI_PAD: f32 = 4.;
const LIST_PAD: f32 = 6.;
const MINI_CELL: f32 = 84.;
// Two controls plus space for four CJK characters and GDI+ text padding.
const TOOLBAR_MIN_WIDTH: f32 = 128.;
const HINT_INSET: f32 = 65.;
const HOVER_TIMER: usize = 1;
const FADE_MS: u128 = 120;
const HINT_MS: u128 = 360;

fn buttons(bounds: R) -> [(usize, R); 2] {
    [
        (LOCK, R::new(bounds.right() - 54., bounds.y + 2., 24., 22.)),
        (
            TOPMOST,
            R::new(bounds.right() - 29., bounds.y + 2., 24., 22.),
        ),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Controls {
    alpha: u8,
    button: Option<usize>,
    hint: bool,
}

#[derive(Clone, Copy)]
struct Hover {
    entered: std::time::Instant,
    changed: std::time::Instant,
    button: Option<usize>,
}

impl Hover {
    fn frame(self, now: std::time::Instant) -> Controls {
        let elapsed = now.saturating_duration_since(self.entered).as_millis();
        let alpha = (elapsed.min(FADE_MS) * 255 / FADE_MS) as u8;
        let hint = self.button.is_some()
            && now.saturating_duration_since(self.changed).as_millis() >= HINT_MS;
        Controls {
            alpha,
            button: self.button,
            hint,
        }
    }
    fn schedule(self, hwnd: Handle) {
        let now = std::time::Instant::now();
        let frame = self.frame(now);
        let delay = if frame.alpha < 255 {
            16
        } else if self.button.is_some() && !frame.hint {
            (HINT_MS - now.saturating_duration_since(self.changed).as_millis()).max(10) as u32
        } else {
            0
        };
        unsafe {
            if delay == 0 {
                crate::win32::KillTimer(hwnd, HOVER_TIMER);
            } else {
                crate::win32::SetTimer(hwnd, HOVER_TIMER, delay, 0);
            }
        }
    }
}

fn clear_hover(hwnd: Handle) -> bool {
    let was_inside = HOVER.take().is_some();
    if was_inside && !hwnd.is_null() {
        unsafe {
            crate::win32::KillTimer(hwnd, HOVER_TIMER);
        }
    }
    was_inside
}

fn toolbar(p: &mut Painter, bounds: R, prefs: &DesktopSettings, controls: Controls) {
    let alpha = controls.alpha;
    if alpha == 0 {
        return;
    }
    let t = p.t;
    for (action, r) in buttons(bounds) {
        let on = if action == LOCK {
            prefs.locked
        } else {
            prefs.topmost
        };
        let ink = with_alpha(if on { t.accent } else { t.text2 }, alpha);
        let (x, y) = (r.cx(), r.cy());
        if controls.button == Some(action) {
            p.dot(x, y, 11., with_alpha(t.accent_soft, alpha));
            if controls.hint {
                let short = bounds.w < 150.;
                let label = match (action, on) {
                    (LOCK, false) => text("锁定位置", if short { "Lock" } else { "Lock position" }),
                    (LOCK, true) => {
                        text("解除锁定", if short { "Unlock" } else { "Unlock position" })
                    }
                    (_, false) => text("始终置顶", if short { "Pin" } else { "Always on top" }),
                    (_, true) => text("取消置顶", "Unpin"),
                };
                p.text(
                    label,
                    R::new(bounds.x + 8., bounds.y + 3., bounds.w - HINT_INSET, 20.),
                    11.,
                    false,
                    t.text2,
                    Align::Right,
                );
            }
        }
        if action == LOCK {
            let body = R::new(x - 5.5, y - 0.8, 11., 8.);
            if on {
                p.arc(x, y - 3.5, 3.4, 1.65, 180., 180., ink);
                for dx in [-3.4, 3.4] {
                    p.line(x + dx, y - 3.5, x + dx, y, ink, 1.65);
                }
                p.round(body, 1.9, ink);
                let key = with_alpha(t.card, alpha);
                p.dot(x, y + 2.6, 1.1, key);
                p.line(x, y + 2.6, x, y + 5.2, key, 1.2);
            } else {
                p.arc(x + 3.2, y - 3.7, 3.2, 1.5, 180., 180., ink);
                p.line(x, y - 3.7, x, y - 1., ink, 1.5);
                p.line(x + 6.4, y - 3.7, x + 6.4, y - 2.6, ink, 1.5);
                p.round_stroke(body, 1.9, ink, 1.45);
                p.dot(x, y + 3.2, 1., ink);
            }
        } else {
            // Both states share the same diagonal thumbtack silhouette.
            let point = |(dx, dy): (f32, f32)| {
                let s = std::f32::consts::FRAC_1_SQRT_2;
                (x + (dx - dy) * s, y + (dx + dy) * s)
            };
            let head = [
                (-4., -6.),
                (4., -6.),
                (2.9, -4.5),
                (2.9, -1.),
                (5.3, 1.5),
                (-5.3, 1.5),
                (-2.9, -1.),
                (-2.9, -4.5),
                (-4., -6.),
            ]
            .map(point);
            if on {
                p.fill_polygon(&head, ink, ink);
            }
            p.polyline(&head, ink, if on { 1.15 } else { 1.4 });
            p.polyline(&[(0., 1.5), (0., 8.)].map(point), ink, 1.5);
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Item {
    name: String,
    kind: TrayKind,
    level: Option<BatteryPercent>,
    charging: bool,
    low: bool,
}
fn items(readings: &[DeviceReading], cfg: &Settings) -> Vec<Item> {
    readings
        .iter()
        .filter(|r| {
            cfg.visible_in(DisplayArea::Desktop, &r.key)
                && r.connected
                && !r.is_discovering()
                && (r.display_percent().is_some() || r.is_charging())
        })
        .map(|r| Item {
            name: cfg.device_name(r).to_owned(),
            kind: cfg.device_kind(r),
            level: r.display_percent(),
            charging: r.is_charging(),
            low: r.is_low_below(cfg.low_battery_threshold_for(&r.key)),
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct Layout {
    w: f32,
    h: f32,
    row: f32,
    cols: usize,
    capacity: usize,
}
impl Layout {
    fn new(style: WidgetStyle, n: usize, width: f32, height: f32) -> Self {
        let mini = style == WidgetStyle::Mini;
        let row = match style {
            WidgetStyle::Mini => 30.,
            WidgetStyle::Compact => 39.,
            WidgetStyle::Card => 52.,
        };
        let cols = if mini {
            ((width - 16.) / MINI_CELL).floor().clamp(1., 6.) as usize
        } else {
            1
        }
        .min(n.max(1));
        let w = if mini {
            (16. + cols as f32 * MINI_CELL).max(TOOLBAR_MIN_WIDTH)
        } else if style == WidgetStyle::Card {
            248.
        } else {
            228.
        };
        let padding = TOOLS + 2. * if mini { MINI_PAD } else { LIST_PAD };
        let rows = n
            .max(1)
            .div_ceil(cols)
            .min(((height - padding) / row).floor().max(1.) as usize);
        Self {
            w: w.min(width),
            h: rows as f32 * row + padding,
            row,
            cols,
            capacity: rows * cols,
        }
    }
    fn surface(self, x: f32, y: f32, mini: bool, alpha: u8) -> R {
        let hidden = 1. - f32::from(alpha) / 255.;
        let top = TOOLS * hidden;
        let side = if mini {
            (self.w - 16. - self.cols as f32 * MINI_CELL).max(0.) * 0.5 * hidden
        } else {
            0.
        };
        R::new(x + side, y + top, self.w - 2. * side, self.h - top)
    }
    fn draw(
        self,
        p: &mut Painter,
        x: f32,
        y: f32,
        devices: &[Item],
        prefs: &DesktopSettings,
        controls: Controls,
    ) {
        let style = prefs.style;
        let t = p.t;
        let mini = style == WidgetStyle::Mini;
        let bounds = R::new(x, y, self.w, self.h);
        // Keep the layered window and its readings stationary. Fully transparent
        // pixels above the resting strip pass pointer input through to the desktop.
        let surface = self.surface(x, y, mini, controls.alpha);
        let radius = if mini { 11. } else { 13. };
        p.round(
            surface,
            radius,
            with_alpha(t.card, ((prefs.opacity as u32 * 255 + 50) / 100) as u8),
        );
        p.round_stroke(
            surface.inset(0.6),
            radius - 0.5,
            with_alpha(t.border_strong, 140),
            1.,
        );
        if controls.alpha != 0 {
            p.with_clip(surface, |p| toolbar(p, bounds, prefs, controls));
        }
        let width = (self.w - 16.) / self.cols as f32;
        let top = TOOLS + if mini { MINI_PAD } else { LIST_PAD };
        let mut previous_right = x;
        for (i, item) in devices.iter().enumerate().take(self.capacity) {
            let col = i % self.cols;
            let count = (devices.len() - (i - col)).min(self.cols);
            let offset = (self.cols - count) as f32 * 0.5;
            let area = R::new(
                x + 8. + width * (col as f32 + offset),
                y + top + self.row * (i / self.cols) as f32,
                width,
                self.row,
            );
            if i + 1 == self.capacity && devices.len() > self.capacity {
                p.text(
                    &format!("+{}", devices.len() - i),
                    area,
                    13.,
                    true,
                    t.text2,
                    Align::Center,
                );
                break;
            }
            let color = if item.charging {
                t.green
            } else if item.low {
                t.red
            } else {
                t.accent
            };
            let cy = area.cy() - if style == WidgetStyle::Card { 5. } else { 0. };
            let label = item.level.map_or_else(String::new, |v| v.label(true));
            let label_w = p.measure(&label, 13., true).0.ceil() + if mini { 1. } else { 3. };
            // Keep each icon visually paired with its own number.
            let group_w = label_w + if item.charging { 31. } else { 18. };
            let left = if mini {
                area.cx() - group_w / 2.
            } else {
                area.x + 7.
            };
            if style == WidgetStyle::Compact && i > 0 {
                p.hline(left, area.right() - 7., area.y, with_alpha(t.text, 28));
            }
            if mini && col > 0 {
                // Center the divider in the actual gap, even beside a charging 100%.
                let divider = ((previous_right + left) * 0.5).round();
                p.line(
                    divider,
                    cy - 8.,
                    divider,
                    cy + 8.,
                    with_alpha(t.text, 40),
                    1.,
                );
            }
            panel_icons::draw(
                p,
                panel_icons::Icon::Device(item.kind),
                R::new(left, cy - 9., 18., 18.),
                t.text,
                0.,
            );
            let right = if mini {
                left + group_w
            } else {
                area.right() - 7.
            };
            previous_right = right;
            let mut edge = right - label_w;
            p.text(
                &label,
                R::new(edge, cy - 12., label_w, 24.),
                13.,
                true,
                if item.low || item.charging {
                    color
                } else {
                    t.text
                },
                Align::Right,
            );
            if item.charging {
                edge -= if mini { 10. } else { 11. };
                render::charging_mark(p, edge, cy);
            }
            if !mini {
                let r = R::new(left + 26., cy - 12., (edge - left - 32.).max(1.), 24.);
                p.text(&item.name, r, 12.5, false, t.text, Align::Left);
            }
            if style == WidgetStyle::Card {
                let bar = R::new(left, area.bottom() - 10., right - left, 5.);
                p.round(bar, 2.5, with_alpha(t.text, 32));
                if let Some(level) = item.level.filter(|l| l.value > 0) {
                    let len = (bar.w * f32::from(level.value) / 100.).max(2.);
                    p.round(
                        R::new(bar.x, bar.y, len, bar.h),
                        2.5f32.min(len / 2.),
                        color,
                    );
                }
            }
        }
    }
}

pub(crate) fn preview(
    p: &mut Painter,
    area: R,
    readings: &[DeviceReading],
    cfg: &Settings,
    prefs: &DesktopSettings,
) {
    let rows = items(readings, cfg);
    let t = p.t;
    p.round(area, 12., t.accent_soft);
    p.text(
        text("小组件预览", "Widget preview"),
        R::new(area.x + 16., area.y + 9., area.w - 32., 22.),
        12.,
        true,
        t.text2,
        Align::Left,
    );
    if rows.is_empty() {
        p.text_wrap_centered(
            text(
                "勾选有电量的在线设备后显示。",
                "Select a connected device with battery data.",
            ),
            area.inset(20.),
            13.,
            t.text2,
        );
        return;
    }
    let l = Layout::new(prefs.style, rows.len(), area.w - 24., area.h - 42. + TOOLS);
    let factor = (f32::from(prefs.scale) / 100.)
        .min((area.w - 24.) / l.w)
        .min((area.h - 42.) / (l.h - TOOLS));
    p.with_scale(factor, |p| {
        l.draw(
            p,
            area.cx() / factor - l.w / 2.,
            (area.cy() + 13.) / factor - (l.h + TOOLS) / 2.,
            &rows,
            prefs,
            Controls::default(),
        )
    });
}

#[derive(Clone, PartialEq, Eq)]
struct Model {
    rows: Vec<Item>,
    prefs: DesktopSettings,
    theme: theme::Mode,
}
impl Model {
    fn scale(&self, dpi: u32) -> f32 {
        dpi.clamp(96, 480) as f32 / 96. * (f32::from(self.prefs.scale) / 100.)
    }

    fn layout(&self, work: Rect, scale: f32) -> Layout {
        Layout::new(
            self.prefs.style,
            self.rows.len(),
            work.width() as f32 / scale,
            work.height() as f32 / scale,
        )
    }

    fn render(&self, work: Rect, dpi: u32, controls: Controls) -> Option<render::Raster> {
        let scale = self.scale(dpi);
        let l = self.layout(work, scale);
        let width = (l.w * scale).ceil() as i32;
        let height = (l.h * scale).ceil() as i32;
        if width <= 0 || height <= 0 || (width as i64 * height as i64) > 8_000_000 || !gfx::start()
        {
            return None;
        }
        let mut raster = render::Raster {
            width,
            height,
            pixels: vec![0; (width * height) as usize],
        };
        // GDI+ draws directly into the premultiplied BGRA used by UpdateLayeredWindow.
        unsafe {
            let mut bitmap = ptr::null_mut();
            let mut g = ptr::null_mut();
            if gfx::GdipCreateBitmapFromScan0(
                width,
                height,
                width * 4,
                0x000e200b,
                raster.pixels.as_mut_ptr().cast(),
                &mut bitmap,
            ) != 0
            {
                return None;
            }
            if gfx::GdipGetImageGraphicsContext(bitmap, &mut g) != 0 {
                gfx::GdipDisposeImage(bitmap);
                return None;
            }
            gfx::GdipSetSmoothingMode(g, 4);
            gfx::GdipSetTextRenderingHint(g, 4);
            let ok = Painter::on_graphics(g, self.theme.theme(), l.w.max(l.h), scale, |p| {
                l.draw(p, 0., 0., &self.rows, &self.prefs, controls);
            });
            gfx::GdipDeleteGraphics(g);
            gfx::GdipDisposeImage(bitmap);
            ok?;
        }
        Some(raster)
    }
}

fn place(
    preferred: Option<(i32, i32)>,
    work: Rect,
    width: i32,
    height: i32,
    margin: i32,
) -> (i32, i32) {
    let xmax = (work.right - width).max(work.left);
    let ymax = (work.bottom - height).max(work.top);
    let (x, y) = preferred.unwrap_or((xmax - margin, work.top + margin));
    let snap = |n: i32, min: i32, max: i32| {
        let n = n.clamp(min, max);
        if n - min < margin / 2 {
            min
        } else if max - n < margin / 2 {
            max
        } else {
            n
        }
    };
    (snap(x, work.left, xmax), snap(y, work.top, ymax))
}
fn monitor(position: Option<(i32, i32)>) -> Option<crate::win32::MonitorInfo> {
    let (x, y) = position.unwrap_or((0, 0));
    unsafe {
        let h = MonitorFromPoint(Point { x, y }, MONITOR_DEFAULTTOPRIMARY);
        let mut info: crate::win32::MonitorInfo = std::mem::zeroed();
        info.cb_size = std::mem::size_of_val(&info) as u32;
        (crate::win32::GetMonitorInfoW(h, &mut info) != 0).then_some(info)
    }
}

#[link(name = "user32")]
extern "system" {
    fn GetCursorPos(point: *mut Point) -> i32;
    fn SetCursor(cursor: Handle) -> Handle;
    fn GetWindowLongPtrW(hwnd: Handle, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Handle, index: i32, value: isize) -> isize;
}
const USER_DATA: i32 = -21;

#[derive(Clone, Copy)]
struct HitMap {
    width: i32,
    scale: f32,
    percent: u8,
    surface: R,
    locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge(i32, i32);

impl Edge {
    fn cursor(self) -> *const u16 {
        match self {
            Self(0, _) => wu::IDC_SIZENS,
            Self(_, 0) => wu::IDC_SIZEWE,
            Self(x, y) if x == y => wu::IDC_SIZENWSE,
            _ => wu::IDC_SIZENESW,
        }
    }
}

#[derive(Clone, Copy)]
struct Resize {
    edge: Edge,
    start: Rect,
    pointer: (i32, i32),
    initial: u8,
    percent: u8,
    complete: bool,
}

impl Resize {
    fn update(&mut self, pointer: (i32, i32)) {
        // Project the screen-space drag onto the original side or diagonal.
        // Never accumulate rounded per-frame deltas.
        let x = (self.edge.0 * self.start.width()) as f32;
        let y = (self.edge.1 * self.start.height()) as f32;
        let dx = (pointer.0 - self.pointer.0) as f32;
        let dy = (pointer.1 - self.pointer.1) as f32;
        let ratio = 1. + (dx * x + dy * y) / (x * x + y * y).max(1.);
        self.percent = (f32::from(self.initial) * ratio).round().clamp(
            DesktopSettings::MIN_SCALE.into(),
            DesktopSettings::MAX_SCALE.into(),
        ) as u8;
    }
    fn position(self, width: i32, height: i32) -> (i32, i32) {
        (
            if self.edge.0 < 0 {
                self.start.right - width
            } else {
                self.start.left
            },
            if self.edge.1 < 0 {
                self.start.bottom - height
            } else {
                self.start.top
            },
        )
    }
}

impl HitMap {
    fn edge(self, lp: isize) -> Option<Edge> {
        if self.locked {
            return None;
        }
        let x = lp as i16 as f32 / self.scale;
        let y = (lp >> 16) as i16 as f32 / self.scale;
        let r = self.surface;
        if !r.contains(x, y) {
            return None;
        }
        let side = |a: f32, b: f32, limit: f32| {
            if a < limit {
                -1
            } else if b <= limit {
                1
            } else {
                0
            }
        };
        let dx = |limit| side(x - r.x, r.right() - x, limit);
        let dy = |limit| side(y - r.y, r.bottom() - y, limit);
        if dx(5.) == 0 && dy(5.) == 0 {
            return None;
        }
        Some(Edge(dx(12.), dy(12.)))
    }

    fn button(self, lp: isize) -> Option<usize> {
        let x = lp as i16 as f32 / self.scale;
        let y = (lp >> 16) as i16 as f32 / self.scale;
        let bounds = R::new(0., 0., self.width as f32 / self.scale, TOOLS);
        buttons(bounds)
            .into_iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(id, _)| id)
    }
}
fn hit(lp: isize) -> Option<usize> {
    HIT_MAP
        .get()
        .filter(|m| m.edge(lp).is_none())
        .and_then(|m| m.button(lp))
}
fn locked() -> bool {
    HIT_MAP.get().is_some_and(|m| m.locked)
}
thread_local! {
    static HIT_MAP: Cell<Option<HitMap>> = const { Cell::new(None) };
    // Only the owner's layout pass may reposition a locked widget (e.g. monitor change/reset).
    static PLACING: Cell<bool> = const { Cell::new(false) };
    static HOVER: Cell<Option<Hover>> = const { Cell::new(None) };
    static PRESSED: Cell<Option<usize>> = const { Cell::new(None) };
    static GRAB: Cell<Option<(i32,i32)>> = const { Cell::new(None) };
    static DRAG_START: Cell<Option<(i32,i32)>> = const { Cell::new(None) };
    static RESIZE: Cell<Option<Resize>> = const { Cell::new(None) };
}
unsafe extern "system" fn proc(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    let post = |action| unsafe {
        let target = GetWindowLongPtrW(hwnd, USER_DATA) as Handle;
        if target.is_null() || PostMessageW(target, CALLBACK, action, hwnd as isize) == 0 {
            if action == RESIZED {
                RESIZE.take();
            }
        } else if action == LOCK {
            // Prevent a second press from starting a drag before the owner processes this click.
            // The next layout applies the saved value, including rollback on save failure.
            HIT_MAP.set(HIT_MAP.get().map(|m| HitMap { locked: true, ..m }));
        }
    };
    if msg == WM_MOUSEMOVE && GRAB.get().is_none() && RESIZE.get().is_none() {
        let button = hit(lp);
        let now = std::time::Instant::now();
        let old = HOVER.get();
        if old.is_none() {
            let mut track = TrackMouseEventInfo {
                cb_size: std::mem::size_of::<TrackMouseEventInfo>() as u32,
                dw_flags: TME_LEAVE,
                hwnd_track: hwnd,
                dw_hover_time: 0,
            };
            if unsafe { TrackMouseEvent(&mut track) } == 0 {
                return 0;
            }
        }
        if old.is_none_or(|h| h.button != button) {
            let hover = Hover {
                entered: old.map_or(now, |h| h.entered),
                changed: now,
                button,
            };
            HOVER.set(Some(hover));
            hover.schedule(hwnd);
            post(HOVER_CHANGED);
        }
    }
    match msg {
        wu::WM_TIMER if wp == HOVER_TIMER => {
            if let Some(hover) = HOVER.get() {
                hover.schedule(hwnd);
                post(HOVER_CHANGED);
            }
            0
        }
        WM_MOUSELEAVE => {
            if clear_hover(hwnd) {
                post(HOVER_CHANGED);
            }
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        wu::WM_SYSCOMMAND if matches!(wp & 0xfff0, wu::SC_MOVE | wu::SC_SIZE) && locked() => 0,
        wu::WM_NCLBUTTONDOWN if wp == wu::HTCAPTION as usize && locked() => 0,
        wu::WM_WINDOWPOSCHANGING if lp != 0 && locked() && !PLACING.get() => {
            // Only the owner's layout pass may move or resize a locked widget.
            unsafe {
                (*(lp as *mut wu::WINDOWPOS)).flags |= SWP_NOMOVE | SWP_NOSIZE;
            }
            0
        }
        wu::WM_SETCURSOR if lp as u16 == wu::HTCLIENT as u16 => {
            let mut pt = Point { x: 0, y: 0 };
            let valid = unsafe { GetCursorPos(&mut pt) != 0 && ScreenToClient(hwnd, &mut pt) != 0 };
            let point = ((pt.y as isize) << 16) | pt.x as u16 as isize;
            let cursor =
                if let Some(edge) = HIT_MAP.get().filter(|_| valid).and_then(|m| m.edge(point)) {
                    edge.cursor()
                } else if valid && hit(point).is_some() {
                    wu::IDC_HAND
                } else if locked() {
                    wu::IDC_ARROW
                } else {
                    wu::IDC_SIZEALL
                };
            unsafe {
                SetCursor(LoadCursorW(ptr::null_mut(), cursor));
            }
            1
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDBLCLK => {
            if hit(lp).is_none() && HIT_MAP.get().is_none_or(|m| m.edge(lp).is_none()) {
                post(HOME);
            }
            0
        }
        0x0205 => {
            post(SETTINGS);
            0
        } // WM_RBUTTONUP
        WM_LBUTTONDOWN => {
            if RESIZE.get().is_some() {
                return 0;
            }
            if let Some(action) = hit(lp) {
                unsafe {
                    SetCapture(hwnd);
                }
                if unsafe { GetCapture() } == hwnd {
                    PRESSED.set(Some(action));
                }
                return 0;
            }
            let Some(map) = HIT_MAP.get().filter(|m| !m.locked) else {
                return 0;
            };
            let mut rect = Rect::default();
            if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
                unsafe {
                    SetCapture(hwnd);
                }
                if unsafe { GetCapture() } == hwnd {
                    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
                    if let Some(edge) = map.edge(lp) {
                        RESIZE.set(Some(Resize {
                            edge,
                            start: rect,
                            pointer: (rect.left + x, rect.top + y),
                            initial: map.percent,
                            percent: map.percent,
                            complete: false,
                        }));
                        unsafe {
                            SetCursor(LoadCursorW(ptr::null_mut(), edge.cursor()));
                        }
                    } else {
                        DRAG_START.set(Some((rect.left, rect.top)));
                        GRAB.set(Some((x, y)));
                    }
                }
            }
            0
        }
        WM_MOUSEMOVE if locked() => 0,
        WM_MOUSEMOVE | WM_LBUTTONUP if RESIZE.get().is_some() => {
            if let Some(mut drag) = RESIZE.get().filter(|d| !d.complete) {
                let mut rect = Rect::default();
                let previous = drag.percent;
                if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
                    drag.update((
                        rect.left + lp as i16 as i32,
                        rect.top + (lp >> 16) as i16 as i32,
                    ));
                }
                drag.complete = msg == WM_LBUTTONUP;
                RESIZE.set(Some(drag));
                if drag.complete {
                    if unsafe { GetCapture() } == hwnd {
                        unsafe {
                            ReleaseCapture();
                        }
                    }
                    post(RESIZED);
                } else if previous != drag.percent {
                    post(HOVER_CHANGED);
                }
            }
            0
        }
        WM_MOUSEMOVE if unsafe { GetCapture() } == hwnd => {
            let mut point = Point { x: 0, y: 0 };
            if let Some((dx, dy)) = GRAB.get() {
                if unsafe { GetCursorPos(&mut point) } != 0 {
                    unsafe {
                        SetWindowPos(
                            hwnd,
                            ptr::null_mut(),
                            point.x - dx,
                            point.y - dy,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                        );
                    }
                }
            }
            0
        }
        WM_MOUSEMOVE => 0,
        WM_LBUTTONUP | WM_CANCELMODE => {
            if unsafe { GetCapture() } == hwnd {
                if let Some(action) = PRESSED.take() {
                    if msg == WM_LBUTTONUP && hit(lp) == Some(action) {
                        post(action);
                    }
                }
                unsafe {
                    ReleaseCapture();
                }
            }
            0
        }
        0x0215 => {
            // WM_CAPTURECHANGED
            PRESSED.take();
            if RESIZE.get().is_some_and(|d| !d.complete) {
                RESIZE.take();
                post(HOVER_CHANGED);
            }
            let start = DRAG_START.take();
            let mut rect = Rect::default();
            if GRAB.take().is_some()
                && !locked()
                && unsafe { GetWindowRect(hwnd, &mut rect) } != 0
                && start != Some((rect.left, rect.top))
            {
                post(MOVED);
            }
            0
        }
        0x0010 => 0, // WM_CLOSE: only the owning controller destroys this window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn create(notify: Handle) -> Handle {
    static CLASS: OnceLock<bool> = OnceLock::new();
    let name = crate::win32::to_wide("XBatteryDesktopWidget");
    let instance = unsafe { crate::win32::GetModuleHandleW(ptr::null()) };
    if !*CLASS.get_or_init(|| {
        let class = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: CS_DBLCLKS,
            wnd_proc: Some(proc),
            cls_extra: 0,
            wnd_extra: 0,
            h_instance: instance,
            h_icon: ptr::null_mut(),
            h_cursor: unsafe { LoadCursorW(ptr::null_mut(), wu::IDC_ARROW) },
            hbr_background: ptr::null_mut(),
            menu_name: ptr::null(),
            class_name: name.as_ptr(),
            h_icon_sm: ptr::null_mut(),
        };
        unsafe { RegisterClassExW(&class) != 0 }
    }) {
        return ptr::null_mut();
    }
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            name.as_ptr(),
            crate::win32::to_wide("X-Battery Desktop Widget").as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null_mut(),
        );
        if !hwnd.is_null() {
            SetWindowLongPtrW(hwnd, USER_DATA, notify as isize);
        }
        hwnd
    }
}

pub(crate) struct Desktop {
    notify: Handle,
    hwnd: Cell<Handle>,
    model: RefCell<Option<Model>>,
    last: Cell<Option<(Rect, u32, Controls, u8)>>,
}
impl Desktop {
    pub fn new(notify: Handle) -> Self {
        Self {
            notify,
            hwnd: Cell::new(ptr::null_mut()),
            model: RefCell::new(None),
            last: Cell::new(None),
        }
    }
    pub fn matches(&self, source: isize) -> bool {
        source != 0 && self.hwnd.get() as isize == source
    }
    pub fn position(&self) -> Option<(i32, i32)> {
        let mut rect = Rect::default();
        if self.hwnd.get().is_null() || unsafe { GetWindowRect(self.hwnd.get(), &mut rect) } == 0 {
            return None;
        }
        self.last.set(None);
        let work = monitor(Some((
            rect.left + rect.width() / 2,
            rect.top + rect.height() / 2,
        )))?
        .rc_work;
        Some(place(
            Some((rect.left, rect.top)),
            work,
            rect.width(),
            rect.height(),
            24,
        ))
    }
    pub fn finish_resize(&self) -> Option<u8> {
        let drag = RESIZE.get().filter(|d| d.complete)?;
        // Render the release coordinates even when the last mouse move was coalesced.
        self.tick();
        RESIZE.take()?;
        let applied = HIT_MAP.get().is_some_and(|map| map.percent == drag.percent);
        self.last.set(None);
        (applied && drag.initial != drag.percent).then_some(drag.percent)
    }
    fn hide(&self) {
        let h = self.hwnd.get();
        clear_hover(h);
        RESIZE.take();
        HIT_MAP.take();
        if !h.is_null() && unsafe { GetCapture() } == h {
            unsafe {
                ReleaseCapture();
            }
        }
        if !h.is_null() && unsafe { IsWindowVisible(h) } != 0 {
            unsafe {
                ShowWindow(h, 0);
            }
        }
        self.last.set(None);
    }
    pub fn sync(&self, readings: &[DeviceReading], cfg: &Settings) {
        let rows = if cfg.desktop.enabled {
            items(readings, cfg)
        } else {
            Vec::new()
        };
        if rows.is_empty() {
            self.model.take();
            self.hide();
            return;
        }
        let model = Model {
            rows,
            prefs: cfg.desktop.clone(),
            theme: theme::resolve(&cfg.theme),
        };
        if model.prefs.locked && (GRAB.take().is_some() || RESIZE.take().is_some()) {
            DRAG_START.take();
            let h = self.hwnd.get();
            if !h.is_null() && unsafe { GetCapture() } == h {
                unsafe {
                    ReleaseCapture();
                }
            }
            self.last.set(None);
        }
        if self.model.borrow().as_ref() != Some(&model) {
            self.model.replace(Some(model));
            self.last.set(None);
        }
        self.tick();
    }
    pub fn tick(&self) {
        let state = self.model.borrow();
        let Some(model) = state.as_ref() else {
            return;
        };
        if GRAB.get().is_some() {
            return;
        }
        let resize = RESIZE.get();
        let mut preview;
        let model = if let Some(drag) = resize {
            preview = model.clone();
            preview.prefs.scale = drag.percent;
            &preview
        } else {
            model
        };
        let Some(info) = monitor(model.prefs.position) else {
            self.hide();
            return;
        };
        let work = info.rc_work;
        if focus_guard::foreground_unsettled() { return; }
        if focus_guard::surface_paused(info.rc_monitor) {
            self.hide();
            return;
        }
        if self.hwnd.get().is_null() {
            self.hwnd.set(create(self.notify));
        }
        let h = self.hwnd.get();
        if h.is_null() {
            crate::diagnostics::event_once("desktop_widget_create_failed", "CreateWindowExW");
            return;
        }
        let dpi = unsafe { GetDpiForWindow(h) }.clamp(96, 480);
        let mut controls = HOVER
            .get()
            .map(|h| h.frame(std::time::Instant::now()))
            .unwrap_or_default();
        if resize.is_some() {
            controls = Controls {
                alpha: 255,
                ..Default::default()
            };
        }
        let frame = (work, dpi, controls, model.prefs.scale);
        if self.last.get() == Some(frame) && unsafe { IsWindowVisible(h) } != 0 {
            return;
        }
        let Some(image) = model.render(work, dpi, controls) else {
            self.hide();
            return;
        };
        let position = place(
            resize
                .map(|d| d.position(image.width, image.height))
                .or(model.prefs.position),
            work,
            image.width,
            image.height,
            (dpi / 4) as i32,
        );
        let old = PLACING.replace(true);
        if focus_guard::foreground_unsettled() { PLACING.set(old); return; }
        if focus_guard::surface_paused(info.rc_monitor) {
            PLACING.set(old);
            self.hide();
            return;
        }
        let painted = paint_raster(h, &image, position);
        PLACING.set(old);
        if !painted {
            crate::diagnostics::event_once("desktop_widget_paint_failed", "UpdateLayeredWindow");
            self.hide();
            return;
        }
        let scale = model.scale(dpi);
        HIT_MAP.set(Some(HitMap {
            width: image.width,
            scale,
            percent: model.prefs.scale,
            surface: model.layout(work, scale).surface(
                0.,
                0.,
                model.prefs.style == WidgetStyle::Mini,
                controls.alpha,
            ),
            locked: model.prefs.locked,
        }));
        let mut flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
        let topmost = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST != 0;
        if topmost == model.prefs.topmost && unsafe { IsWindowVisible(h) } != 0 {
            flags |= SWP_NOZORDER;
        }
        let z = if model.prefs.topmost {
            HWND_TOPMOST
        } else {
            -2isize as Handle
        };
        if unsafe { SetWindowPos(h, z, 0, 0, 0, 0, flags) } != 0 {
            self.last.set(Some(frame));
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        let h = self.hwnd.get();
        if !h.is_null() {
            clear_hover(h);
            HIT_MAP.take();
            PRESSED.take();
            RESIZE.take();
            GRAB.take();
            DRAG_START.take();
            unsafe {
                DestroyWindow(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_share_render_coordinates_at_all_scales_even_when_locked() {
        for scale in [0.75, 1., 1.25, 1.37, 1.5, 2., 3., 4.] {
            let map = HitMap {
                width: (228. * scale) as i32,
                scale,
                percent: 100,
                surface: R::new(0., 0., 228., 120.),
                locked: true,
            };
            let coord = |x: f32, y: f32| ((y * scale) as isize) << 16 | (x * scale) as isize;
            assert_eq!(map.button(coord(186., 13.)), Some(LOCK));
            assert_eq!(map.button(coord(211., 13.)), Some(TOPMOST));
            assert_eq!(map.button(coord(165., 13.)), None);
            assert_eq!(map.button(coord(20., 17.)), None);
            assert_eq!(map.button(coord(176., 45.)), None);
            assert_eq!(map.button(coord(-1., 17.)), None);
        }
    }

    #[test]
    fn all_eight_resize_edges_keep_the_opposite_anchor_and_clamp_scale() {
        let start = Rect {
            left: -300,
            top: 200,
            right: -100,
            bottom: 300,
        };
        for (x, y) in [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (-1, 1),
            (1, -1),
            (1, 1),
        ] {
            let mut drag = Resize {
                start,
                edge: Edge(x, y),
                pointer: (-150, 220),
                initial: 100,
                percent: 100,
                complete: false,
            };
            for (delta, expected) in [(200, 200), (-60, 75), (50, 150), (0, 100)] {
                drag.update((-150 + 2 * x * delta, 220 + y * delta));
                assert_eq!(drag.percent, expected);
            }
            assert_eq!(
                drag.position(300, 150),
                (
                    if x < 0 { -400 } else { -300 },
                    if y < 0 { 150 } else { 200 }
                )
            );
        }
    }

    #[test]
    fn resize_hit_targets_follow_visible_strip_at_each_zoom() {
        for scale in [0.75, 1., 1.5, 2., 3.] {
            let layout = Layout::new(WidgetStyle::Mini, 1, 800., 600.);
            let mut map = HitMap {
                width: (layout.w * scale) as i32,
                scale,
                percent: 100,
                surface: layout.surface(0., 0., true, 0),
                locked: false,
            };
            let point = |x: f32, y: f32| {
                ((y * scale).round() as isize) << 16 | (x * scale).round() as isize
            };
            assert_eq!(map.edge(point(64., 2.)), None);
            assert_eq!(map.edge(point(64., 26.)), Some(Edge(0, -1)));
            assert_eq!(map.edge(point(16., 43.)), Some(Edge(-1, 0)));
            assert_eq!(map.edge(point(111., 54.)), Some(Edge(1, 1)));
            assert_eq!(map.edge(point(64., 43.)), None);
            map.surface = layout.surface(0., 0., true, 255);
            assert_eq!(map.edge(point(64., 2.)), Some(Edge(0, -1)));
            assert_eq!(map.edge(point(111., 13.)), None);
            assert_eq!(map.button(point(111., 13.)), Some(TOPMOST));
            map.locked = true;
            assert_eq!(map.edge(point(64., 2.)), None);
        }
    }

    #[test]
    fn locked_widget_rejects_native_moves_before_mouse_release() {
        let desktop = Desktop::new(ptr::null_mut());
        let h = create(ptr::null_mut());
        assert!(!h.is_null());
        desktop.hwnd.set(h);
        let move_to = |x: i32| {
            let mut rect = Rect::default();
            unsafe {
                assert_ne!(
                    SetWindowPos(
                        h,
                        ptr::null_mut(),
                        x,
                        60,
                        228,
                        120,
                        SWP_NOACTIVATE | SWP_NOZORDER
                    ),
                    0
                );
                assert_ne!(GetWindowRect(h, &mut rect), 0);
            }
            rect.left
        };
        assert_eq!(move_to(60), 60);
        let map = HitMap {
            width: 228,
            scale: 1.,
            percent: 100,
            surface: R::new(0., 0., 228., 120.),
            locked: true,
        };
        HIT_MAP.set(Some(map));
        unsafe {
            proc(h, WM_LBUTTONDOWN, 1, (16 << 16) | 10);
        }
        assert!(GRAB.get().is_none());
        assert!(RESIZE.get().is_none());
        unsafe {
            proc(h, WM_LBUTTONDOWN, 1, (50 << 16) | 2);
            assert_eq!(
                SetWindowPos(
                    h,
                    ptr::null_mut(),
                    0,
                    0,
                    400,
                    180,
                    SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER
                ),
                1
            );
            let mut rect = Rect::default();
            assert_ne!(GetWindowRect(h, &mut rect), 0);
            assert_eq!((rect.width(), rect.height()), (228, 120));
        }
        assert!(RESIZE.get().is_none());
        assert_eq!(move_to(120), 60);
        unsafe {
            proc(h, WM_LBUTTONUP, 0, (16 << 16) | 70);
        }
        assert_eq!(move_to(180), 60);
        HIT_MAP.set(Some(HitMap {
            locked: false,
            ..map
        }));
        assert_eq!(move_to(120), 120);
    }

    #[test]
    fn controls_fade_in_and_hints_wait_for_the_current_button() {
        use std::time::Instant;
        let entered = Instant::now();
        let mut hover = Hover {
            entered,
            changed: entered,
            button: Some(LOCK),
        };
        assert_eq!(hover.frame(entered).alpha, 0);
        assert!((1..255).contains(&hover.frame(entered + Duration::from_millis(60)).alpha));
        let later = entered + Duration::from_millis(400);
        assert!(hover.frame(later).hint);
        hover.changed = later;
        hover.button = Some(TOPMOST);
        assert!(!hover.frame(later).hint);
        assert_eq!(hover.frame(later).alpha, 255);
        assert!(hover.frame(later + Duration::from_millis(400)).hint);
    }

    #[test]
    fn only_selected_live_battery_devices_appear() {
        let mut list = crate::mock::parse(
            "mouse|A|5|0\nkeyboard|B|95|1\nheadset|C|64|0|offline\ngamepad|D|30|0",
        );
        list[3].battery = None;
        let mut cfg = Settings::default();
        cfg.toggle_area(DisplayArea::Home, &list[0].key);
        let rows = items(&list, &cfg);
        assert_eq!(rows.len(), 2);
        assert!(rows[0].low);
        assert!(rows[1].charging);
        cfg.toggle_area(DisplayArea::Desktop, &list[1].key);
        cfg.hide_device(&list[0].key, "A");
        assert!(items(&list, &cfg).is_empty());
    }

    #[test]
    fn placement_clamps_to_monitor_work_area_and_snaps_to_edges() {
        let work = Rect {
            left: -1200,
            top: -50,
            right: 0,
            bottom: 780,
        };
        assert_eq!(place(None, work, 200, 100, 24), (-224, -26));
        assert_eq!(place(Some((777, -400)), work, 200, 100, 24), (-200, -50));
        assert_eq!(place(Some((-1194, 675)), work, 200, 100, 24), (-1200, 680));
        assert_eq!(place(Some((-500, 100)), work, 200, 100, 24), (-500, 100));
    }

    #[test]
    fn single_device_mini_reserves_hint_space_without_resizing_on_hover() {
        let l = Layout::new(WidgetStyle::Mini, 1, 800., 600.);
        assert!(l.w - HINT_INSET >= 4. * 11. + 12.);
        assert_eq!(l.h - TOOLS, 38.);
        let mut model = Model {
            rows: items(&crate::mock::parse("mouse|A|90|0"), &Settings::default()),
            prefs: DesktopSettings {
                style: WidgetStyle::Mini,
                ..Default::default()
            },
            theme: theme::Mode::Light,
        };
        let work = Rect {
            left: 0,
            top: 0,
            right: 800,
            bottom: 600,
        };
        for dpi in [96, 120, 144, 192] {
            let idle = model.render(work, dpi, Controls::default()).unwrap();
            let px = |n: usize| n * dpi as usize / 96;
            let stride = idle.width as usize;
            assert!(idle.pixels[..px(23) * stride]
                .iter()
                .all(|&pixel| pixel == 0));
            assert_ne!(idle.pixels[px(25) * stride + stride / 2], 0);
            for enabled in [false, true] {
                model.prefs.locked = enabled;
                model.prefs.topmost = enabled;
                let hidden = model.render(work, dpi, Controls::default()).unwrap();
                assert_eq!(hidden.pixels, idle.pixels);
                for button in [LOCK, TOPMOST] {
                    let hot = model
                        .render(
                            work,
                            dpi,
                            Controls {
                                alpha: 255,
                                button: Some(button),
                                hint: true,
                            },
                        )
                        .unwrap();
                    assert_eq!((hot.width, hot.height), (idle.width, idle.height));
                    // The background expands around the reading, which stays fixed.
                    for y in px(29)..px(57) {
                        let row = y * stride + px(24)..y * stride + stride - px(24);
                        assert_eq!(hot.pixels[row.clone()], idle.pixels[row]);
                    }
                }
            }
        }
    }

    #[test]
    fn mini_pair_keeps_both_readings_and_separator_still_during_hover() {
        let list = crate::mock::parse("mouse|A|97|0\nkeyboard|B|100|1");
        let model = Model {
            rows: items(&list, &Settings::default()),
            prefs: DesktopSettings {
                style: WidgetStyle::Mini,
                ..Default::default()
            },
            theme: theme::Mode::Light,
        };
        let work = Rect {
            left: 0,
            top: 0,
            right: 800,
            bottom: 600,
        };
        for dpi in [96, 120, 144, 192] {
            let idle = model.render(work, dpi, Controls::default()).unwrap();
            let px = |n: usize| n * dpi as usize / 96;
            let stride = idle.width as usize;
            let center = &idle.pixels[px(43) * stride..px(44) * stride];
            assert!(center[px(82)..px(96)].iter().any(|&v| v != center[px(80)]));
            for alpha in [64, 128, 192, 255] {
                let controls = Controls {
                    alpha,
                    button: Some(LOCK),
                    hint: alpha == 255,
                };
                let hot = model.render(work, dpi, controls).unwrap();
                for y in px(30)..px(56) {
                    let row = y * stride + px(12)..y * stride + stride - px(12);
                    assert_eq!(hot.pixels[row.clone()], idle.pixels[row]);
                }
            }
        }
    }

    #[test]
    fn custom_size_scales_all_styles_with_monitor_dpi_and_hides_the_toolbar() {
        let work = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let mut model = Model {
            rows: items(
                &crate::mock::parse("mouse|A|97|0\nkeyboard|B|100|1"),
                &Settings::default(),
            ),
            prefs: DesktopSettings::default(),
            theme: theme::Mode::Light,
        };
        for style in [WidgetStyle::Mini, WidgetStyle::Compact, WidgetStyle::Card] {
            model.prefs.style = style;
            let layout = Layout::new(style, 2, 1920., 1080.);
            for (dpi, size, factor) in [(96, 75, 0.75), (96, 137, 1.37), (144, 200, 3.)] {
                model.prefs.scale = size;
                let raster = model.render(work, dpi, Controls::default()).unwrap();
                assert_eq!(raster.width, (layout.w * factor).ceil() as i32);
                assert_eq!(raster.height, (layout.h * factor).ceil() as i32);
                let header = ((TOOLS - 1.) * factor).floor() as usize * raster.width as usize;
                assert!(raster.pixels[..header].iter().all(|&v| v == 0));
                assert!(raster.pixels[header..].iter().any(|&v| v >> 24 == 255));
            }
        }
    }

    #[test]
    fn all_three_styles_render_scaled_translucent_pixels() {
        let cfg = Settings::default();
        let list = crate::mock::parse("mouse|A|80|0\nkeyboard|B|65|1\nheadset|C|8|0");
        let work = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        for style in [WidgetStyle::Mini, WidgetStyle::Compact, WidgetStyle::Card] {
            let model = Model {
                rows: items(&list, &cfg),
                prefs: DesktopSettings {
                    style,
                    ..Default::default()
                },
                theme: theme::Mode::Dark,
            };
            let image = model
                .render(
                    work,
                    144,
                    Controls {
                        alpha: 255,
                        button: Some(TOPMOST),
                        hint: true,
                    },
                )
                .unwrap();
            let idle = model.render(work, 144, Controls::default()).unwrap();
            let stable_y = 39;
            let start = (image.width * stable_y * 144 / 96) as usize;
            assert_ne!(&idle.pixels[..start], &image.pixels[..start]);
            assert_eq!(&idle.pixels[start..], &image.pixels[start..]);
            assert!(image.width > 300);
            assert_eq!(image.pixels[0], 0);
            assert!(image.pixels.iter().any(|&v| v >> 24 == 255));
            assert!(
                image
                    .pixels
                    .iter()
                    .filter(|&&v| (180..250).contains(&(v >> 24)))
                    .count()
                    > 1000
            );
        }
    }
}
