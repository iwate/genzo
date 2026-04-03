use crate::app::AppState;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
};

use super::{
    control_panel, export_modal, filer, info_bar, menu, metadata_modal, preview, settings_modal,
};

pub const WIDE_THRESHOLD: u16 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutMode {
    Wide,
    Narrow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppLayout {
    pub menu_bar: Rect,
    pub filer: Rect,
    pub preview: Option<Rect>,
    pub control_panel: Rect,
    pub info_bar: Rect,
}

pub fn calc_layout(area: Rect) -> AppLayout {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)])
        .split(area);

    let mode = if area.width >= WIDE_THRESHOLD {
        LayoutMode::Wide
    } else {
        LayoutMode::Narrow
    };

    match mode {
        LayoutMode::Wide => {
            let horizontal = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(15),
                    Constraint::Percentage(60),
                    Constraint::Percentage(25),
                ])
                .split(vertical[1]);
            AppLayout {
                menu_bar: vertical[0],
                filer: horizontal[0],
                preview: Some(horizontal[1]),
                control_panel: horizontal[2],
                info_bar: vertical[2],
            }
        }
        LayoutMode::Narrow => {
            let horizontal = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(vertical[1]);
            AppLayout {
                menu_bar: vertical[0],
                filer: horizontal[0],
                preview: None,
                control_panel: horizontal[1],
                info_bar: vertical[2],
            }
        }
    }
}

pub fn render(frame: &mut Frame, state: &mut AppState) {
    let full = frame.area();
    let layout = calc_layout(full);
    state.ui_state.frame_area = Some(full);
    state.ui_state.menu_area = Some(layout.menu_bar);
    state.ui_state.filer_area = Some(layout.filer);
    state.ui_state.control_panel_area = Some(layout.control_panel);

    menu::render(frame, state, layout.menu_bar);
    filer::render(frame, state, layout.filer);
    preview::render(frame, state, layout.preview);
    control_panel::render(frame, state, layout.control_panel);
    info_bar::render(frame, state, layout.info_bar);

    menu::render_dropdown(frame, state, full);

    if state.ui_state.show_preview_modal && !state.ui_state.show_metadata_modal && layout.preview.is_none() {
        preview::render_modal(frame, state, full);
    }   

    if state.ui_state.show_metadata_modal {
        metadata_modal::render(frame, state, full);
    }

    if state.ui_state.show_export_modal {
        export_modal::render(frame, state, full);
    }

    if state.ui_state.show_settings_modal {
        settings_modal::render(frame, state, full);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_layout_has_preview() {
        let area = Rect::new(0, 0, 120, 40);
        let layout = calc_layout(area);
        assert!(layout.preview.is_some());
    }

    #[test]
    fn narrow_layout_hides_preview() {
        let area = Rect::new(0, 0, 80, 30);
        let layout = calc_layout(area);
        assert!(layout.preview.is_none());
    }

    #[test]
    fn threshold_boundaries_are_correct() {
        assert!(calc_layout(Rect::new(0, 0, 99, 20)).preview.is_none());
        assert!(calc_layout(Rect::new(0, 0, 100, 20)).preview.is_some());
        assert!(calc_layout(Rect::new(0, 0, 101, 20)).preview.is_some());
    }
}
