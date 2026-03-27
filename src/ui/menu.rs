use crate::app::{AppCommand, AppState, PaneFocus};
use crate::develop::ExportFormat;
use crate::ui::preview;
use crossterm::event::{Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};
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

const TOP_MENUS: [&str; 4] = ["File", "Edit", "View", "Export"];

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

    let popup = Rect::new(
        full_area.x.saturating_add((state.ui_state.menu_state.selected_menu as u16) * 8),
        full_area.y.saturating_add(1),
        22,
        items.len() as u16 + 2,
    );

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

pub fn handle_event(state: &mut AppState, event: &Event) {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
            KeyCode::Left | KeyCode::Char('h') => {
                state.ui_state.menu_state.selected_menu =
                    state.ui_state.menu_state.selected_menu.saturating_sub(1);
                state.ui_state.menu_state.selected_item = 0;
            }
            KeyCode::Right | KeyCode::Char('l') => {
                state.ui_state.menu_state.selected_menu =
                    (state.ui_state.menu_state.selected_menu + 1).min(TOP_MENUS.len() - 1);
                state.ui_state.menu_state.selected_item = 0;
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if state.ui_state.menu_state.open {
                    apply_selected_action(state);
                } else {
                    state.ui_state.menu_state.open = true;
                }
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
            }
            KeyCode::Up | KeyCode::Char('k') => {
                state.ui_state.menu_state.selected_item =
                    state.ui_state.menu_state.selected_item.saturating_sub(1);
            }
            KeyCode::Char('j') => {
                if let Some(items) = current_menu_items(state.ui_state.menu_state.selected_menu) {
                    let max = items.len().saturating_sub(1);
                    state.ui_state.menu_state.selected_item =
                        (state.ui_state.menu_state.selected_item + 1).min(max);
                }
            }
            KeyCode::Esc => {
                state.ui_state.menu_state.open = false;
                state.ui_state.focus = PaneFocus::Preview;
            }
            _ => {}
        },
        Event::Mouse(mouse) => {
            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
                if mouse.row == 0 {
                    let col = mouse.column as usize;
                    let idx = (col / 8).min(TOP_MENUS.len() - 1);
                    state.ui_state.menu_state.selected_menu = idx;
                    state.ui_state.menu_state.selected_item = 0;
                    state.ui_state.menu_state.open = !state.ui_state.menu_state.open;
                    state.ui_state.focus = PaneFocus::Menu;
                } else {
                    state.ui_state.menu_state.open = false;
                }
            }
        }
        _ => {}
    }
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
    ExportJpeg,
    ExportPng,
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
            MenuItemSpec { label: "Rotate (+90°)", enabled: false, action: None },
            MenuItemSpec { label: "Import Params", enabled: false, action: None },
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
        Some(MenuAction::ZoomIn) => preview::zoom_in(state),
        Some(MenuAction::ZoomOut) => preview::zoom_out(state),
        Some(MenuAction::ZoomFit) => preview::zoom_fit(state),
        Some(MenuAction::Preview) => {
            state.ui_state.show_preview_modal = true;
            state.ui_state.show_metadata_modal = false;
        }
        Some(MenuAction::Metadata) => {
            state.ui_state.show_metadata_modal = true;
            state.ui_state.show_preview_modal = false;
        }
        Some(MenuAction::ExportJpeg) => {
            state.pending_command = Some(AppCommand::OpenExportModal(ExportFormat::Jpeg));
        }
        Some(MenuAction::ExportPng) => {
            state.pending_command = Some(AppCommand::OpenExportModal(ExportFormat::Png));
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
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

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
}
