use crate::app::AppState;
use color_eyre::eyre::Result;
use crossterm::event::{Event, KeyCode, KeyEventKind, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::border,
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Paragraph},
};
use std::{fs::File, io::BufReader, path::Path};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    pub entries: Vec<MetadataEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataEntry {
    pub group: String,
    pub tag: String,
    pub value: String,
}

pub fn extract_all_metadata(path: &Path) -> Result<Vec<MetadataEntry>> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let exif = exif::Reader::new().read_from_container(&mut reader)?;
    let mut entries = Vec::new();

    for field in exif.fields() {
        let group = format_ifd_group(field.ifd_num);
        let tag = field.tag.to_string();
        let value = field.display_value().with_unit(&exif).to_string();
        entries.push(MetadataEntry { group, tag, value });
    }

    entries.sort_by(|a, b| a.group.cmp(&b.group).then(a.tag.cmp(&b.tag)));
    Ok(entries)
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
            " Metadata ",
            Style::default().add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_set(border::DOUBLE)
        .border_style(Style::default().fg(Color::Cyan));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines: Vec<Line<'_>> = Vec::new();
    let mut match_count = 0usize;
    if let Some(metadata) = &state.metadata {
        let mut current_group = String::new();
        for entry in metadata.entries.iter() {
            if let Some(search) = &state.ui_state.metadata_search {
                let hay = format!("{} {} {}", entry.group, entry.tag, entry.value).to_ascii_lowercase();
                if !hay.contains(&search.to_ascii_lowercase()) {
                    continue;
                }
            }
            match_count += 1;

            if current_group != entry.group {
                current_group = entry.group.clone();
                lines.push(Line::from(Span::styled(
                    format!("── {} ──", current_group),
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                )));
            }
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{:<24}", entry.tag),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::raw(" "),
                Span::raw(entry.value.clone()),
            ]));
        }
    } else {
        lines.push(Line::from("No metadata loaded"));
    }

    let content_height = inner.height.saturating_sub(1) as usize;
    let max_scroll = lines.len().saturating_sub(content_height);
    let scroll = state.ui_state.metadata_scroll.min(max_scroll);
    let text = Text::from(lines);
    frame.render_widget(
        Paragraph::new(text).scroll((scroll as u16, 0)),
        Rect::new(inner.x, inner.y, inner.width, inner.height.saturating_sub(1)),
    );

    let indicator = format!("{}/{}", scroll.saturating_add(1), max_scroll.saturating_add(1));
    let footer_text = if let Some(search) = &state.ui_state.metadata_search {
        format!("/{}  {} matches  Esc to clear", search, match_count)
    } else {
        "Press / to search, Esc to close".to_string()
    };
    let hint = Rect::new(inner.x, inner.y + inner.height.saturating_sub(1), inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::raw(footer_text),
            Span::raw("  "),
            Span::styled(indicator, Style::default().fg(Color::Cyan)),
        ]))
        .alignment(Alignment::Left),
        hint,
    );
}

pub fn handle_event(state: &mut AppState, event: &Event) {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
            KeyCode::Esc | KeyCode::Char('m') | KeyCode::Char('q') => {
                if state.ui_state.metadata_search.is_some() {
                    state.ui_state.metadata_search = None;
                } else {
                    state.ui_state.show_metadata_modal = false;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => state.ui_state.metadata_scroll += 1,
            KeyCode::Up | KeyCode::Char('k') => {
                state.ui_state.metadata_scroll = state.ui_state.metadata_scroll.saturating_sub(1)
            }
            KeyCode::PageDown => state.ui_state.metadata_scroll += 10,
            KeyCode::PageUp => {
                state.ui_state.metadata_scroll = state.ui_state.metadata_scroll.saturating_sub(10)
            }
            KeyCode::Home | KeyCode::Char('g') => state.ui_state.metadata_scroll = 0,
            KeyCode::End | KeyCode::Char('G') => state.ui_state.metadata_scroll = usize::MAX,
            KeyCode::Char('/') => state.ui_state.metadata_search = Some(String::new()),
            KeyCode::Backspace => {
                if let Some(search) = state.ui_state.metadata_search.as_mut() {
                    search.pop();
                }
            }
            KeyCode::Char(c) => {
                if let Some(search) = state.ui_state.metadata_search.as_mut() {
                    search.push(c);
                }
            }
            _ => {}
        },
        Event::Mouse(mouse) => match mouse.kind {
            MouseEventKind::ScrollUp => {
                state.ui_state.metadata_scroll = state.ui_state.metadata_scroll.saturating_sub(1)
            }
            MouseEventKind::ScrollDown => state.ui_state.metadata_scroll += 1,
            _ => {}
        },
        _ => {}
    }
}

fn centered_modal_rect(area: Rect) -> Rect {
    let width = (area.width * 80 / 100).clamp(60, 120);
    let height = (area.height * 80 / 100).clamp(20, 40);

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

fn format_ifd_group(ifd: exif::In) -> String {
    match ifd {
        exif::In::PRIMARY => "IFD0".to_string(),
        exif::In::THUMBNAIL => "IFD1 (Thumbnail)".to_string(),
        _ => format!("{:?}", ifd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::AppState;
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn modal_size_is_within_bounds() {
        let area = Rect::new(0, 0, 200, 80);
        let modal = centered_modal_rect(area);
        assert!(modal.width <= 120);
        assert!(modal.height <= 40);
        assert!(modal.width >= 60);
        assert!(modal.height >= 20);
    }

    #[test]
    fn esc_closes_modal_when_not_searching() {
        let mut state = AppState::default();
        state.ui_state.show_metadata_modal = true;
        handle_event(
            &mut state,
            &Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        );
        assert!(!state.ui_state.show_metadata_modal);
    }
}
