//! The icon and the hover card, laid out as the cards of the Components add-on: the slowest ping,
//! the average and the highest, then each server with a bar for every answer.
use crate::draw::{Mask, filled, line_mask, make_font};
use crate::ping::{LOST, now, worst};
use crate::words::{decimal, tr, trf};
use std::cell::RefCell;
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, GetTextMetricsW, HFONT, HGDIOBJ, SelectObject, TEXTMETRICW};

const MIN_W: f32 = 324.0;
const MAX_W: f32 = 360.0;
const PAD_X: f32 = 16.0;
const PAD_TOP: f32 = 15.0;
const PAD_BOTTOM: f32 = 14.0;
/// The header's icon and the gap to the name.
const ICON_SLOT: f32 = 17.0;
const ICON_GAP: f32 = 8.0;
const SMALL_LINE: f32 = 15.0;
const META_LINE: f32 = 16.0;
const BIG_BOX: f32 = 31.0;
const BARS_H: f32 = 18.0;
const BAR: f32 = 3.0;
const BAR_GAP: f32 = 2.0;

/// The theme (docs/ADDONS.md, `colours`).
pub struct Look {
    text: COLORREF,
    dim: COLORREF,
    stroke: COLORREF,
    accent: COLORREF,
    red: COLORREF,
    track: COLORREF,
    light: bool,
    s: f32,
}

impl Look {
    pub fn new(colors: &[u32], light: bool, s: f32) -> Option<Look> {
        let &[_panel, text, dim, stroke, accent, _blue, red, track, ..] = colors else { return None };
        let [text, dim, stroke, accent, red, track] = [text, dim, stroke, accent, red, track].map(COLORREF);
        Some(Look { text, dim, stroke, accent, red, track, light, s })
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.s).round() as i32
    }

    /// The accent, amber from `slow` ms on, red when much slower or lost.
    fn color(&self, ms: i32, slow: i32) -> COLORREF {
        match ms {
            _ if bad(ms, slow) => self.red,
            _ if ms < slow => self.accent,
            _ if self.light => COLORREF(0x00_70B2),
            _ => COLORREF(0x40_B0F0),
        }
    }
}

/// Lost, or two and a half times as slow as what the user calls slow.
pub fn bad(ms: i32, slow: i32) -> bool {
    ms == LOST || ms >= slow * 5 / 2
}

/// "34", "<1", "—" for no answer, "…" before the first.
pub fn figure(ms: Option<i32>) -> String {
    match ms {
        None => "\u{2026}".into(),
        Some(LOST) => "\u{2014}".into(),
        Some(0) => "<1".into(),
        Some(ms) => ms.to_string(),
    }
}

/// With its unit, where there is a figure.
pub fn with_unit(ms: Option<i32>) -> String {
    if ms.is_some_and(|m| m != LOST) { format!("{} {}", figure(ms), tr("ms")) } else { figure(ms) }
}

// ---- text ---------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Font {
    font: HFONT,
    ascent: i32,
}

#[derive(Clone, Copy)]
struct Fonts {
    scale: f32,
    name: Font,
    big: Font,
    meta: Font,
    small: Font,
}

thread_local! {
    static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
}

fn fonts(s: f32) -> Fonts {
    FONTS.with_borrow_mut(|kept| {
        if let Some(f) = kept.filter(|f| f.scale == s) {
            return f;
        }
        if let Some(old) = kept.take() {
            crate::draw::forget_masks();
            for f in [old.name, old.big, old.meta, old.small] {
                let _ = unsafe { DeleteObject(HGDIOBJ(f.font.0)) };
            }
        }
        let font = |px: f32, weight: i32, face: &str| {
            let font = make_font((px * s).round() as i32, weight, face, "Segoe UI", 0);
            Font { font, ascent: ascent(font) }
        };
        let (text, display) = ("Segoe UI Variable Text", "Segoe UI Variable Display");
        *kept.insert(Fonts { scale: s, name: font(13.5, 600, text), big: font(31.0, 600, display), meta: font(12.5, 400, text), small: font(11.5, 400, text) })
    })
}

fn ascent(font: HFONT) -> i32 {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, HGDIOBJ(font.0));
        let mut tm = TEXTMETRICW::default();
        let _ = GetTextMetricsW(dc, &mut tm);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        tm.tmAscent
    }
}

/// `text` as it fits in `room` px: whole, or shortened with "…".
fn fit(text: &str, font: Font, light: bool, room: i32) -> Mask {
    let full = line_mask(text, font.font, light);
    if full.w <= room {
        return full;
    }
    let cut = |end: usize| line_mask(&format!("{}\u{2026}", text[..end].trim_end()), font.font, light);
    text.char_indices().rev().map(|(end, _)| cut(end)).find(|m| m.w <= room).unwrap_or_else(|| cut(0))
}

// ---- shapes -------------------------------------------------------------------------------------

/// A drawn card: premultiplied 0xAARRGGBB.
pub struct Card {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

impl Card {
    fn blend(&mut self, x: i32, y: i32, c: COLORREF, a: u32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a == 0 {
            return;
        }
        let d = &mut self.px[(y * self.w + x) as usize];
        let part = |from: u32, to: u32| (from * a + (*d >> to & 0xFF) * (255 - a)) / 255;
        *d = part(255, 24) << 24 | part(c.0 & 0xFF, 16) << 16 | part(c.0 >> 8 & 0xFF, 8) << 8 | part(c.0 >> 16 & 0xFF, 0);
    }

    fn mask(&mut self, m: &Mask, x: i32, y: i32, c: COLORREF) {
        for (i, &a) in m.a.iter().enumerate() {
            self.blend(x + i as i32 % m.w, y + i as i32 / m.w, c, a.into());
        }
    }

    /// A line of text in a line box `lh` px high from `top`.
    fn text(&mut self, m: &Mask, x: i32, top: i32, lh: i32, c: COLORREF) {
        self.mask(m, x, top + (lh - m.h) / 2, c);
    }

    /// An upright bar with round ends.
    fn bar(&mut self, x: i32, y: i32, w: i32, h: i32, c: COLORREF) {
        let r = w as f32 / 2.0;
        for dy in 0..h {
            // How far this row is above the upper end's centre, or under the lower one's.
            let off = (r - (dy as f32 + 0.5)).max(dy as f32 + 0.5 - (h as f32 - r)).max(0.0);
            for dx in 0..w {
                let a = (r + 0.5 - off.hypot(dx as f32 + 0.5 - r)).clamp(0.0, 1.0);
                self.blend(x + dx, y + dy, c, if off > 0.0 { (a * 255.0).round() as u32 } else { 255 });
            }
        }
    }

    /// The last answers, the newest on the right: higher is slower, a lost one is as high as can be.
    fn bars(&mut self, log: &[i32], slow: i32, (x, y, h): (i32, i32, i32), (count, bar, gap): (usize, i32, i32), look: &Look) {
        let shown = &log[log.len().saturating_sub(count)..];
        // An even ping leaves room for a jump.
        let top = shown.iter().copied().max().unwrap_or(0).max(40) as f32 * 1.3;
        for i in 0..count {
            let at = (i + shown.len()).checked_sub(count).map(|i| shown[i]);
            let (bh, c) = match at {
                None => (bar, look.track),
                Some(LOST) => (h, look.red),
                Some(ms) => (((0.12 + 0.88 * (ms as f32 / top).sqrt()) * h as f32).round() as i32, look.color(ms, slow)),
            };
            let bh = bh.clamp(bar, h);
            self.bar(x + i as i32 * (bar + gap), y + h - bh, bar, bh, c);
        }
    }
}

/// A pulse, `n` x `n` coverage values, in lines as thin as those of the Components icons.
pub fn icon(n: i32) -> Mask {
    const SUB: i32 = 4;
    const LINE: [(f32, f32); 6] = [(0.05, 0.55), (0.25, 0.55), (0.4, 0.12), (0.6, 0.9), (0.74, 0.55), (0.95, 0.55)];
    let half = (1.25 / n as f32).max(0.085) / 2.0;
    let ink = |x: f32, y: f32| {
        LINE.windows(2).any(|l| {
            let ((ax, ay), (bx, by)) = (l[0], l[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let u = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (ax + u * dx - x).hypot(ay + u * dy - y) < half
        })
    };
    let at = |p: i32, s: i32| (p as f32 + (s as f32 + 0.5) / SUB as f32) / n as f32;
    let cover = |i: i32| (0..SUB * SUB).filter(|s| ink(at(i % n, s % SUB), at(i / n, s / SUB))).count() as i32;
    Mask { w: n, h: n, a: (0..n * n).map(|i| (cover(i) * 255 / (SUB * SUB)) as u8).collect() }
}

// ---- the card -----------------------------------------------------------------------------------

fn loss(log: &[i32]) -> String {
    let lost = log.iter().filter(|&&ms| ms == LOST).count();
    let share = 100.0 * lost as f64 / log.len().max(1) as f64;
    trf("loss {n}%", &[("n", &decimal(share, (share > 0.0 && share < 10.0) as usize))])
}

/// `servers`: the name of each and its answers. A ping is slow from `slow` ms on; `every`: seconds
/// between two of them.
pub fn card(name: &str, servers: &[(String, Vec<i32>)], slow: i32, every: u64, t: &Look) -> Card {
    let (f, light) = (fonts(t.s), t.light);
    let px = |v: f32| t.px(v);
    let line = |text: &str, font: Font| line_mask(text, font.font, light);
    let logs: Vec<Vec<i32>> = servers.iter().map(|s| s.1.clone()).collect();
    let down = logs.iter().filter(|l| now(l) == Some(LOST)).count();
    let state = match down {
        _ if servers.is_empty() => tr("no servers"),
        0 => tr("all answer"),
        n => trf("no answer: {n}", &[("n", &n.to_string())]),
    };
    let state = line(&state, f.small);
    let (pad, name_x) = (px(PAD_X), px(PAD_X) + px(ICON_SLOT) + px(ICON_GAP));
    let w = (name_x + line(name, f.name).w + px(10.0) + state.w + pad).clamp(px(MIN_W), px(MAX_W));
    let right = w - pad;
    let title = fit(name, f.name, light, right - state.w - px(10.0) - name_x);

    // From the top: the header, the figures, a line, the servers, the time under the bars.
    let figures = px(PAD_TOP) + title.h + px(10.0);
    let (figures_h, step) = (px(META_LINE) + px(2.0) + px(SMALL_LINE), px(META_LINE) + px(5.0) + px(BARS_H) + px(10.0));
    let rule = figures + figures_h + px(10.0);
    let first = rule + px(10.0);
    let foot = first + step * servers.len() as i32 - if servers.is_empty() { 0 } else { px(10.0) } + px(6.0);
    let h = foot + px(SMALL_LINE) + px(PAD_BOTTOM);
    let mut cv = Card { w, h, px: filled((w * h) as usize, 0) };

    let base = px(PAD_TOP) + f.name.ascent;
    let n = px(16.0).max(8);
    // The middle of a capital letter, which is seven tenths of the font's size high.
    cv.mask(&icon(n), pad + (px(ICON_SLOT) - n) / 2, base - px(13.5 * 0.7 / 2.0) - n / 2, t.dim);
    cv.mask(&title, name_x, base - f.name.ascent, t.text);
    cv.mask(&state, right - state.w, base - f.small.ascent, if down > 0 { t.red } else { t.dim });

    let color = |ms: Option<i32>| if ms.is_some_and(|ms| bad(ms, slow)) { t.red } else { t.text };
    if !servers.is_empty() {
        let worst = worst(&logs);
        cv.text(&line(&with_unit(worst), f.big), pad, figures + figures_h - px(BIG_BOX), px(BIG_BOX), color(worst));
    }
    let came: Vec<i32> = logs.iter().flatten().copied().filter(|&ms| ms != LOST).collect();
    if let Some(&most) = came.iter().max() {
        let average = (came.iter().map(|&ms| f64::from(ms)).sum::<f64>() / came.len() as f64).round() as i32;
        let both = trf("Average {level} · highest {max}", &[("level", &with_unit(Some(average))), ("max", &with_unit(Some(most)))]);
        let (a, b) = both.split_once(" · ").unwrap_or((&both, ""));
        let (a, b) = (line(a, f.meta), line(b, f.small));
        cv.text(&a, right - a.w, figures, px(META_LINE), t.text);
        cv.text(&b, right - b.w, figures + figures_h - px(SMALL_LINE), px(SMALL_LINE), t.dim);
    }
    for x in pad..right {
        cv.blend(x, rule, t.stroke, 128);
    }

    // As many bars as there is room for, one px over it allowed; the figures stand in a column.
    let (bar, gap) = (px(BAR).max(2), px(BAR_GAP).max(1));
    let count = ((right - pad + gap + 1) / (bar + gap)) as usize;
    let from = right - count as i32 * (bar + gap) + gap;
    let pings: Vec<Mask> = logs.iter().map(|l| line(&with_unit(now(l)), f.meta)).collect();
    let column = pings.iter().map(|m| m.w).max().unwrap_or(0);
    for (i, ((name, log), ping)) in servers.iter().zip(&pings).enumerate() {
        let y = first + step * i as i32;
        cv.text(ping, right - ping.w, y, px(META_LINE), color(now(log)));
        let lost = line(&loss(log), f.small);
        let x = right - column - px(12.0) - lost.w;
        cv.text(&lost, x, y, px(META_LINE), t.dim);
        cv.text(&fit(name, f.meta, light, x - px(10.0) - pad), pad, y, px(META_LINE), t.text);
        cv.bars(log, slow, (from, y + px(META_LINE) + px(5.0), px(BARS_H)), (count, bar, gap), t);
    }
    let minutes = ((count as u64 * every + 30) / 60).max(1);
    cv.text(&line(&trf("{n} min ago", &[("n", &minutes.to_string())]), f.small), pad, foot, px(SMALL_LINE), t.dim);
    let now_l = line(&tr("Now"), f.small);
    cv.text(&now_l, right - now_l.w, foot, px(SMALL_LINE), t.text);
    cv
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONYX: [u32; 8] = [0x1c1c1c, 0xf0f0f0, 0x9a9a9a, 0x3a3a3a, 0x40c8ff, 0xff9040, 0x4040f0, 0x303030];
    const PEARL: [u32; 8] = [0xfafafa, 0x1a1a1a, 0x606060, 0xd0d0d0, 0xb86a00, 0xc06000, 0x2020c0, 0xdddddd];

    fn some() -> Vec<(String, Vec<i32>)> {
        let wave = |base: i32| (0..90).map(|i| if i % 31 == 30 { LOST } else { base + i * 7 % 11 }).collect::<Vec<_>>();
        let mut slow = wave(70);
        slow.extend([95, 140, 260, LOST, LOST]);
        vec![("Cloudflare".into(), wave(20)), ("A server with quite a long name of its own".into(), slow), ("New".into(), vec![12, 14])]
    }

    fn count(c: &Card, color: u32) -> usize {
        let argb = 0xFF00_0000 | (color & 0xFF) << 16 | color & 0xFF00 | color >> 16 & 0xFF;
        c.px.iter().filter(|&&p| p == argb).count()
    }

    #[test]
    fn it_is_as_wide_as_the_other_cards_and_as_high_as_its_servers() {
        for s in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let look = Look::new(&ONYX, false, s).unwrap();
            let c = |n: usize| card("Ping", &vec![("x".to_owned(), vec![20; 9]); n], 80, 1, &look);
            let (none, one, eight) = (c(0), c(1), c(8));
            assert_eq!([none.w, one.w, eight.w], [look.px(MIN_W); 3]);
            assert!(none.h < one.h && one.h < eight.h);
            assert!([none, one, eight].iter().all(|c| c.px.len() == (c.w * c.h) as usize));
        }
    }

    #[test]
    fn a_loss_is_red_and_an_even_ping_is_not() {
        let look = Look::new(&ONYX, false, 1.0).unwrap();
        let of = |log: Vec<i32>| card("Ping", &[("x".into(), log)], 80, 1, &look);
        let (even, lost) = (of(vec![20; 60]), of([vec![20; 59], vec![LOST]].concat()));
        assert_eq!(count(&even, ONYX[6]), 0);
        assert!(count(&lost, ONYX[6]) > 10);
        assert!(count(&even, ONYX[4]) > count(&lost, ONYX[4]));
    }

    #[test]
    fn figures() {
        assert_eq!([None, Some(LOST), Some(0), Some(34)].map(figure), ["\u{2026}", "\u{2014}", "<1", "34"]);
        assert_eq!([None, Some(LOST), Some(34)].map(with_unit), ["\u{2026}", "\u{2014}", "34 ms"]);
        assert_eq!([loss(&[]), loss(&[1, LOST]), loss(&[[1; 29].as_slice(), &[LOST]].concat())], ["loss 0%", "loss 50%", "loss 3.3%"]);
        assert!(bad(LOST, 80) && bad(200, 80) && !bad(199, 80));
    }

    #[test]
    fn the_icon_is_ink_inside_its_box() {
        for n in [8, 13, 16, 24, 32, 48] {
            let m = icon(n);
            assert_eq!(m.a.len(), (n * n) as usize);
            assert!(m.a.iter().any(|&a| a > 120), "{n}");
        }
    }

    /// By hand: `CARDS=<folder> cargo test -- --ignored` writes the card of every language as a BMP.
    #[test]
    #[ignore]
    fn cards_to_look_at() {
        let folder = std::path::PathBuf::from(std::env::var("CARDS").unwrap());
        let write = |file: String, c: &Card, ground: u32| {
            let mut b = b"BM".to_vec();
            for v in [54 + c.px.len() as u32 * 4, 0, 54, 40, c.w as u32, -c.h as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
                b.extend(v.to_le_bytes());
            }
            for p in &c.px {
                b.extend((0..4).map(|i| ((p >> (8 * i) & 0xFF) + (ground >> (8 * i) & 0xFF) * (255 - (p >> 24)) / 255) as u8));
            }
            std::fs::write(folder.join(file), b).unwrap();
        };
        for (code, _) in crate::lang::ALL {
            unsafe { crate::words::bh_addon_words(code.as_ptr(), code.len(), std::ptr::null_mut(), 0) };
            for (what, colors, light, s) in [("dark", &ONYX, false, 1.0), ("light", &PEARL, true, 1.0), ("large", &ONYX, false, 1.5)] {
                write(format!("{code}-{what}.bmp"), &card(&tr("Ping"), &some(), 80, 1, &Look::new(colors, light, s).unwrap()), colors[0]);
            }
        }
    }
}
