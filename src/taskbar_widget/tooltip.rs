//! Reference detail-card hover for complete device cells, including gaps.
use super::{hover_card::HoverCard, StripItem};
use crate::win32::{Handle, Rect};
use std::{
    mem,
    time::{Duration, Instant},
};
use winapi::um::winuser as wu;

fn hover_window(under: Handle, strip: Handle, taskbar: Handle) -> bool {
    !under.is_null()
        && (under == strip
            || under == taskbar
            || unsafe { wu::IsChild(taskbar as _, under as _) != 0 })
}

struct Tool {
    rect: Rect,
    item: StripItem,
}
pub(super) struct Tooltips {
    owner: Handle,
    tools: Vec<Tool>,
    pending: Option<(usize, Instant)>,
    active: Option<usize>,
    light: bool,
    card: HoverCard,
}
impl Tooltips {
    pub(super) fn new(owner: Handle) -> Self {
        Self {
            owner,
            tools: Vec::new(),
            pending: None,
            active: None,
            light: true,
            card: Default::default(),
        }
    }
    pub(super) fn sync(&mut self, cells: Vec<(Rect, StripItem)>, _scale: f32, light: bool) {
        if self.light == light
            && self.tools.len() == cells.len()
            && self
                .tools
                .iter()
                .zip(&cells)
                .all(|(tool, (rect, item))| tool.rect == *rect && tool.item == *item)
        {
            return;
        }
        // A fresh measurement changes the details, not the hovered cell. Keep
        // its open card/dwell timer and let tick repaint the new data in place.
        let same_cells = self.tools.len() == cells.len()
            && self.tools.iter().zip(&cells).all(|(tool, (rect, item))| {
                tool.rect == *rect
                    && tool.item.kind == item.kind
                    && tool.item.details.name == item.details.name
            });
        if !same_cells {
            self.hide();
        }
        self.light = light;
        self.tools = cells
            .into_iter()
            .map(|(rect, item)| Tool { rect, item })
            .collect();
    }
    pub(super) fn hide(&mut self) {
        self.pending = None;
        self.active = None;
        self.card.hide();
    }
    pub(super) fn destroy(&mut self) {
        self.hide();
        self.tools.clear();
        self.card = Default::default();
    }
    pub(super) fn tick(&mut self) {
        if self.owner.is_null() {
            return;
        }
        unsafe {
            let mut point: winapi::shared::windef::POINT = mem::zeroed();
            let mut bounds: winapi::shared::windef::RECT = mem::zeroed();
            if wu::IsWindowVisible(self.owner as _) == 0
                || wu::GetCursorPos(&mut point) == 0
                || wu::GetWindowRect(self.owner as _, &mut bounds) == 0
                || wu::GetAsyncKeyState(wu::VK_LBUTTON) < 0
                || wu::GetAsyncKeyState(wu::VK_RBUTTON) < 0
            {
                self.hide();
                return;
            }
            let under = wu::WindowFromPoint(point);
            let parent = wu::GetParent(self.owner as _);
            if !hover_window(under as _, self.owner, parent as _) {
                self.hide();
                return;
            }
            let (x, y) = (point.x - bounds.left, point.y - bounds.top);
            let Some(index) = self.tools.iter().position(|tool| {
                x >= tool.rect.left
                    && x < tool.rect.right
                    && y >= tool.rect.top
                    && y < tool.rect.bottom
            }) else {
                self.hide();
                return;
            };
            let now = Instant::now();
            if self.active != Some(index) {
                let Some((_, since)) = self.pending.filter(|(candidate, _)| *candidate == index)
                else {
                    self.hide();
                    self.pending = Some((index, now));
                    return;
                };
                if now.duration_since(since) < Duration::from_millis(400) {
                    return;
                }
            }
            let tool = &self.tools[index];
            let anchor = Rect::new(
                bounds.left + tool.rect.left,
                bounds.top,
                bounds.left + tool.rect.right,
                bounds.bottom,
            );
            if self.card.show(parent as _, anchor, &tool.item, self.light) {
                self.active = Some(index);
            } else {
                self.hide();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;
    #[test]
    fn detail_cells_replace_old_entries_and_include_their_gaps() {
        let mut tips = Tooltips::new(ptr::null_mut());
        let item = StripItem {
            level: None,
            charging: false,
            kind: Default::default(),
            low_threshold: 20,
            tooltip: String::new(),
            details: Default::default(),
        };
        tips.sync(
            vec![
                (Rect::new(0, 0, 150, 80), item.clone()),
                (Rect::new(150, 0, 400, 80), item.clone()),
            ],
            2.0,
            true,
        );
        assert_eq!(tips.tools.len(), 2);
        assert_eq!(tips.tools[1].rect.left, tips.tools[0].rect.right);
        tips.sync(vec![(Rect::new(0, 0, 200, 80), item)], 2.0, false);
        assert_eq!(tips.tools.len(), 1);
        assert!(!tips.light);
        tips.destroy();
        assert!(tips.tools.is_empty());
    }
    #[test]
    fn unrelated_windows_cannot_trigger_a_detail_card() {
        unsafe {
            let class = crate::win32::to_wide("STATIC");
            let root = wu::CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                wu::WS_POPUP,
                -10000,
                -10000,
                400,
                80,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            assert!(!root.is_null());
            let child = wu::CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                wu::WS_CHILD,
                0,
                0,
                400,
                80,
                root,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            assert!(hover_window(root as _, child as _, root as _));
            assert!(hover_window(child as _, child as _, root as _));
            assert!(!hover_window(
                wu::GetDesktopWindow() as _,
                child as _,
                root as _
            ));
            assert!(!hover_window(ptr::null_mut(), child as _, root as _));
            wu::DestroyWindow(root);
        }
    }
    #[test]
    fn fresh_measurements_preserve_hover_but_layout_changes_reset_it() {
        let mut tips = Tooltips::new(ptr::null_mut());
        let rect = Rect::new(0, 0, 150, 80);
        let mut item = StripItem {
            level: None,
            charging: false,
            kind: Default::default(),
            low_threshold: 20,
            tooltip: String::new(),
            details: Default::default(),
        };
        tips.sync(vec![(rect, item.clone())], 2.0, true);
        let since = Instant::now();
        tips.pending = Some((0, since));
        tips.active = Some(0);
        item.details.updated = Some(1234);
        tips.sync(vec![(rect, item.clone())], 2.0, false);
        assert_eq!(tips.pending, Some((0, since)));
        assert_eq!(tips.active, Some(0));
        assert_eq!(tips.tools[0].item.details.updated, Some(1234));
        tips.sync(vec![(Rect::new(0, 0, 170, 80), item)], 2.0, false);
        assert!(tips.pending.is_none());
        assert!(tips.active.is_none());
    }
}
