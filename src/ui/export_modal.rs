use crate::app::{AppCommand, AppState};
use crate::develop::{ExportFormat, ExportParams};
use crossterm::event::{Event, KeyCode, KeyEventKind};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::border,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportModalState {
    pub params: ExportParams,
    pub selected_field: usize,
}

impl Default for ExportModalState {
    fn default() -> Self {
        Self {
            params: ExportParams::default(),
            selected_field: 0,
        }
    }
}

const FIELD_COUNT: usize = 8;

pub fn open_for_file(state: &mut AppState, format: ExportFormat) {
    let Some(path) = state.selected_file.clone() else {
        state.ui_state.status_message = "Error: no file selected".to_string();
        return;
    };

    state.export_modal_state.params = ExportParams::from_source_path(&path, format);
    state.export_modal_state.selected_field = 0;
    state.ui_state.show_export_modal = true;
    state.ui_state.menu_state.open = false;
    state.ui_state.show_metadata_modal = false;
    state.ui_state.show_preview_modal = false;
    state.ui_state.show_settings_modal = false;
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
            " Export Image ",
            Style::default().add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_set(border::DOUBLE)
        .border_style(Style::default().fg(Color::Cyan));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let params = &state.export_modal_state.params;
    let lines = vec![
        format_line(0, state, "Output Dir", params.output_dir.clone()),
        format_line(1, state, "File Name", params.file_name.clone()),
        format_line(2, state, "Format", params.format.label().to_string()),
        format_line(3, state, "JPG Quality", params.jpeg_quality.to_string()),
        format_line(4, state, "PNG Compression", params.png_compression.to_string()),
        format_line(
            5,
            state,
            "Overwrite If Exists",
            if params.overwrite_confirmed {
                "Yes".to_string()
            } else {
                "No".to_string()
            },
        ),
        format_line(6, state, "[ Enter ]", "Export".to_string()),
        format_line(7, state, "[ Esc ]", "Cancel".to_string()),
    ];

    frame.render_widget(
        Paragraph::new(lines),
        Rect::new(inner.x, inner.y, inner.width, inner.height.saturating_sub(1)),
    );

    let hint = Rect::new(inner.x, inner.y + inner.height.saturating_sub(1), inner.width, 1);
    frame.render_widget(
        Paragraph::new("Tab/jk: move  hl/LeftRight: adjust  Enter: export  Esc: close"),
        hint,
    );
}

pub fn handle_event(state: &mut AppState, event: &Event) {
    let Event::Key(key) = event else {
        return;
    };
    if key.kind != KeyEventKind::Press {
        return;
    }

    match key.code {
        KeyCode::Esc => {
            state.ui_state.show_export_modal = false;
        }
        KeyCode::Tab | KeyCode::Down | KeyCode::Char('j') => {
            state.export_modal_state.selected_field =
                (state.export_modal_state.selected_field + 1) % FIELD_COUNT;
        }
        KeyCode::BackTab | KeyCode::Up | KeyCode::Char('k') => {
            state.export_modal_state.selected_field =
                (state.export_modal_state.selected_field + FIELD_COUNT - 1) % FIELD_COUNT;
        }
        KeyCode::Left | KeyCode::Char('h') => adjust_selected(state, false),
        KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => adjust_selected(state, true),
        KeyCode::Backspace => {
            if state.export_modal_state.selected_field == 0 {
                state.export_modal_state.params.output_dir.pop();
            }
            if state.export_modal_state.selected_field == 1 {
                state.export_modal_state.params.file_name.pop();
            }
        }
        KeyCode::Enter => {
            if state.export_modal_state.selected_field == 7 {
                state.ui_state.show_export_modal = false;
                return;
            }
            state.pending_command = Some(AppCommand::ConfirmExport);
        }
        KeyCode::Char(c) => {
            if state.export_modal_state.selected_field == 0 {
                state.export_modal_state.params.output_dir.push(c);
            }
            if state.export_modal_state.selected_field == 1 {
                state.export_modal_state.params.file_name.push(c);
            }
        }
        _ => {}
    }
}

fn adjust_selected(state: &mut AppState, increase: bool) {
    let params = &mut state.export_modal_state.params;
    match state.export_modal_state.selected_field {
        2 => {
            params.format = if increase {
                params.format.next()
            } else {
                params.format.prev()
            }
        }
        3 => {
            if increase {
                params.jpeg_quality = params.jpeg_quality.saturating_add(1).min(100);
            } else {
                params.jpeg_quality = params.jpeg_quality.saturating_sub(1).max(1);
            }
        }
        4 => {
            if increase {
                params.png_compression = params.png_compression.saturating_add(1).min(9);
            } else {
                params.png_compression = params.png_compression.saturating_sub(1);
            }
        }
        5 => params.overwrite_confirmed = !params.overwrite_confirmed,
        _ => {}
    }
}

fn format_line(index: usize, state: &AppState, label: &str, value: String) -> Line<'static> {
    let selected = state.export_modal_state.selected_field == index;
    let style = if selected {
        Style::default().fg(Color::Black).bg(Color::Cyan)
    } else {
        Style::default()
    };

    Line::from(vec![
        Span::styled(format!("{:<22}", label), style),
        Span::raw(" "),
        Span::styled(value, style.add_modifier(Modifier::BOLD)),
    ])
}

fn centered_modal_rect(area: Rect) -> Rect {
    let width = (area.width * 70 / 100).clamp(60, 100);
    let height = 14u16;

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
