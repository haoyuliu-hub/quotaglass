// MIT-adapted from SeptYagu/codex-usage-overlay (src-tauri/src/geometry.rs).

use crate::models::DockEdge;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl PhysicalRect {
    pub fn right(&self) -> i32 {
        self.x + self.width
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }
}

pub fn detect_snap_edge(
    win: PhysicalRect,
    work: PhysicalRect,
    margin_logical: f64,
    scale: f64,
) -> Option<DockEdge> {
    let margin = (margin_logical * scale).round() as i32;
    let dist_left = (win.x - work.x).abs();
    let dist_right = (work.right() - win.right()).abs();
    let dist_top = (win.y - work.y).abs();
    let dist_bottom = (work.bottom() - win.bottom()).abs();

    let mut best: Option<(i32, DockEdge)> = None;
    for (d, edge) in [
        (dist_left, DockEdge::Left),
        (dist_right, DockEdge::Right),
        (dist_top, DockEdge::Top),
        (dist_bottom, DockEdge::Bottom),
    ] {
        if d <= margin && best.map(|b| d < b.0).unwrap_or(true) {
            best = Some((d, edge));
        }
    }
    best.map(|b| b.1)
}

/// Computes the docked position (physical pixels) for a collapsed pill hugging `edge`.
pub fn docked_pill_origin(
    edge: DockEdge,
    anchor_center_x: i32,
    anchor_center_y: i32,
    pill_w: i32,
    pill_h: i32,
    work: PhysicalRect,
    inset_px: i32,
) -> (i32, i32) {
    let (mut x, mut y) = match edge {
        DockEdge::Left => (work.x + inset_px, anchor_center_y - pill_h / 2),
        DockEdge::Right => (work.right() - pill_w - inset_px, anchor_center_y - pill_h / 2),
        DockEdge::Top => (anchor_center_x - pill_w / 2, work.y + inset_px),
        DockEdge::Bottom => (anchor_center_x - pill_w / 2, work.bottom() - pill_h - inset_px),
    };
    x = x.clamp(work.x + inset_px, (work.right() - pill_w - inset_px).max(work.x));
    y = y.clamp(work.y + inset_px, (work.bottom() - pill_h - inset_px).max(work.y));
    (x, y)
}

/// Computes an expanded panel position anchored to the pill center, clamped cleanly inside
/// the active monitor's work area so it never clips off-screen on any monitor or DPI scale.
pub fn expanded_panel_origin(
    edge: Option<DockEdge>,
    anchor_center_x: i32,
    anchor_center_y: i32,
    panel_w: i32,
    panel_h: i32,
    work: PhysicalRect,
    inset_px: i32,
) -> (i32, i32) {
    let (mut x, mut y) = match edge {
        Some(DockEdge::Left) => (work.x + inset_px, anchor_center_y - panel_h / 2),
        Some(DockEdge::Right) => (work.right() - panel_w - inset_px, anchor_center_y - panel_h / 2),
        Some(DockEdge::Top) => (anchor_center_x - panel_w / 2, work.y + inset_px),
        Some(DockEdge::Bottom) => (anchor_center_x - panel_w / 2, work.bottom() - panel_h - inset_px),
        None => (anchor_center_x - panel_w / 2, anchor_center_y - panel_h / 2),
    };
    x = x.clamp(work.x + inset_px, (work.right() - panel_w - inset_px).max(work.x));
    y = y.clamp(work.y + inset_px, (work.bottom() - panel_h - inset_px).max(work.y));
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_within_dpi_scaled_margin() {
        let work = PhysicalRect { x: 0, y: 0, width: 2560, height: 1400 };
        let near_right = PhysicalRect { x: 2290, y: 120, width: 260, height: 46 };
        assert_eq!(detect_snap_edge(near_right, work, 16.0, 1.5), Some(DockEdge::Right));

        let center = PhysicalRect { x: 1100, y: 500, width: 260, height: 46 };
        assert_eq!(detect_snap_edge(center, work, 16.0, 1.5), None);
    }

    #[test]
    fn expanded_panel_stays_inside_monitor_work_area() {
        let work = PhysicalRect { x: 0, y: 0, width: 1920, height: 1032 };
        let (x, y) = expanded_panel_origin(Some(DockEdge::Right), 1910, 40, 420, 560, work, 8);
        assert_eq!(x, 1920 - 420 - 8);
        assert_eq!(y, 8);
    }
}
