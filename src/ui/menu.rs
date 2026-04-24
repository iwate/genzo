use crate::app::{AppCommand, AppState, PaneFocus};
use crate::develop::ExportFormat;
use crate::ui::{preview, settings_modal};
use crossterm::event::{Event, KeyCode, KeyEventKind, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuState {
    pub open: bool,
    pub selected_menu: usize,
    pub selected_item: usize,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            open: false,
            selected_menu: 0,
            selected_item: 0,
        }
    }
}

const TOP_MENUS: [&str; 5] = ["File", "Edit", "View", "Export", "Settings"];

pub fn render(frame: &mut Frame, state: &AppState, area: Rect) {
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (i, name) in TOP_MENUS.iter().enumerate() {
        let mut style = Style::default();
        if i == state.ui_state.menu_state.selected_menu && state.ui_state.focus == PaneFocus::Menu {
            style = style.bg(Color::Cyan).fg(Color::Black).add_modifier(Modifier::BOLD);
        }
        spans.push(Span::styled(format!(" {} ", name), style));
        if i < TOP_MENUS.len() - 1 {
            spans.push(" ".into());
        }
    }
    
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

pub fn render_dropdown(frame: &mut Frame, state: &AppState, full_area: Rect) {
    if !state.ui_state.menu_state.open {
        return;
    }

    let Some(items) = current_menu_items(state.ui_state.menu_state.selected_menu) else {
        return;
    };

    let Some(popup) = dropdown_rect(state).or_else(|| {
        Some(Rect::new(
            full_area.x.saturating_add((state.ui_state.menu_state.selected_menu as u16) * 8),
            full_area.y.saturating_add(1),
            22,
            items.len() as u16 + 2,
        ))
    }) else {
        return;
    };

    let list_items: Vec<ListItem<'_>> = items
        .iter()
        .map(|item| {
            let style = if item.enabled {
                Style::default()
            } else {
                Style::default().fg(Color::DarkGray)
            };
            ListItem::new(item.label).style(style)
        })
        .collect();

    let list = List::new(list_items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan)),
        )
        .highlight_style(Style::default().bg(Color::Cyan).fg(Color::Black));

    frame.render_widget(Clear, popup);
    let mut list_state = list_state(state.ui_state.menu_state.selected_item);
    frame.render_stateful_widget(list, popup, &mut list_state);
}

pub fn handle_event(state: &mut AppState, event: &Event) -> bool {
    match event {
        Event::Key(key) if state.ui_state.focus == PaneFocus::Menu && key.kind == KeyEventKind::Press => match key.code {
            KeyCode::Left | KeyCode::Char('h') => {
                state.ui_state.menu_state.selected_menu =
                    state.ui_state.menu_state.selected_menu.saturating_sub(1);
                state.ui_state.menu_state.selected_item = 0;
                true
            }
            KeyCode::Right | KeyCode::Char('l') => {
                state.ui_state.menu_state.selected_menu =
                    (state.ui_state.menu_state.selected_menu + 1).min(TOP_MENUS.len() - 1);
                state.ui_state.menu_state.selected_item = 0;
                true
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if state.ui_state.menu_state.open {
                    apply_selected_action(state);
                } else {
                    state.ui_state.menu_state.open = true;
                }
                true
            }
            KeyCode::Down => {
                if state.ui_state.menu_state.open {
                    if let Some(items) = current_menu_items(state.ui_state.menu_state.selected_menu) {
                        let max = items.len().saturating_sub(1);
                        state.ui_state.menu_state.selected_item =
                            (state.ui_state.menu_state.selected_item + 1).min(max);
                    }
                } else {
                    state.ui_state.menu_state.open = true;
                }
                true
            }
            KeyCode::Up | KeyCode::Char('k') => {
                state.ui_state.menu_state.selected_item =
                    state.ui_state.menu_state.selected_item.saturating_sub(1);
                true
            }
            KeyCode::Char('j') => {
                if let Some(items) = current_menu_items(state.ui_state.menu_state.selected_menu) {
                    let max = items.len().saturating_sub(1);
                    state.ui_state.menu_state.selected_item =
                        (state.ui_state.menu_state.selected_item + 1).min(max);
                }
                true
            }
            KeyCode::Esc => {
                state.ui_state.menu_state.open = false;
                state.ui_state.focus = PaneFocus::Preview;
                true
            }
            _ => false
        },
        Event::Mouse(mouse) => handle_mouse_event(state, mouse),
        _ => false,
    }
}

pub fn is_point_in_menu_ui(state: &AppState, column: u16, row: u16) -> bool {
    if let Some(area) = state.ui_state.menu_area {
        if menu_index_at(area, column, row).is_some() {
            return true;
        }
    }

    if state.ui_state.menu_state.open {
        if let Some(popup) = dropdown_rect(state) {
            let in_x = column >= popup.x && column < popup.x.saturating_add(popup.width);
            let in_y = row >= popup.y && row < popup.y.saturating_add(popup.height);
            if in_x && in_y {
                return true;
            }
        }
    }

    false
}

fn handle_mouse_event(state: &mut AppState, mouse: &MouseEvent) -> bool {
    if mouse.kind != MouseEventKind::Down(MouseButton::Left) {
        return false;
    }

    if let Some(menu_area) = state.ui_state.menu_area {
        if let Some(index) = menu_index_at(menu_area, mouse.column, mouse.row) {
            let same_menu = state.ui_state.menu_state.selected_menu == index;
            let was_open = state.ui_state.menu_state.open;
            state.ui_state.menu_state.selected_menu = index;
            state.ui_state.menu_state.selected_item = 0;
            state.ui_state.menu_state.open = !(was_open && same_menu);
            state.ui_state.focus = PaneFocus::Menu;
            return true;
        }
    }

    if state.ui_state.menu_state.open {
        if let Some(index) = dropdown_item_at(state, mouse.column, mouse.row) {
            state.ui_state.menu_state.selected_item = index;
            apply_selected_action(state);
            return true;
        }
        state.ui_state.menu_state.open = false;
    }

    false
}

fn menu_index_at(area: Rect, column: u16, row: u16) -> Option<usize> {
    if row < area.y || row >= area.y.saturating_add(area.height) {
        return None;
    }

    top_menu_rects(area)
        .iter()
        .position(|rect| column >= rect.x && column < rect.x.saturating_add(rect.width))
}

fn dropdown_item_at(state: &AppState, column: u16, row: u16) -> Option<usize> {
    let popup = dropdown_rect(state)?;
    let in_x = column > popup.x && column < popup.x.saturating_add(popup.width).saturating_sub(1);
    let in_y = row > popup.y && row < popup.y.saturating_add(popup.height).saturating_sub(1);
    if !in_x || !in_y {
        return None;
    }

    let index = usize::from(row.saturating_sub(popup.y + 1));
    let items = current_menu_items(state.ui_state.menu_state.selected_menu)?;
    (index < items.len()).then_some(index)
}

fn dropdown_rect(state: &AppState) -> Option<Rect> {
    let area = state.ui_state.menu_area?;
    let menu_rect = *top_menu_rects(area)
        .get(state.ui_state.menu_state.selected_menu)?;
    let items = current_menu_items(state.ui_state.menu_state.selected_menu)?;
    Some(Rect::new(
        menu_rect.x,
        area.y.saturating_add(1),
        22,
        items.len() as u16 + 2,
    ))
}

fn top_menu_rects(area: Rect) -> Vec<Rect> {
    let mut x = area.x;
    let mut rects = Vec::with_capacity(TOP_MENUS.len());

    for name in TOP_MENUS {
        let width = (name.len() as u16).saturating_add(2);
        rects.push(Rect::new(x, area.y, width, area.height.max(1)));
        x = x.saturating_add(width + 1);
    }

    rects
}

struct MenuItemSpec {
    label: &'static str,
    enabled: bool,
    action: Option<MenuAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Quit,
    Save,
    Reset,
    Rotate,
    ExportJpeg,
    ExportPng,
    OpenSettings,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    Preview,
    Metadata,
}

fn current_menu_items(menu: usize) -> Option<Vec<MenuItemSpec>> {
    match menu {
        0 => Some(vec![
            MenuItemSpec { label: "Open File", enabled: false, action: None },
            MenuItemSpec { label: "Open Folder", enabled: false, action: None },
            MenuItemSpec { label: "Save        Ctrl+S", enabled: true, action: Some(MenuAction::Save) },
            MenuItemSpec { label: "Quit", enabled: true, action: Some(MenuAction::Quit) },
        ]),
        1 => Some(vec![
            MenuItemSpec { label: "Reset", enabled: true, action: Some(MenuAction::Reset) },
            MenuItemSpec { label: "Rotate (+90°)", enabled: true, action: Some(MenuAction::Rotate) },
        ]),
        2 => Some(vec![
            MenuItemSpec { label: "Zoom In", enabled: true, action: Some(MenuAction::ZoomIn) },
            MenuItemSpec { label: "Zoom Out", enabled: true, action: Some(MenuAction::ZoomOut) },
            MenuItemSpec { label: "Fit to Pane", enabled: true, action: Some(MenuAction::ZoomFit) },
            MenuItemSpec { label: "Preview", enabled: true, action: Some(MenuAction::Preview) },
            MenuItemSpec { label: "Metadata", enabled: true, action: Some(MenuAction::Metadata) },
        ]),
        3 => Some(vec![
            MenuItemSpec { label: "Export as JPG", enabled: true, action: Some(MenuAction::ExportJpeg) },
            MenuItemSpec { label: "Export as PNG", enabled: true, action: Some(MenuAction::ExportPng) },
        ]),
        4 => Some(vec![
            MenuItemSpec { label: "Image Protocol", enabled: true, action: Some(MenuAction::OpenSettings) },
        ]),
        _ => None,
    }
}

fn apply_selected_action(state: &mut AppState) {
    let Some(items) = current_menu_items(state.ui_state.menu_state.selected_menu) else {
        state.ui_state.menu_state.open = false;
        return;
    };

    let Some(item) = items.get(state.ui_state.menu_state.selected_item) else {
        return;
    };
    if !item.enabled {
        return;
    }

    match item.action {
        Some(MenuAction::Quit) => state.running = false,
        Some(MenuAction::Save) => {
            if state.selected_file.is_none() {
                state.ui_state.status_message = "Error: no file selected".to_string();
            } else {
                state.pending_command = Some(AppCommand::SaveParams);
            }
        }
        Some(MenuAction::Reset) => {
            state.pending_command = Some(AppCommand::ResetParams);
        }
        Some(MenuAction::Rotate) => {
            state.pending_command = Some(AppCommand::RotateClockwise);
        }
        Some(MenuAction::ZoomIn) => preview::zoom_in(state),
        Some(MenuAction::ZoomOut) => preview::zoom_out(state),
        Some(MenuAction::ZoomFit) => preview::zoom_fit(state),
        Some(MenuAction::Preview) => {
            state.ui_state.show_preview_modal = true;
            state.ui_state.show_metadata_modal = false;
            state.ui_state.show_export_modal = false;
            state.ui_state.show_settings_modal = false;
        }
        Some(MenuAction::Metadata) => {
            state.ui_state.show_metadata_modal = true;
            state.ui_state.show_preview_modal = false;
            state.ui_state.show_export_modal = false;
            state.ui_state.show_settings_modal = false;
        }
        Some(MenuAction::ExportJpeg) => {
            state.pending_command = Some(AppCommand::OpenExportModal(ExportFormat::Jpeg));
        }
        Some(MenuAction::ExportPng) => {
            state.pending_command = Some(AppCommand::OpenExportModal(ExportFormat::Png));
        }
        Some(MenuAction::OpenSettings) => {
            settings_modal::open(state);
        }
        None => {}
    }
    state.ui_state.menu_state.open = false;
}

fn list_state(selected: usize) -> ratatui::widgets::ListState {
    let mut state = ratatui::widgets::ListState::default();
    state.select(Some(selected));
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::AppState;
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseEvent};

    fn mouse_left_down(column: u16, row: u16) -> Event {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    }

    #[test]
    fn file_quit_action_stops_app() {
        let mut state = AppState::default();
        state.ui_state.focus = PaneFocus::Menu;
        state.ui_state.menu_state.open = true;
        state.ui_state.menu_state.selected_menu = 0;
        state.ui_state.menu_state.selected_item = 3;

        handle_event(
            &mut state,
            &Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        );

        assert!(!state.running);
        assert!(!state.ui_state.menu_state.open);
    }

    #[test]
    fn disabled_item_does_not_close_or_execute() {
        let mut state = AppState::default();
        state.ui_state.focus = PaneFocus::Menu;
        state.ui_state.menu_state.open = true;
        state.ui_state.menu_state.selected_menu = 0;
        state.ui_state.menu_state.selected_item = 0;

        handle_event(
            &mut state,
            &Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        );

        assert!(state.running);
        assert!(state.ui_state.menu_state.open);
    }

    #[test]
    fn mouse_click_opens_menu_without_menu_focus() {
        let mut state = AppState::default();
        state.ui_state.focus = PaneFocus::Filer;
        state.ui_state.menu_area = Some(Rect::new(0, 0, 40, 1));

        let handled = handle_event(&mut state, &mouse_left_down(2, 0));

        assert!(handled);
        assert_eq!(state.ui_state.focus, PaneFocus::Menu);
        assert!(state.ui_state.menu_state.open);
        assert_eq!(state.ui_state.menu_state.selected_menu, 0);
    }

    #[test]
    fn mouse_click_dropdown_item_executes_action() {
        let mut state = AppState::default();
        state.ui_state.focus = PaneFocus::Filer;
        state.ui_state.menu_area = Some(Rect::new(0, 0, 40, 1));
        state.ui_state.menu_state.open = true;
        state.ui_state.menu_state.selected_menu = 2;

        let handled = handle_event(&mut state, &mouse_left_down(16, 5));

        assert!(handled);
        assert!(state.ui_state.show_preview_modal);
        assert!(!state.ui_state.show_metadata_modal);
        assert!(!state.ui_state.menu_state.open);
    }

    #[test]
    fn settings_menu_opens_settings_modal() {
        let mut state = AppState::default();
        state.ui_state.focus = PaneFocus::Menu;
        state.ui_state.menu_state.open = true;
        state.ui_state.menu_state.selected_menu = 4;
        state.ui_state.menu_state.selected_item = 0;

        handle_event(
            &mut state,
            &Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        );

        assert!(state.ui_state.show_settings_modal);
        assert!(!state.ui_state.show_metadata_modal);
        assert!(!state.ui_state.show_preview_modal);
        assert!(!state.ui_state.menu_state.open);
    }

    #[test]
    fn rotate_menu_item_dispatches_rotate_command() {
        let mut state = AppState::default();
        state.ui_state.focus = PaneFocus::Menu;
        state.ui_state.menu_state.open = true;
        state.ui_state.menu_state.selected_menu = 1;
        state.ui_state.menu_state.selected_item = 1;

        handle_event(
            &mut state,
            &Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        );

        assert!(matches!(state.pending_command, Some(AppCommand::RotateClockwise)));
        assert!(!state.ui_state.menu_state.open);
    }
}
