use crate::models::DockEdge;
use crate::window::geometry::{detect_snap_edge, docked_pill_origin, expanded_panel_origin, PhysicalRect};
use crate::window::win32;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewWindow};

pub const PILL_HORIZONTAL_W: f64 = 264.0;
pub const PILL_HORIZONTAL_H: f64 = 46.0;
pub const PILL_VERTICAL_W: f64 = 48.0;
pub const PILL_VERTICAL_H: f64 = 128.0;
pub const EXPANDED_W: f64 = 436.0;
pub const EXPANDED_H: f64 = 610.0;
pub const SNAP_MARGIN_LOGICAL: f64 = 18.0;
pub const EDGE_INSET_LOGICAL: f64 = 8.0;

#[derive(Debug, Default)]
struct DockState {
    expanded: bool,
    docked_edge: Option<DockEdge>,
    hidden_by_fullscreen: bool,
    manually_hidden: bool,
    anchor_center: Option<(i32, i32)>,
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

    pub fn apply_initial_placement(&self, app: &AppHandle, saved: Option<(i32, i32, Option<DockEdge>)>) {
        let Some(window) = app.get_webview_window("island") else {
            return;
        };
        if let Some(hwnd) = Self::get_hwnd(&window) {
            win32::apply_tool_window_style(hwnd);
            let scale = window.scale_factor().unwrap_or(1.0);
            let work = win32::monitor_work_area_for_hwnd(hwnd).unwrap_or(PhysicalRect {
                x: 0,
                y: 0,
                width: (1920.0 * scale) as i32,
                height: (1040.0 * scale) as i32,
            });
            let (pw, ph) = (
                (PILL_HORIZONTAL_W * scale).round() as i32,
                (PILL_HORIZONTAL_H * scale).round() as i32,
            );
            let inset = (EDGE_INSET_LOGICAL * scale).round() as i32;
            let (x, y, edge) = match saved {
                Some((sx, sy, edge)) => {
                    let cx = sx.clamp(work.x, (work.right() - pw).max(work.x));
                    let cy = sy.clamp(work.y, (work.bottom() - ph).max(work.y));
                    (cx, cy, edge)
                }
                None => (work.x + (work.width - pw) / 2, work.y + inset + 6, Some(DockEdge::Top)),
            };
            let _ = window.set_size(Size::Physical(PhysicalSize::new(pw as u32, ph as u32)));
            let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
            if let Ok(mut s) = self.inner.lock() {
                s.docked_edge = edge;
                s.anchor_center = Some((x + pw / 2, y + ph / 2));
            }
            let _ = app.emit("dock-edge-changed", edge);
        }
    }

    pub fn set_expanded(&self, app: &AppHandle, expanded: bool) {
        let Some(window) = app.get_webview_window("island") else {
            return;
        };
        let scale = window.scale_factor().unwrap_or(1.0);
        let hwnd = Self::get_hwnd(&window);
        let work = hwnd
            .and_then(win32::monitor_work_area_for_hwnd)
            .unwrap_or(PhysicalRect {
                x: 0,
                y: 0,
                width: (1920.0 * scale) as i32,
                height: (1040.0 * scale) as i32,
            });

        let cur_pos = window.outer_position().unwrap_or(PhysicalPosition::new(work.x + 100, work.y + 20));
        let cur_size = window.outer_size().unwrap_or(PhysicalSize::new(264, 46));
        let cur_cx = cur_pos.x + (cur_size.width as i32) / 2;
        let cur_cy = cur_pos.y + (cur_size.height as i32) / 2;

        let (edge, anchor_x, anchor_y) = {
            let mut s = self.inner.lock().unwrap();
            if !s.expanded && expanded {
                // Entering expanded state: capture anchor center from collapsed pill.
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
            let (lw, lh) = match edge {
                Some(DockEdge::Left) | Some(DockEdge::Right) => (PILL_VERTICAL_W, PILL_VERTICAL_H),
                _ => (PILL_HORIZONTAL_W, PILL_HORIZONTAL_H),
            };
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

        let _ = window.set_size(Size::Physical(PhysicalSize::new(target_w as u32, target_h as u32)));
        let _ = window.set_position(Position::Physical(PhysicalPosition::new(tx, ty)));
        let _ = app.emit("island-expanded-changed", expanded);
    }

    pub fn snap_current_position(
        &self,
        app: &AppHandle,
        edge_docking_enabled: bool,
    ) -> Option<(i32, i32, Option<DockEdge>)> {
        let window = app.get_webview_window("island")?;
        let hwnd = Self::get_hwnd(&window)?;
        let scale = window.scale_factor().unwrap_or(1.0);
        let work = win32::monitor_work_area_for_hwnd(hwnd)?;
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

        let snapped = if edge_docking_enabled && !self.is_expanded() {
            detect_snap_edge(win_rect, work, SNAP_MARGIN_LOGICAL, scale)
        } else {
            None
        };

        let inset = (EDGE_INSET_LOGICAL * scale).round() as i32;
        let (final_x, final_y) = if let Some(edge) = snapped {
            let (lw, lh) = match edge {
                DockEdge::Left | DockEdge::Right => (PILL_VERTICAL_W, PILL_VERTICAL_H),
                DockEdge::Top | DockEdge::Bottom => (PILL_HORIZONTAL_W, PILL_HORIZONTAL_H),
            };
            let pw = (lw * scale).round() as i32;
            let ph = (lh * scale).round() as i32;
            let (nx, ny) = docked_pill_origin(edge, cx, cy, pw, ph, work, inset);
            let _ = window.set_size(Size::Physical(PhysicalSize::new(pw as u32, ph as u32)));
            let _ = window.set_position(Position::Physical(PhysicalPosition::new(nx, ny)));
            (nx, ny)
        } else {
            let (pw, ph) = if self.is_expanded() {
                (win_rect.width, win_rect.height)
            } else {
                let w = (PILL_HORIZONTAL_W * scale).round() as i32;
                let h = (PILL_HORIZONTAL_H * scale).round() as i32;
                let _ = window.set_size(Size::Physical(PhysicalSize::new(w as u32, h as u32)));
                (w, h)
            };
            let nx = pos.x.clamp(work.x + inset, (work.right() - pw - inset).max(work.x));
            let ny = pos.y.clamp(work.y + inset, (work.bottom() - ph - inset).max(work.y));
            let _ = window.set_position(Position::Physical(PhysicalPosition::new(nx, ny)));
            (nx, ny)
        };

        if let Ok(mut s) = self.inner.lock() {
            s.docked_edge = snapped;
            s.anchor_center = Some((final_x + (sz.width as i32) / 2, final_y + (sz.height as i32) / 2));
        }
        let _ = app.emit("dock-edge-changed", snapped);
        Some((final_x, final_y, snapped))
    }

    pub fn update_fullscreen_visibility(&self, app: &AppHandle, auto_hide_enabled: bool) {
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
}
