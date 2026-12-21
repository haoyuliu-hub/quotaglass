use crate::models::DockEdge;
use crate::window::geometry::{detect_snap_edge, docked_pill_origin, expanded_panel_origin, PhysicalRect};
#[cfg(windows)]
use crate::window::win32;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewWindow};

pub const PILL_HORIZONTAL_DEFAULT_W: f64 = 171.0;
pub const PILL_HORIZONTAL_H: f64 = 46.0;
pub const PILL_VERTICAL_W: f64 = 46.0;
pub const PILL_VERTICAL_DEFAULT_H: f64 = 158.0;
pub const EXPANDED_W: f64 = 436.0;
pub const EXPANDED_H: f64 = 610.0;
pub const EXPANDED_HEADER_MID_Y_LOGICAL: f64 = 24.0;
pub const SNAP_MARGIN_LOGICAL: f64 = 18.0;
pub const EDGE_INSET_LOGICAL: f64 = 8.0;
const PROGRAMMATIC_MOVE_COOLDOWN: Duration = Duration::from_millis(320);

/// Computes dynamic logical `(width, height)` for the collapsed pill with the rightmost `%` removed.
pub fn pill_dimensions_for_accounts(
    edge: Option<DockEdge>,
    account_count: usize,
    click_through: bool,
    is_offline: bool,
) -> (f64, f64) {
    match edge {
        Some(DockEdge::Left) | Some(DockEdge::Right) => {
            if account_count == 0 {
                return (PILL_VERTICAL_W, 78.0);
            }
            let n = account_count.min(4);
            let overflow = account_count > 4;
            let h = 24.0
                + (n as f64) * 26.0
                + (n.saturating_sub(1) as f64) * 6.0
                + if overflow { 18.0 } else { 0.0 }
                + if click_through { 13.0 } else { 0.0 }
                + if is_offline { 13.0 } else { 0.0 }
                + 14.0;
            (PILL_VERTICAL_W, h.clamp(78.0, 198.0))
        }
        _ => {
            if account_count == 0 {
                return (160.0, PILL_HORIZONTAL_H);
            }
            let n = account_count.min(5);
            let overflow = account_count > 5;
            let w = 26.0
                + (n as f64) * 28.0
                + (n.saturating_sub(1) as f64) * 7.0
                + 14.0
                + if overflow { 30.0 } else { 0.0 }
                + if click_through { 15.0 } else { 0.0 }
                + if is_offline { 15.0 } else { 0.0 };
            (w.clamp(84.0, 260.0), PILL_HORIZONTAL_H)
        }
    }
}

#[derive(Debug)]
struct DockState {
    expanded: bool,
    docked_edge: Option<DockEdge>,
    hidden_by_fullscreen: bool,
    manually_hidden: bool,
    anchor_center: Option<(i32, i32)>,
    pill_account_count: usize,
    pill_click_through: bool,
    pill_is_offline: bool,
    last_programmatic_move: Option<Instant>,
}

impl Default for DockState {
    fn default() -> Self {
        Self {
            expanded: false,
            docked_edge: None,
            hidden_by_fullscreen: false,
            manually_hidden: false,
            anchor_center: None,
            pill_account_count: 4,
            pill_click_through: false,
            pill_is_offline: false,
            last_programmatic_move: None,
        }
    }
}

fn apply_bounds(window: &WebviewWindow, hwnd: Option<isize>, x: i32, y: i32, w: i32, h: i32) {
    #[cfg(windows)]
    {
        if let Some(hw) = hwnd {
            win32::set_window_bounds(hw, x, y, w, h);
            return;
        }
    }
    let _ = hwnd;
    let _ = window.set_size(Size::Physical(PhysicalSize::new(w as u32, h as u32)));
    let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
}

fn work_area_for_window(window: &WebviewWindow, hwnd: Option<isize>) -> PhysicalRect {
    #[cfg(windows)]
    {
        if let Some(hw) = hwnd {
            if let Some(area) = win32::monitor_work_area_for_hwnd(hw) {
                return area;
            }
        }
    }
    let _ = hwnd;
    if let Some(m) = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten())
    {
        let area = m.work_area();
        return PhysicalRect {
            x: area.position.x,
            y: area.position.y,
            width: area.size.width as i32,
            height: area.size.height as i32,
        };
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    PhysicalRect {
        x: 0,
        y: 0,
        width: (1920.0 * scale) as i32,
        height: (1040.0 * scale) as i32,
    }
}

#[derive(Clone, Default)]
pub struct DockManager {
    inner: Arc<Mutex<DockState>>,
}

impl DockManager {
    pub fn new(initial_edge: Option<DockEdge>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(DockState {
                docked_edge: initial_edge,
                ..Default::default()
            })),
        }
    }

    pub fn docked_edge(&self) -> Option<DockEdge> {
        self.inner.lock().ok().and_then(|s| s.docked_edge)
    }

    pub fn is_expanded(&self) -> bool {
        self.inner.lock().map(|s| s.expanded).unwrap_or(false)
    }

    pub fn set_manually_hidden(&self, hidden: bool) {
        if let Ok(mut s) = self.inner.lock() {
            s.manually_hidden = hidden;
        }
    }

    pub fn is_manually_hidden(&self) -> bool {
        self.inner.lock().map(|s| s.manually_hidden).unwrap_or(false)
    }

    pub fn rescue_to_primary_monitor(
        &self,
        app: &AppHandle,
        account_count: usize,
        click_through: bool,
        is_offline: bool,
    ) -> Option<(i32, i32, Option<DockEdge>)> {
        let window = app.get_webview_window("island")?;
        if let Ok(mut s) = self.inner.lock() {
            s.manually_hidden = false;
            s.hidden_by_fullscreen = false;
            s.expanded = false;
            s.docked_edge = Some(DockEdge::Top);
            s.pill_account_count = account_count;
            s.pill_click_through = click_through;
            s.pill_is_offline = is_offline;
        }
        let hwnd = Self::get_hwnd(&window);
        let scale = window.scale_factor().unwrap_or(1.0);
        let work = window
            .primary_monitor()
            .ok()
            .flatten()
            .map(|m| {
                let area = m.work_area();
                PhysicalRect {
                    x: area.position.x,
                    y: area.position.y,
                    width: area.size.width as i32,
                    height: area.size.height as i32,
                }
            })
            .unwrap_or(PhysicalRect {
                x: 0,
                y: 0,
                width: (1920.0 * scale) as i32,
                height: (1040.0 * scale) as i32,
            });
        let (lw, lh) = pill_dimensions_for_accounts(
            Some(DockEdge::Top),
            account_count,
            click_through,
            is_offline,
        );
        let (pw, ph) = ((lw * scale).round() as i32, (lh * scale).round() as i32);
        let inset = (EDGE_INSET_LOGICAL * scale).round() as i32;
        let x = work.x + (work.width - pw) / 2;
        let y = work.y + inset + 6;
        self.mark_programmatic_move();
        apply_bounds(&window, hwnd, x, y, pw, ph);
        let _ = window.show();
        let _ = window.set_always_on_top(true);
        if let Ok(mut s) = self.inner.lock() {
            s.anchor_center = Some((x + pw / 2, y + ph / 2));
        }
        let _ = app.emit("island-expanded-changed", false);
        let _ = app.emit("dock-edge-changed", Some(DockEdge::Top));
        Some((x, y, Some(DockEdge::Top)))
    }

    pub fn mark_programmatic_move(&self) {
        if let Ok(mut s) = self.inner.lock() {
            s.last_programmatic_move = Some(Instant::now());
        }
    }

    pub fn is_programmatic_move_recent(&self) -> bool {
        self.inner
            .lock()
            .ok()
            .and_then(|s| s.last_programmatic_move)
            .map(|t| t.elapsed() < PROGRAMMATIC_MOVE_COOLDOWN)
            .unwrap_or(false)
    }

    pub fn get_hwnd(window: &WebviewWindow) -> Option<isize> {
        #[cfg(windows)]
        {
            window.hwnd().ok().map(|h| h.0 as isize)
        }
        #[cfg(not(windows))]
        {
            let _ = window;
            None
        }
    }

    pub fn apply_click_through(window: &WebviewWindow, enabled: bool) {
        #[cfg(windows)]
        {
            if let Some(hwnd) = Self::get_hwnd(window) {
                win32::set_click_through(hwnd, enabled);
                return;
            }
        }
        let _ = window.set_ignore_cursor_events(enabled);
    }

    fn current_pill_logical(&self, edge: Option<DockEdge>) -> (f64, f64) {
        let s = self.inner.lock().unwrap();
        pill_dimensions_for_accounts(
            edge,
            s.pill_account_count,
            s.pill_click_through,
            s.pill_is_offline,
        )
    }

    pub fn apply_initial_placement(
        &self,
        app: &AppHandle,
        saved: Option<(i32, i32, Option<DockEdge>)>,
        account_count: usize,
        click_through: bool,
        is_offline: bool,
    ) {
        let Some(window) = app.get_webview_window("island") else {
            return;
        };
        if let Ok(mut s) = self.inner.lock() {
            s.pill_account_count = account_count;
            s.pill_click_through = click_through;
            s.pill_is_offline = is_offline;
        }
        let hwnd = Self::get_hwnd(&window);
        #[cfg(windows)]
        if let Some(hw) = hwnd {
            win32::apply_tool_window_style(hw);
        }
        let scale = window.scale_factor().unwrap_or(1.0);
        let work = work_area_for_window(&window, hwnd);
        let init_edge = saved.and_then(|s| s.2).or(Some(DockEdge::Top));
        let (lw, lh) = pill_dimensions_for_accounts(init_edge, account_count, click_through, is_offline);
        let (pw, ph) = ((lw * scale).round() as i32, (lh * scale).round() as i32);
        let inset = (EDGE_INSET_LOGICAL * scale).round() as i32;
        let (x, y, edge) = match saved {
            Some((sx, sy, edge)) => {
                let cx = sx.clamp(work.x, (work.right() - pw).max(work.x));
                let cy = sy.clamp(work.y, (work.bottom() - ph).max(work.y));
                (cx, cy, edge)
            }
            None => (work.x + (work.width - pw) / 2, work.y + inset + 6, Some(DockEdge::Top)),
        };
        self.mark_programmatic_move();
        apply_bounds(&window, hwnd, x, y, pw, ph);
        if let Ok(mut s) = self.inner.lock() {
            s.docked_edge = edge;
            s.anchor_center = Some((x + pw / 2, y + ph / 2));
        }
        let _ = app.emit("dock-edge-changed", edge);
    }

    pub fn sync_pill_size(
        &self,
        app: &AppHandle,
        account_count: usize,
        click_through: bool,
        is_offline: bool,
    ) {
        let (expanded, edge, anchor, changed) = {
            let mut s = self.inner.lock().unwrap();
            let changed = s.pill_account_count != account_count
                || s.pill_click_through != click_through
                || s.pill_is_offline != is_offline;
            s.pill_account_count = account_count;
            s.pill_click_through = click_through;
            s.pill_is_offline = is_offline;
            (s.expanded, s.docked_edge, s.anchor_center, changed)
        };
        if !changed || expanded {
            return;
        }
        let Some(window) = app.get_webview_window("island") else {
            return;
        };
        let scale = window.scale_factor().unwrap_or(1.0);
        let hwnd = Self::get_hwnd(&window);
        let work = work_area_for_window(&window, hwnd);
        let (lw, lh) = pill_dimensions_for_accounts(edge, account_count, click_through, is_offline);
        let (pw, ph) = ((lw * scale).round() as i32, (lh * scale).round() as i32);
        let inset = (EDGE_INSET_LOGICAL * scale).round() as i32;
        let cur_pos = window.outer_position().unwrap_or(PhysicalPosition::new(work.x + 100, work.y + 20));
        let cur_sz = window.outer_size().unwrap_or(PhysicalSize::new(pw as u32, ph as u32));
        let (ax, ay) = anchor.unwrap_or((cur_pos.x + (cur_sz.width as i32) / 2, cur_pos.y + (cur_sz.height as i32) / 2));
        let (tx, ty) = match edge {
            Some(e) => docked_pill_origin(e, ax, ay, pw, ph, work, inset),
            None => (
                (ax - pw / 2).clamp(work.x + inset, (work.right() - pw - inset).max(work.x)),
                (ay - ph / 2).clamp(work.y + inset, (work.bottom() - ph - inset).max(work.y)),
            ),
        };
        if (cur_sz.width as i32 - pw).abs() <= 1
            && (cur_sz.height as i32 - ph).abs() <= 1
            && (cur_pos.x - tx).abs() <= 1
            && (cur_pos.y - ty).abs() <= 1
        {
            return;
        }
        self.mark_programmatic_move();
        apply_bounds(&window, hwnd, tx, ty, pw, ph);
        if let Ok(mut s) = self.inner.lock() {
            s.anchor_center = Some((tx + pw / 2, ty + ph / 2));
        }
    }

    pub fn set_expanded(&self, app: &AppHandle, expanded: bool) {
        let Some(window) = app.get_webview_window("island") else {
            return;
        };
        let scale = window.scale_factor().unwrap_or(1.0);
        let hwnd = Self::get_hwnd(&window);
        let work = work_area_for_window(&window, hwnd);

        let cur_pos = window.outer_position().unwrap_or(PhysicalPosition::new(work.x + 100, work.y + 20));
        let cur_size = window.outer_size().unwrap_or(PhysicalSize::new(PILL_HORIZONTAL_DEFAULT_W as u32, PILL_HORIZONTAL_H as u32));
        let cur_cx = cur_pos.x + (cur_size.width as i32) / 2;
        let cur_cy = cur_pos.y + (cur_size.height as i32) / 2;

        let (edge, anchor_x, anchor_y) = {
            let mut s = self.inner.lock().unwrap();
            if !s.expanded && expanded {
                s.anchor_center = Some((cur_cx, cur_cy));
            }
            s.expanded = expanded;
            let (ax, ay) = s.anchor_center.unwrap_or((cur_cx, cur_cy));
            (s.docked_edge, ax, ay)
        };

        let inset = (EDGE_INSET_LOGICAL * scale).round() as i32;
        let (target_w, target_h, tx, ty) = if expanded {
            let w = (EXPANDED_W * scale).round() as i32;
            let h = (EXPANDED_H * scale).round() as i32;
            let (x, y) = expanded_panel_origin(edge, anchor_x, anchor_y, w, h, work, inset);
            (w, h, x, y)
        } else {
            let (lw, lh) = self.current_pill_logical(edge);
            let w = (lw * scale).round() as i32;
            let h = (lh * scale).round() as i32;
            let (x, y) = match edge {
                Some(e) => docked_pill_origin(e, anchor_x, anchor_y, w, h, work, inset),
                None => (
                    (anchor_x - w / 2).clamp(work.x + inset, (work.right() - w - inset).max(work.x)),
                    (anchor_y - h / 2).clamp(work.y + inset, (work.bottom() - h - inset).max(work.y)),
                ),
            };
            (w, h, x, y)
        };

        self.mark_programmatic_move();
        apply_bounds(&window, hwnd, tx, ty, target_w, target_h);
        if !expanded {
            if let Ok(mut s) = self.inner.lock() {
                s.anchor_center = Some((tx + target_w / 2, ty + target_h / 2));
            }
        }
        let _ = app.emit("island-expanded-changed", expanded);
    }

    pub fn snap_current_position(
        &self,
        app: &AppHandle,
        edge_docking_enabled: bool,
    ) -> Option<(i32, i32, Option<DockEdge>)> {
        let window = app.get_webview_window("island")?;
        let hwnd = Self::get_hwnd(&window);
        let scale = window.scale_factor().unwrap_or(1.0);
        let work = work_area_for_window(&window, hwnd);
        let pos = window.outer_position().ok()?;
        let sz = window.outer_size().ok()?;
        let win_rect = PhysicalRect {
            x: pos.x,
            y: pos.y,
            width: sz.width as i32,
            height: sz.height as i32,
        };
        let cx = win_rect.x + win_rect.width / 2;
        let cy = win_rect.y + win_rect.height / 2;
        let expanded = self.is_expanded();

        let snapped = if edge_docking_enabled {
            detect_snap_edge(win_rect, work, SNAP_MARGIN_LOGICAL, scale)
        } else {
            None
        };

        let inset = (EDGE_INSET_LOGICAL * scale).round() as i32;
        let (final_x, final_y, final_w, final_h) = if expanded {
            let pw = win_rect.width;
            let ph = win_rect.height;
            let (nx, ny) = match snapped {
                Some(DockEdge::Left) => (work.x + inset, pos.y.clamp(work.y + inset, (work.bottom() - ph - inset).max(work.y))),
                Some(DockEdge::Right) => (work.right() - pw - inset, pos.y.clamp(work.y + inset, (work.bottom() - ph - inset).max(work.y))),
                Some(DockEdge::Top) => (pos.x.clamp(work.x + inset, (work.right() - pw - inset).max(work.x)), work.y + inset),
                Some(DockEdge::Bottom) => (pos.x.clamp(work.x + inset, (work.right() - pw - inset).max(work.x)), work.bottom() - ph - inset),
                None => (
                    pos.x.clamp(work.x + inset, (work.right() - pw - inset).max(work.x)),
                    pos.y.clamp(work.y + inset, (work.bottom() - ph - inset).max(work.y)),
                ),
            };
            (nx, ny, pw, ph)
        } else if let Some(edge) = snapped {
            let (lw, lh) = self.current_pill_logical(Some(edge));
            let pw = (lw * scale).round() as i32;
            let ph = (lh * scale).round() as i32;
            let (nx, ny) = docked_pill_origin(edge, cx, cy, pw, ph, work, inset);
            (nx, ny, pw, ph)
        } else {
            let (lw, lh) = self.current_pill_logical(None);
            let pw = (lw * scale).round() as i32;
            let ph = (lh * scale).round() as i32;
            let nx = pos.x.clamp(work.x + inset, (work.right() - pw - inset).max(work.x));
            let ny = pos.y.clamp(work.y + inset, (work.bottom() - ph - inset).max(work.y));
            (nx, ny, pw, ph)
        };

        if (final_x - pos.x).abs() > 0
            || (final_y - pos.y).abs() > 0
            || (final_w - win_rect.width).abs() > 0
            || (final_h - win_rect.height).abs() > 0
        {
            self.mark_programmatic_move();
            apply_bounds(&window, hwnd, final_x, final_y, final_w, final_h);
        }

        // Compute collapsed-equivalent anchor so collapsing from an expanded drag never teleports 305px down.
        let header_mid_y = final_y + (EXPANDED_HEADER_MID_Y_LOGICAL * scale).round() as i32;
        let (anchor_x, anchor_y) = if expanded {
            match snapped {
                Some(DockEdge::Left) => (work.x + inset, final_y + final_h / 2),
                Some(DockEdge::Right) => (work.right() - inset, final_y + final_h / 2),
                Some(DockEdge::Bottom) => (final_x + final_w / 2, work.bottom() - inset),
                _ => (final_x + final_w / 2, header_mid_y),
            }
        } else {
            (final_x + final_w / 2, final_y + final_h / 2)
        };

        let (save_x, save_y) = if expanded {
            let (lw, lh) = self.current_pill_logical(snapped);
            let pw = (lw * scale).round() as i32;
            let ph = (lh * scale).round() as i32;
            match snapped {
                Some(e) => docked_pill_origin(e, anchor_x, anchor_y, pw, ph, work, inset),
                None => (
                    (anchor_x - pw / 2).clamp(work.x + inset, (work.right() - pw - inset).max(work.x)),
                    (anchor_y - ph / 2).clamp(work.y + inset, (work.bottom() - ph - inset).max(work.y)),
                ),
            }
        } else {
            (final_x, final_y)
        };

        if let Ok(mut s) = self.inner.lock() {
            s.docked_edge = snapped;
            s.anchor_center = Some((anchor_x, anchor_y));
        }
        let _ = app.emit("dock-edge-changed", snapped);
        Some((save_x, save_y, snapped))
    }

    pub fn update_fullscreen_visibility(&self, app: &AppHandle, auto_hide_enabled: bool) {
        #[cfg(windows)]
        {
            let Some(window) = app.get_webview_window("island") else {
                return;
            };
            let Some(hwnd) = Self::get_hwnd(&window) else {
                return;
            };
            let should_hide = auto_hide_enabled && win32::is_fullscreen_app_active(hwnd);
            let mut s = self.inner.lock().unwrap();
            if s.manually_hidden {
                return;
            }
            if should_hide && !s.hidden_by_fullscreen {
                s.hidden_by_fullscreen = true;
                let _ = window.hide();
            } else if !should_hide && s.hidden_by_fullscreen {
                s.hidden_by_fullscreen = false;
                let _ = window.show();
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (app, auto_hide_enabled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_dynamic_pill_dimensions_without_right_percentage() {
        assert_eq!(pill_dimensions_for_accounts(Some(DockEdge::Top), 0, false, false), (160.0, 46.0));
        assert_eq!(pill_dimensions_for_accounts(Some(DockEdge::Top), 1, false, false), (84.0, 46.0));
        assert_eq!(pill_dimensions_for_accounts(Some(DockEdge::Top), 4, false, false), (173.0, 46.0));
        assert_eq!(pill_dimensions_for_accounts(Some(DockEdge::Top), 6, false, false), (238.0, 46.0));
        let (vw, vh) = pill_dimensions_for_accounts(Some(DockEdge::Right), 4, false, false);
        assert_eq!(vw, 46.0);
        assert!(vh >= 150.0);
    }
}
