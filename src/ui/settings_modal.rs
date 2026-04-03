use crate::app::{AppCommand, AppState, ImageProtocolSetting, protocol_label};
use crossterm::event::{
    Event, KeyCode, KeyEventKind, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::border,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsModalState {
    pub selected_protocol: ImageProtocolSetting,
}

impl Default for SettingsModalState {
    fn default() -> Self {
        Self {
            selected_protocol: ImageProtocolSetting::Auto,
        }
    }
}

pub fn open(state: &mut AppState) {
    state.settings_modal_state.selected_protocol = state.image_protocol;
    state.ui_state.show_settings_modal = true;
    state.ui_state.show_metadata_modal = false;
    state.ui_state.show_preview_modal = false;
    state.ui_state.show_export_modal = false;
    state.ui_state.menu_state.open = false;
}

pub fn render(frame: &mut Frame, state: &AppState, full_area: Rect) {
    frame.render_widget(
        Paragraph::new("").style(Style::default().bg(Color::DarkGray)),
        full_area,
    );

    let area = centered_modal_rect(full_area);
    frame.render_widget(Clear, area);

    let block = Block::default()
        .title(Span::styled(
            " Settings ",
            Style::default().add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_set(border::DOUBLE)
        .border_style(Style::default().fg(Color::Cyan));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines = Vec::with_capacity(ImageProtocolSetting::ALL.len() + 3);
    lines.push(Line::from(vec![
        Span::styled("Detected", Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(format!(": {}", protocol_label(state.detected_protocol))),
    ]));
    lines.push(Line::from(vec![
        Span::styled("Current", Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(format!(": {}", current_label(state))),
    ]));
    lines.push(Line::from(""));

    for option in ImageProtocolSetting::ALL {
        let selected = state.settings_modal_state.selected_protocol == option;
        let active = state.image_protocol == option;
        let style = if selected {
            Style::default().fg(Color::Black).bg(Color::Cyan)
        } else {
            Style::default()
        };
        let marker = if active { "*" } else { " " };
        let label = match option {
            ImageProtocolSetting::Auto => {
                format!("{} Auto ({})", marker, protocol_label(state.detected_protocol))
            }
            _ => format!("{} {}", marker, option.label()),
        };
        lines.push(Line::from(Span::styled(label, style)));
    }

    frame.render_widget(
        Paragraph::new(lines),
        Rect::new(inner.x, inner.y, inner.width, inner.height.saturating_sub(1)),
    );

    let hint = Rect::new(inner.x, inner.y + inner.height.saturating_sub(1), inner.width, 1);
    frame.render_widget(
        Paragraph::new("j/k or Up/Down: move  Enter: apply  Esc: close"),
        hint,
    );
}

pub fn handle_event(state: &mut AppState, event: &Event) {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
            KeyCode::Esc => {
                state.ui_state.show_settings_modal = false;
                state.settings_modal_state.selected_protocol = state.image_protocol;
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                move_selection(state, 1);
            }
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
                move_selection(state, -1);
            }
            KeyCode::Enter => {
                state.pending_command = Some(AppCommand::ApplyImageProtocol(
                    state.settings_modal_state.selected_protocol,
                ));
            }
            _ => {}
        },
        Event::Mouse(mouse) => handle_mouse_event(state, mouse),
        _ => {}
    }
}

fn handle_mouse_event(state: &mut AppState, mouse: &MouseEvent) {
    if mouse.kind != MouseEventKind::Down(MouseButton::Left) {
        return;
    }

    let Some(full_area) = state.ui_state.frame_area else {
        return;
    };

    let area = centered_modal_rect(full_area);
    if !rect_contains(area, mouse.column, mouse.row) {
        state.ui_state.show_settings_modal = false;
        state.settings_modal_state.selected_protocol = state.image_protocol;
        return;
    }

    let inner = Rect::new(
        area.x.saturating_add(1),
        area.y.saturating_add(1),
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    );
    let options_start_y = inner.y.saturating_add(3);
    let row_index = mouse.row.saturating_sub(options_start_y) as usize;

    if row_index < ImageProtocolSetting::ALL.len() {
        state.settings_modal_state.selected_protocol = ImageProtocolSetting::ALL[row_index];
        state.pending_command = Some(AppCommand::ApplyImageProtocol(
            state.settings_modal_state.selected_protocol,
        ));
    }
}

fn rect_contains(rect: Rect, column: u16, row: u16) -> bool {
    let in_x = column >= rect.x && column < rect.x.saturating_add(rect.width);
    let in_y = row >= rect.y && row < rect.y.saturating_add(rect.height);
    in_x && in_y
}

fn move_selection(state: &mut AppState, delta: isize) {
    let current = state.settings_modal_state.selected_protocol.index() as isize;
    let len = ImageProtocolSetting::ALL.len() as isize;
    let next = (current + delta).rem_euclid(len) as usize;
    state.settings_modal_state.selected_protocol = ImageProtocolSetting::ALL[next];
}

fn current_label(state: &AppState) -> String {
    match state.image_protocol {
        ImageProtocolSetting::Auto => format!("Auto ({})", protocol_label(state.detected_protocol)),
        _ => state.image_protocol.label().to_string(),
    }
}

fn centered_modal_rect(area: Rect) -> Rect {
    let width = (area.width * 50 / 100).clamp(36, 60);
    let height = 12u16;

    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length((area.height.saturating_sub(height)) / 2),
            Constraint::Length(height),
            Constraint::Min(0),
        ])
        .split(area);
    let h = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length((area.width.saturating_sub(width)) / 2),
            Constraint::Length(width),
            Constraint::Min(0),
        ])
        .split(v[1]);
    h[1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{Event, KeyEvent, KeyModifiers, MouseButton, MouseEvent};

    fn mouse_left_down(column: u16, row: u16) -> Event {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    }

    #[test]
    fn open_syncs_modal_selection_with_current_protocol() {
        let mut state = AppState::default();
        state.image_protocol = ImageProtocolSetting::Kitty;

        open(&mut state);

        assert!(state.ui_state.show_settings_modal);
        assert_eq!(state.settings_modal_state.selected_protocol, ImageProtocolSetting::Kitty);
    }

    #[test]
    fn enter_queues_protocol_apply_command() {
        let mut state = AppState::default();
        state.settings_modal_state.selected_protocol = ImageProtocolSetting::Sixel;

        handle_event(
            &mut state,
            &Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        );

        assert!(matches!(
            state.pending_command,
            Some(AppCommand::ApplyImageProtocol(ImageProtocolSetting::Sixel))
        ));
    }

    #[test]
    fn escape_closes_modal_without_applying_selection() {
        let mut state = AppState::default();
        state.ui_state.show_settings_modal = true;
        state.image_protocol = ImageProtocolSetting::Halfblocks;
        state.settings_modal_state.selected_protocol = ImageProtocolSetting::Kitty;

        handle_event(
            &mut state,
            &Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        );

        assert!(!state.ui_state.show_settings_modal);
        assert_eq!(
            state.settings_modal_state.selected_protocol,
            ImageProtocolSetting::Halfblocks
        );
    }

    #[test]
    fn mouse_click_on_option_applies_protocol() {
        let mut state = AppState::default();
        state.ui_state.show_settings_modal = true;
        state.ui_state.frame_area = Some(Rect::new(0, 0, 120, 40));

        // Third option row: Sixel
        handle_event(&mut state, &mouse_left_down(35, 20));

        assert!(matches!(
            state.pending_command,
            Some(AppCommand::ApplyImageProtocol(ImageProtocolSetting::Sixel))
        ));
    }
}