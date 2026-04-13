use crate::app::{AppState, ControlTab, PaneFocus};
use crate::develop::params::{
    DevelopParams, EXPOSURE_RANGE, HIGHLIGHT_RECOVERY_RANGE, NOISE_REDUCTION_RANGE,
    WHITE_BALANCE_RANGE, TONE_CURVE_RANGE, SATURATION_CURVE_RANGE, ToneCurve, SaturationCurve,
};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    symbols::border,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

// ─── State ──────────────────────────────────────────────────────────────────

/// Param items addressable by `selected_param_index` (0-8).
const PARAM_COUNT: usize = 9;

const TONE_CURVE_PARAM_INDEX: usize = 7;
const SATURATION_CURVE_PARAM_INDEX: usize = 8;
const TONE_CURVE_POINT_COUNT: usize = 5;

fn tone_curve_block_height() -> u16 {
    // label row + slider row per point, plus top/bottom border
    (TONE_CURVE_POINT_COUNT as u16 * 2) + 2
}

fn saturation_curve_block_height() -> u16 {
    // Same as tone curve: label row + slider row per point, plus top/bottom border
    (TONE_CURVE_POINT_COUNT as u16 * 2) + 2
}

pub struct ControlPanelState {
    /// Index of the currently edited param (0=Exposure … 7=Tone Curve, 8=Saturation Curve).
    pub selected_param_index: usize,
    /// YAML editor text, stored as lines.
    pub yaml_lines: Vec<String>,
    pub yaml_cursor_row: usize,
    pub yaml_cursor_col: usize,
    /// True when the YAML buffer has unsaved edits not seen by Params tab.
    pub yaml_dirty: bool,
    pub last_yaml_error: Option<String>,
    /// Selected tone curve point index (0..4).
    pub selected_tone_curve_point_index: usize,
    /// Selected saturation curve point index (0..4).
    pub selected_saturation_curve_point_index: usize,
}

impl ControlPanelState {
    pub fn new(params: &DevelopParams) -> Self {
        let lines = params_to_yaml_lines(params);
        Self {
            selected_param_index: 0,
            yaml_lines: lines,
            yaml_cursor_row: 0,
            yaml_cursor_col: 0,
            yaml_dirty: false,
            last_yaml_error: None,
            selected_tone_curve_point_index: 2,
            selected_saturation_curve_point_index: 2,
        }
    }

    /// Regenerate the YAML buffer from params (called when Params tab changes a value).
    pub fn sync_yaml_from_params(&mut self, params: &DevelopParams) {
        self.yaml_lines = params_to_yaml_lines(params);
        self.yaml_dirty = false;
        self.last_yaml_error = None;
    }

    fn yaml_as_string(&self) -> String {
        self.yaml_lines.join("\n")
    }
}

fn params_to_yaml_lines(params: &DevelopParams) -> Vec<String> {
    params
        .to_yaml()
        .unwrap_or_default()
        .lines()
        .map(|l| l.to_string())
        .collect()
}

// ─── Action ─────────────────────────────────────────────────────────────────

pub enum ControlPanelAction {
    RequestDevelop(DevelopParams),
}

// ─── Render ─────────────────────────────────────────────────────────────────

pub fn render(frame: &mut Frame, state: &AppState, area: Rect) {
    let border_color = if state.ui_state.focus == PaneFocus::ControlPanel {
        Color::Cyan
    } else {
        Color::Reset
    };

    let outer = Block::default()
        .borders(Borders::ALL)
        .border_set(border::THICK)
        .border_style(Style::default().fg(border_color));

    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    if inner.height == 0 || inner.width == 0 {
        return;
    }

    // ── Tab header ──────────────────────────────────────────────────────────
    let tab_style = |active: bool| {
        if active {
            Style::default().add_modifier(Modifier::BOLD).fg(Color::White)
        } else {
            Style::default().fg(Color::DarkGray)
        }
    };
    let params_active = state.ui_state.control_tab == ControlTab::Params;
    let tab_line = Line::from(vec![
        Span::styled(" [Params] ", tab_style(params_active)),
        Span::raw(" │ "),
        Span::styled(" YAML ", tab_style(!params_active)),
    ]);
    frame.render_widget(
        Paragraph::new(tab_line),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );

    if inner.height < 2 {
        return;
    }

    let content = Rect::new(inner.x, inner.y + 1, inner.width, inner.height - 1);
    match state.ui_state.control_tab {
        ControlTab::Params => render_params_tab(frame, state, content),
        ControlTab::Yaml => render_yaml_tab(frame, state, content),
    }
}

// ── Params tab ──────────────────────────────────────────────────────────────

fn render_params_tab(frame: &mut Frame, state: &AppState, area: Rect) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let p = &state.params;
    let cp = &state.control_panel_state;
    let focused = state.ui_state.focus == PaneFocus::ControlPanel
        && state.ui_state.control_tab == ControlTab::Params;

    let mut y = area.y;
    let x = area.x;
    let w = area.width;

    macro_rules! remaining {
        () => {
            area.height.saturating_sub(y.saturating_sub(area.y))
        };
    }

    // ── Exposure (index 0) ─────────────────────────────────────────────────
    if remaining!() >= 3 {
        let sel = focused && cp.selected_param_index == 0;
        let title = format!("Exposure  {:+.2} EV", p.exposure);
        let ratio = ((p.exposure - EXPOSURE_RANGE.min) / (EXPOSURE_RANGE.max - EXPOSURE_RANGE.min))
            .clamp(0.0, 1.0);
        render_param_block(frame, Rect::new(x, y, w, 3), &title, ratio, sel);
        y += 3;
    }

    // ── Highlight Recovery (index 1) ───────────────────────────────────────
    if remaining!() >= 3 {
        let sel = focused && cp.selected_param_index == 1;
        let title = format!("Highlight Recovery  {}", p.highlight_recovery);
        let ratio = (p.highlight_recovery as f64 / HIGHLIGHT_RECOVERY_RANGE.max as f64)
            .clamp(0.0, 1.0);
        render_param_block(frame, Rect::new(x, y, w, 3), &title, ratio, sel);
        y += 3;
    }

    // ── White Balance (indices 2-5) ────────────────────────────────────────
    let wb_items = [
        ("R ", p.white_balance.r as f64, 2),
        ("G1", p.white_balance.g1 as f64, 3),
        ("B ", p.white_balance.b as f64, 4),
        ("G2", p.white_balance.g2 as f64, 5),
    ];
    let wb_inner_rows = wb_items.len() as u16 * 2; // label+value row + slider row per channel
    let wb_height = wb_inner_rows + 2; // add top+bottom border
    if remaining!() >= wb_height {
        let wb_block = Block::default()
            .title(Span::styled(
                " White Balance ",
                if focused
                    && cp.selected_param_index >= 2
                    && cp.selected_param_index <= 5
                {
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::White)
                },
            ))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if focused
                && cp.selected_param_index >= 2
                && cp.selected_param_index <= 5
            {
                Color::Cyan
            } else {
                Color::DarkGray
            }));
        let wb_area = Rect::new(x, y, w, wb_height);
        let wb_inner = wb_block.inner(wb_area);
        frame.render_widget(wb_block, wb_area);

        let mut wy = wb_inner.y;
        for (label, val, idx) in &wb_items {
            if wy + 2 > wb_inner.y + wb_inner.height {
                break;
            }
            let sel = focused && cp.selected_param_index == *idx;
            // Label + value line
            let label_line = Line::from(vec![
                Span::styled(
                    format!(" {} {:5.2} ", label, val),
                    if sel {
                        Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::White)
                    },
                ),
            ]);
            frame.render_widget(
                Paragraph::new(label_line),
                Rect::new(wb_inner.x, wy, wb_inner.width, 1),
            );
            wy += 1;
            // Slider
            let ratio = ((val - WHITE_BALANCE_RANGE.min as f64)
                / (WHITE_BALANCE_RANGE.max as f64 - WHITE_BALANCE_RANGE.min as f64))
                .clamp(0.0, 1.0);
            let slider_str = build_slider(ratio, wb_inner.width.saturating_sub(2) as usize);
            let slider_line = Line::from(Span::styled(
                format!(" {} ", slider_str),
                if sel {
                    Style::default().fg(Color::Yellow)
                } else {
                    Style::default().fg(Color::DarkGray)
                },
            ));
            frame.render_widget(
                Paragraph::new(slider_line),
                Rect::new(wb_inner.x, wy, wb_inner.width, 1),
            );
            wy += 1;
        }
        y += wb_height;
    }

    // ── Noise Reduction (index 6) ──────────────────────────────────────────
    if remaining!() >= 3 {
        let sel = focused && cp.selected_param_index == 6;
        let title = format!("Noise Reduction  {}", p.noise_reduction);
        let ratio = (p.noise_reduction as f64 / NOISE_REDUCTION_RANGE.max as f64).clamp(0.0, 1.0);
        render_param_block(frame, Rect::new(x, y, w, 3), &title, ratio, sel);
        y += 3;
    }

    // ── Tone Curve (index 7) ───────────────────────────────────────────────
    let tone_h = tone_curve_block_height();
    if remaining!() >= tone_h {
        let selected = focused && cp.selected_param_index == TONE_CURVE_PARAM_INDEX;
        render_tone_curve_block(
            frame,
            Rect::new(x, y, w, tone_h),
            &p.tone_curve,
            cp.selected_tone_curve_point_index,
            selected,
        );
        y += tone_h;
    }

    // ── Saturation Curve (index 8) ────────────────────────────────────────
    let sat_h = saturation_curve_block_height();
    if remaining!() >= sat_h {
        let selected = focused && cp.selected_param_index == SATURATION_CURVE_PARAM_INDEX;
        render_saturation_curve_block(
            frame,
            Rect::new(x, y, w, sat_h),
            &p.saturation_curve,
            cp.selected_saturation_curve_point_index,
            selected,
        );
    }
}

fn render_param_block(frame: &mut Frame, area: Rect, title: &str, ratio: f64, selected: bool) {
    let border_style = if selected {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let title_style = if selected {
        Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::White)
    };
    let block = Block::default()
        .title(Span::styled(format!(" {} ", title), title_style))
        .borders(Borders::ALL)
        .border_style(border_style);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height == 0 {
        return;
    }
    let slider_str = build_slider(ratio, inner.width.saturating_sub(2) as usize);
    let slider_line = Line::from(Span::styled(
        format!(" {} ", slider_str),
        if selected {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(Color::DarkGray)
        },
    ));
    frame.render_widget(Paragraph::new(slider_line), inner);
}

fn render_tone_curve_block(
    frame: &mut Frame,
    area: Rect,
    curve: &ToneCurve,
    selected_point: usize,
    selected: bool,
) {
    let border_style = if selected {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let title_style = if selected {
        Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::White)
    };
    let state_label = if curve.enabled { "ON" } else { "OFF" };
    let block = Block::default()
        .title(Span::styled(format!(" Tone Curve [{}] ", state_label), title_style))
        .borders(Borders::ALL)
        .border_style(border_style);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 2 || inner.width < 5 {
        return;
    }

    let mut wy = inner.y;
    for idx in 0..TONE_CURVE_POINT_COUNT {
        if wy + 2 > inner.y + inner.height {
            break;
        }
        let x_label = ToneCurve::FIXED_X[idx];
        let y_val = curve.points[idx].clamp(0.0, 1.0);
        let sel = idx == selected_point;

        let label_line = Line::from(vec![
            Span::styled(
                format!(" P{} x={:.2} y={:.2} ", idx + 1, x_label, y_val),
                if sel {
                    Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::White)
                },
            ),
            Span::styled(
                if idx == 0 { "  (↑↓:point ←→:value)" } else { "" },
                Style::default().fg(Color::DarkGray),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(label_line),
            Rect::new(inner.x, wy, inner.width, 1),
        );
        wy += 1;

        let slider_str = build_slider(y_val as f64, inner.width.saturating_sub(2) as usize);
        let slider_line = Line::from(Span::styled(
            format!(" {} ", slider_str),
            if sel {
                Style::default().fg(Color::Yellow)
            } else if selected {
                Style::default().fg(Color::White)
            } else {
                Style::default().fg(Color::DarkGray)
            },
        ));
        frame.render_widget(
            Paragraph::new(slider_line),
            Rect::new(inner.x, wy, inner.width, 1),
        );
        wy += 1;
    }
}

fn render_saturation_curve_block(
    frame: &mut Frame,
    area: Rect,
    curve: &SaturationCurve,
    selected_point: usize,
    selected: bool,
) {
    let border_style = if selected {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let title_style = if selected {
        Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::White)
    };
    let state_label = if curve.enabled { "ON" } else { "OFF" };
    let block = Block::default()
        .title(Span::styled(
            format!(" Saturation Curve [{}] ", state_label),
            title_style,
        ))
        .borders(Borders::ALL)
        .border_style(border_style);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 2 || inner.width < 5 {
        return;
    }

    let mut wy = inner.y;
    for idx in 0..TONE_CURVE_POINT_COUNT {
        if wy + 2 > inner.y + inner.height {
            break;
        }
        let x_label = SaturationCurve::FIXED_X[idx];
        let y_val = curve.points[idx].clamp(0.0, 2.0);
        let sel = idx == selected_point;

        let label_line = Line::from(vec![
            Span::styled(
                format!(" P{} x={:.2} y={:.2} ", idx + 1, x_label, y_val),
                if sel {
                    Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::White)
                },
            ),
            Span::styled(
                if idx == 0 { "  (↑↓:point ←→:value)" } else { "" },
                Style::default().fg(Color::DarkGray),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(label_line),
            Rect::new(inner.x, wy, inner.width, 1),
        );
        wy += 1;

        let slider_str = build_slider(y_val as f64 / 2.0, inner.width.saturating_sub(2) as usize);
        let slider_line = Line::from(Span::styled(
            format!(" {} ", slider_str),
            if sel {
                Style::default().fg(Color::Yellow)
            } else if selected {
                Style::default().fg(Color::White)
            } else {
                Style::default().fg(Color::DarkGray)
            },
        ));
        frame.render_widget(
            Paragraph::new(slider_line),
            Rect::new(inner.x, wy, inner.width, 1),
        );
        wy += 1;
    }
}

fn tone_curve_block_area_from_content(content: Rect) -> Option<Rect> {
    let mut y = content.y;

    if content.height < 3 {
        return None;
    }
    y += 3;

    if content.height < y.saturating_sub(content.y) + 3 {
        return None;
    }
    y += 3;

    let wb_height = (4_u16 * 2) + 2;
    if content.height < y.saturating_sub(content.y) + wb_height {
        return None;
    }
    y += wb_height;

    if content.height < y.saturating_sub(content.y) + 3 {
        return None;
    }
    y += 3;

    let tone_h = tone_curve_block_height();
    if content.height < y.saturating_sub(content.y) + tone_h {
        return None;
    }

    Some(Rect::new(content.x, y, content.width, tone_h))
}

fn saturation_curve_block_area_from_content(content: Rect) -> Option<Rect> {
    let tone_area = tone_curve_block_area_from_content(content)?;
    let sat_y = tone_area.y + tone_area.height;
    let sat_h = saturation_curve_block_height();

    if content.height < sat_y.saturating_sub(content.y) + sat_h {
        return None;
    }

    Some(Rect::new(content.x, sat_y, content.width, sat_h))
}

/// Build a fixed-width slider string like `████░░░░` based on 0.0-1.0 ratio.
fn build_slider(ratio: f64, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let filled = (ratio * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    format!("{}{}", "█".repeat(filled), "░".repeat(empty))
}

// ── YAML tab ─────────────────────────────────────────────────────────────────

fn render_yaml_tab(frame: &mut Frame, state: &AppState, area: Rect) {
    let cp = &state.control_panel_state;
    if area.height == 0 || area.width == 0 {
        return;
    }

    // If there's an error, show it at the bottom.
    let (text_area, err_area) = if cp.last_yaml_error.is_some() && area.height > 2 {
        let ea = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
        let ta = Rect::new(area.x, area.y, area.width, area.height - 1);
        (ta, Some(ea))
    } else {
        (area, None)
    };

    // Render lines with cursor
    let cursor_row = cp.yaml_cursor_row;
    let cursor_col = cp.yaml_cursor_col;
    let focused = state.ui_state.focus == PaneFocus::ControlPanel
        && state.ui_state.control_tab == ControlTab::Yaml;

    let lines: Vec<Line> = cp
        .yaml_lines
        .iter()
        .enumerate()
        .take(text_area.height as usize)
        .map(|(row, line)| {
            if focused && row == cursor_row {
                // Insert a visual cursor character.
                let col = cursor_col.min(line.len());
                let before = &line[..col];
                let after = &line[col..];
                Line::from(vec![
                    Span::raw(before.to_string()),
                    Span::styled("│", Style::default().fg(Color::Cyan)),
                    Span::raw(after.to_string()),
                ])
            } else {
                Line::from(line.clone())
            }
        })
        .collect();

    frame.render_widget(Paragraph::new(lines), text_area);

    if let Some(ea) = err_area {
        let err_msg = cp
            .last_yaml_error
            .as_deref()
            .unwrap_or("");
        let err_line = Line::from(Span::styled(
            format!(" Error: {} ", err_msg),
            Style::default().fg(Color::Red),
        ));
        frame.render_widget(Paragraph::new(err_line), ea);
    }
}

// ─── Event handling ──────────────────────────────────────────────────────────

pub fn handle_event(
    state: &mut AppState,
    event: &Event,
) -> Option<ControlPanelAction> {
    match state.ui_state.control_tab {
        ControlTab::Params => handle_params_event(state, event),
        ControlTab::Yaml => {
            let Event::Key(key) = event else { return None };
            if key.kind != KeyEventKind::Press {
                return None;
            }
            handle_yaml_event(state, key)
        }
    }
}

fn handle_params_event(
    state: &mut AppState,
    event: &Event,
) -> Option<ControlPanelAction> {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            let shift = key.modifiers.contains(KeyModifiers::SHIFT);

            match key.code {
                // Navigate items
                KeyCode::Up | KeyCode::Char('k') => {
                    if state.control_panel_state.selected_param_index == TONE_CURVE_PARAM_INDEX {
                        let cp = &mut state.control_panel_state;
                        if cp.selected_tone_curve_point_index > 0 {
                            cp.selected_tone_curve_point_index -= 1;
                        }
                        return None;
                    }
                    if state.control_panel_state.selected_param_index == SATURATION_CURVE_PARAM_INDEX {
                        let cp = &mut state.control_panel_state;
                        if cp.selected_saturation_curve_point_index > 0 {
                            cp.selected_saturation_curve_point_index -= 1;
                        }
                        return None;
                    }
                    if state.control_panel_state.selected_param_index > 0 {
                        state.control_panel_state.selected_param_index -= 1;
                    }
                    None
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if state.control_panel_state.selected_param_index == TONE_CURVE_PARAM_INDEX {
                        let cp = &mut state.control_panel_state;
                        if cp.selected_tone_curve_point_index + 1 < TONE_CURVE_POINT_COUNT {
                            cp.selected_tone_curve_point_index += 1;
                        }
                        return None;
                    }
                    if state.control_panel_state.selected_param_index == SATURATION_CURVE_PARAM_INDEX {
                        let cp = &mut state.control_panel_state;
                        if cp.selected_saturation_curve_point_index + 1 < TONE_CURVE_POINT_COUNT {
                            cp.selected_saturation_curve_point_index += 1;
                        }
                        return None;
                    }
                    if state.control_panel_state.selected_param_index < PARAM_COUNT - 1 {
                        state.control_panel_state.selected_param_index += 1;
                    }
                    None
                }

                // Adjust value
                KeyCode::Right | KeyCode::Char('l') => {
                    let changed = adjust_param(
                        &mut state.params,
                        state.control_panel_state.selected_param_index,
                        state.control_panel_state.selected_tone_curve_point_index,
                        state.control_panel_state.selected_saturation_curve_point_index,
                        if shift { StepSize::Large } else { StepSize::Small },
                        Direction::Up,
                    );
                    if changed {
                        state.control_panel_state.sync_yaml_from_params(&state.params);
                        Some(ControlPanelAction::RequestDevelop(state.params.clone()))
                    } else {
                        None
                    }
                }
                KeyCode::Left | KeyCode::Char('h') => {
                    let changed = adjust_param(
                        &mut state.params,
                        state.control_panel_state.selected_param_index,
                        state.control_panel_state.selected_tone_curve_point_index,
                        state.control_panel_state.selected_saturation_curve_point_index,
                        if shift { StepSize::Large } else { StepSize::Small },
                        Direction::Down,
                    );
                    if changed {
                        state.control_panel_state.sync_yaml_from_params(&state.params);
                        Some(ControlPanelAction::RequestDevelop(state.params.clone()))
                    } else {
                        None
                    }
                }

                // Reset to default
                KeyCode::Char('0') => {
                    reset_param(
                        &mut state.params,
                        state.control_panel_state.selected_param_index,
                        state.control_panel_state.selected_tone_curve_point_index,
                        state.control_panel_state.selected_saturation_curve_point_index,
                    );
                    state.control_panel_state.sync_yaml_from_params(&state.params);
                    Some(ControlPanelAction::RequestDevelop(state.params.clone()))
                }

                _ => None,
            }
        }
        Event::Mouse(mouse) => {
            if !matches!(
                mouse.kind,
                MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Drag(MouseButton::Left)
            ) {
                return None;
            }

            if let Some((point_idx, ratio)) = tone_curve_hit_test(state, mouse.column, mouse.row) {
                state.control_panel_state.selected_param_index = TONE_CURVE_PARAM_INDEX;
                state.control_panel_state.selected_tone_curve_point_index = point_idx;
                let changed = set_tone_curve_point_from_ratio(&mut state.params, point_idx, ratio);
                if changed {
                    state.params.tone_curve.enabled = true;
                    state.control_panel_state.sync_yaml_from_params(&state.params);
                    return Some(ControlPanelAction::RequestDevelop(state.params.clone()));
                }
                return None;
            }

            if let Some((point_idx, ratio)) = saturation_curve_hit_test(state, mouse.column, mouse.row) {
                state.control_panel_state.selected_param_index = SATURATION_CURVE_PARAM_INDEX;
                state.control_panel_state.selected_saturation_curve_point_index = point_idx;
                let changed = set_saturation_curve_point_from_ratio(&mut state.params, point_idx, ratio);
                if changed {
                    state.params.saturation_curve.enabled = true;
                    state.control_panel_state.sync_yaml_from_params(&state.params);
                    return Some(ControlPanelAction::RequestDevelop(state.params.clone()));
                }
                return None;
            }

            let Some((idx, ratio)) = slider_hit_test(state, mouse.column, mouse.row) else {
                return None;
            };

            state.control_panel_state.selected_param_index = idx;
            let changed = set_param_from_ratio(&mut state.params, idx, ratio);
            if changed {
                state.control_panel_state.sync_yaml_from_params(&state.params);
                Some(ControlPanelAction::RequestDevelop(state.params.clone()))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn slider_hit_test(state: &AppState, column: u16, row: u16) -> Option<(usize, f64)> {
    let area = state.ui_state.control_panel_area?;
    if area.width < 3 || area.height < 3 {
        return None;
    }

    let outer_inner = Rect::new(
        area.x + 1,
        area.y + 1,
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    );
    if outer_inner.height < 2 {
        return None;
    }

    // Skip tab header line.
    let content = Rect::new(
        outer_inner.x,
        outer_inner.y + 1,
        outer_inner.width,
        outer_inner.height.saturating_sub(1),
    );
    if content.width < 3 || content.height == 0 {
        return None;
    }

    if column < content.x
        || column >= content.x + content.width
        || row < content.y
        || row >= content.y + content.height
    {
        return None;
    }

    let mut y = content.y;

    // Exposure slider row is block inner row (block y + 1).
    if content.height >= 3 {
        if row == y + 1 {
            let ratio = ratio_from_column(column, content.x + 1, content.width.saturating_sub(2));
            return Some((0, ratio));
        }
        y += 3;
    }

    if content.height >= y.saturating_sub(content.y) + 3 {
        if row == y + 1 {
            let ratio = ratio_from_column(column, content.x + 1, content.width.saturating_sub(2));
            return Some((1, ratio));
        }
        y += 3;
    }

    // White balance block height matches render path.
    let wb_height = (4_u16 * 2) + 2;
    if content.height >= y.saturating_sub(content.y) + wb_height {
        let wb_inner_x = content.x + 1;
        let wb_inner_width = content.width.saturating_sub(2);
        for ch in 0..4_u16 {
            let slider_row = y + 1 + ch * 2 + 1;
            if row == slider_row {
                let ratio = ratio_from_column(column, wb_inner_x, wb_inner_width);
                return Some(((2 + ch) as usize, ratio));
            }
        }
        y += wb_height;
    }

    if content.height >= y.saturating_sub(content.y) + 3 {
        if row == y + 1 {
            let ratio = ratio_from_column(column, content.x + 1, content.width.saturating_sub(2));
            return Some((6, ratio));
        }
    }

    None
}

fn tone_curve_hit_test(state: &AppState, column: u16, row: u16) -> Option<(usize, f64)> {
    let area = state.ui_state.control_panel_area?;
    if area.width < 3 || area.height < 3 {
        return None;
    }

    let outer_inner = Rect::new(
        area.x + 1,
        area.y + 1,
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    );
    if outer_inner.height < 2 {
        return None;
    }

    let content = Rect::new(
        outer_inner.x,
        outer_inner.y + 1,
        outer_inner.width,
        outer_inner.height.saturating_sub(1),
    );
    if content.width < 8 || content.height == 0 {
        return None;
    }

    let tone_area = tone_curve_block_area_from_content(content)?;
    if row < tone_area.y || row >= tone_area.y + tone_area.height || column < tone_area.x || column >= tone_area.x + tone_area.width {
        return None;
    }

    // Tone-curve sliders are rendered within block inner area.
    let inner_x = tone_area.x + 1;
    let inner_w = tone_area.width.saturating_sub(2);
    if inner_w < 10 {
        return None;
    }

    let inner_y = tone_area.y + 1;
    for idx in 0..TONE_CURVE_POINT_COUNT {
        let slider_row = inner_y + (idx as u16) * 2 + 1;
        if row == slider_row {
            let ratio = ratio_from_column(column, inner_x, inner_w);
            return Some((idx, ratio));
        }
    }

    None
}

fn saturation_curve_hit_test(state: &AppState, column: u16, row: u16) -> Option<(usize, f64)> {
    let area = state.ui_state.control_panel_area?;
    if area.width < 3 || area.height < 3 {
        return None;
    }

    let outer_inner = Rect::new(
        area.x + 1,
        area.y + 1,
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    );
    if outer_inner.height < 2 {
        return None;
    }

    let content = Rect::new(
        outer_inner.x,
        outer_inner.y + 1,
        outer_inner.width,
        outer_inner.height.saturating_sub(1),
    );
    if content.width < 8 || content.height == 0 {
        return None;
    }

    let sat_area = saturation_curve_block_area_from_content(content)?;
    if row < sat_area.y || row >= sat_area.y + sat_area.height || column < sat_area.x || column >= sat_area.x + sat_area.width {
        return None;
    }

    let inner_x = sat_area.x + 1;
    let inner_w = sat_area.width.saturating_sub(2);
    if inner_w < 10 {
        return None;
    }

    let inner_y = sat_area.y + 1;
    for idx in 0..TONE_CURVE_POINT_COUNT {
        let slider_row = inner_y + (idx as u16) * 2 + 1;
        if row == slider_row {
            let ratio = ratio_from_column(column, inner_x, inner_w);
            return Some((idx, ratio));
        }
    }

    None
}

fn ratio_from_column(column: u16, track_x: u16, track_width: u16) -> f64 {
    if track_width <= 1 {
        return 0.0;
    }
    let left = track_x;
    let right = track_x + track_width - 1;
    let c = column.clamp(left, right);
    let numerator = f64::from(c.saturating_sub(left));
    let denominator = f64::from(track_width - 1);
    (numerator / denominator).clamp(0.0, 1.0)
}

fn set_param_from_ratio(params: &mut DevelopParams, idx: usize, ratio: f64) -> bool {
    let r = ratio.clamp(0.0, 1.0);
    match idx {
        0 => {
            let old = params.exposure;
            let v = EXPOSURE_RANGE.min + r * (EXPOSURE_RANGE.max - EXPOSURE_RANGE.min);
            params.exposure = (v / EXPOSURE_RANGE.step).round() * EXPOSURE_RANGE.step;
            params.exposure = params.exposure.clamp(EXPOSURE_RANGE.min, EXPOSURE_RANGE.max);
            (params.exposure - old).abs() > 1e-9
        }
        1 => {
            let old = params.highlight_recovery;
            let span = (HIGHLIGHT_RECOVERY_RANGE.max - HIGHLIGHT_RECOVERY_RANGE.min) as f64;
            let v = HIGHLIGHT_RECOVERY_RANGE.min as f64 + r * span;
            params.highlight_recovery = v.round() as i32;
            params.highlight_recovery = params
                .highlight_recovery
                .clamp(HIGHLIGHT_RECOVERY_RANGE.min, HIGHLIGHT_RECOVERY_RANGE.max);
            params.highlight_recovery != old
        }
        2 | 3 | 4 | 5 => {
            let channel = wb_channel_mut(params, idx);
            let old = *channel;
            let min = WHITE_BALANCE_RANGE.min as f64;
            let max = WHITE_BALANCE_RANGE.max as f64;
            let step = WHITE_BALANCE_RANGE.step as f64;
            let v = min + r * (max - min);
            let quantized = (v / step).round() * step;
            *channel = quantized.clamp(min, max) as f32;
            (*channel - old).abs() > f32::EPSILON
        }
        6 => {
            let old = params.noise_reduction;
            let min = NOISE_REDUCTION_RANGE.min as f64;
            let max = NOISE_REDUCTION_RANGE.max as f64;
            let step = NOISE_REDUCTION_RANGE.step as f64;
            let v = min + r * (max - min);
            let quantized = (v / step).round() * step;
            params.noise_reduction = quantized.clamp(min, max).round() as u32;
            params.noise_reduction != old
        }
        SATURATION_CURVE_PARAM_INDEX => {
            set_saturation_curve_point_from_ratio(params, 2, r)
        }
        _ => false,
    }
}

fn set_tone_curve_point_from_ratio(params: &mut DevelopParams, point_idx: usize, ratio: f64) -> bool {
    if point_idx >= TONE_CURVE_POINT_COUNT {
        return false;
    }
    let old = params.tone_curve.points[point_idx];
    let r = ratio.clamp(TONE_CURVE_RANGE.min as f64, TONE_CURVE_RANGE.max as f64) as f32;
    let quantized = (r / TONE_CURVE_RANGE.step).round() * TONE_CURVE_RANGE.step;
    params.tone_curve.points[point_idx] = quantized.clamp(TONE_CURVE_RANGE.min, TONE_CURVE_RANGE.max);
    (params.tone_curve.points[point_idx] - old).abs() > f32::EPSILON
}

fn set_saturation_curve_point_from_ratio(params: &mut DevelopParams, point_idx: usize, ratio: f64) -> bool {
    if point_idx >= TONE_CURVE_POINT_COUNT {
        return false;
    }
    let old = params.saturation_curve.points[point_idx];
    let r = ratio.clamp(0.0, 1.0) as f32;
    let val = SATURATION_CURVE_RANGE.min + r * (SATURATION_CURVE_RANGE.max - SATURATION_CURVE_RANGE.min);
    let quantized = (val / SATURATION_CURVE_RANGE.step).round() * SATURATION_CURVE_RANGE.step;
    params.saturation_curve.points[point_idx] = quantized.clamp(SATURATION_CURVE_RANGE.min, SATURATION_CURVE_RANGE.max);
    (params.saturation_curve.points[point_idx] - old).abs() > f32::EPSILON
}

fn handle_yaml_event(
    state: &mut AppState,
    key: &crossterm::event::KeyEvent,
) -> Option<ControlPanelAction> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let cp = &mut state.control_panel_state;

    match key.code {
        // Apply: Ctrl+Enter
        KeyCode::Enter if ctrl => {
            let yaml = cp.yaml_as_string();
            match DevelopParams::from_yaml(&yaml) {
                Ok(mut new_params) => {
                    new_params.clamp_in_place();
                    cp.last_yaml_error = None;
                    cp.yaml_dirty = false;
                    state.params = new_params.clone();
                    return Some(ControlPanelAction::RequestDevelop(new_params));
                }
                Err(e) => {
                    cp.last_yaml_error = Some(e.to_string());
                    return None;
                }
            }
        }

        // Format: Alt+Enter — replace buffer with formatted params
        KeyCode::Enter if alt => {
            cp.sync_yaml_from_params(&state.params);
            return None;
        }

        // Normal enter: insert newline
        KeyCode::Enter => {
            let row = cp.yaml_cursor_row.min(cp.yaml_lines.len());
            let col = if row < cp.yaml_lines.len() {
                cp.yaml_cursor_col.min(cp.yaml_lines[row].len())
            } else {
                0
            };
            let rest = if row < cp.yaml_lines.len() {
                cp.yaml_lines[row].split_off(col)
            } else {
                String::new()
            };
            cp.yaml_lines.insert(row + 1, rest);
            cp.yaml_cursor_row = row + 1;
            cp.yaml_cursor_col = 0;
            cp.yaml_dirty = true;
        }

        // Backspace
        KeyCode::Backspace => {
            let row = cp.yaml_cursor_row.min(cp.yaml_lines.len().saturating_sub(1));
            let col = cp.yaml_cursor_col;
            if col > 0 {
                let line = &mut cp.yaml_lines[row];
                if col <= line.len() {
                    line.remove(col - 1);
                    cp.yaml_cursor_col -= 1;
                }
            } else if row > 0 {
                // Merge with previous line
                let cur = cp.yaml_lines.remove(row);
                let prev_len = cp.yaml_lines[row - 1].len();
                cp.yaml_lines[row - 1].push_str(&cur);
                cp.yaml_cursor_row -= 1;
                cp.yaml_cursor_col = prev_len;
            }
            cp.yaml_dirty = true;
        }

        // Delete
        KeyCode::Delete => {
            let row = cp.yaml_cursor_row.min(cp.yaml_lines.len().saturating_sub(1));
            let col = cp.yaml_cursor_col;
            let line_len = cp.yaml_lines.get(row).map(|l| l.len()).unwrap_or(0);
            if col < line_len {
                cp.yaml_lines[row].remove(col);
            } else if row + 1 < cp.yaml_lines.len() {
                let next = cp.yaml_lines.remove(row + 1);
                cp.yaml_lines[row].push_str(&next);
            }
            cp.yaml_dirty = true;
        }

        // Arrow keys
        KeyCode::Left => {
            let row = cp.yaml_cursor_row;
            if cp.yaml_cursor_col > 0 {
                cp.yaml_cursor_col -= 1;
            } else if row > 0 {
                cp.yaml_cursor_row -= 1;
                cp.yaml_cursor_col = cp.yaml_lines[row - 1].len();
            }
        }
        KeyCode::Right => {
            let row = cp.yaml_cursor_row.min(cp.yaml_lines.len().saturating_sub(1));
            let len = cp.yaml_lines.get(row).map(|l| l.len()).unwrap_or(0);
            if cp.yaml_cursor_col < len {
                cp.yaml_cursor_col += 1;
            } else if row + 1 < cp.yaml_lines.len() {
                cp.yaml_cursor_row += 1;
                cp.yaml_cursor_col = 0;
            }
        }
        KeyCode::Up => {
            if cp.yaml_cursor_row > 0 {
                cp.yaml_cursor_row -= 1;
                let len = cp.yaml_lines[cp.yaml_cursor_row].len();
                cp.yaml_cursor_col = cp.yaml_cursor_col.min(len);
            }
        }
        KeyCode::Down => {
            if cp.yaml_cursor_row + 1 < cp.yaml_lines.len() {
                cp.yaml_cursor_row += 1;
                let len = cp.yaml_lines[cp.yaml_cursor_row].len();
                cp.yaml_cursor_col = cp.yaml_cursor_col.min(len);
            }
        }
        KeyCode::Home => {
            cp.yaml_cursor_col = 0;
        }
        KeyCode::End => {
            let row = cp.yaml_cursor_row.min(cp.yaml_lines.len().saturating_sub(1));
            cp.yaml_cursor_col = cp.yaml_lines.get(row).map(|l| l.len()).unwrap_or(0);
        }

        // Character input
        KeyCode::Char(c) if !ctrl && !alt => {
            let row = cp.yaml_cursor_row;
            if row >= cp.yaml_lines.len() {
                cp.yaml_lines.push(String::new());
            }
            let col = cp.yaml_cursor_col.min(cp.yaml_lines[row].len());
            cp.yaml_lines[row].insert(col, c);
            cp.yaml_cursor_col = col + 1;
            cp.yaml_dirty = true;
        }

        _ => {}
    }

    None
}

// ─── Param adjustment helpers ────────────────────────────────────────────────

#[derive(Clone, Copy)]
enum StepSize { Small, Large }

#[derive(Clone, Copy)]
enum Direction { Up, Down }

fn adjust_param(
    params: &mut DevelopParams,
    idx: usize,
    tone_curve_point_idx: usize,
    saturation_curve_point_idx: usize,
    step: StepSize,
    dir: Direction,
) -> bool {
    let sign: f64 = match dir { Direction::Up => 1.0, Direction::Down => -1.0 };

    match idx {
        0 => { // Exposure
            let delta = match step { StepSize::Small => EXPOSURE_RANGE.step, StepSize::Large => EXPOSURE_RANGE.large_step };
            params.exposure = (params.exposure + sign * delta).clamp(EXPOSURE_RANGE.min, EXPOSURE_RANGE.max);
            true
        }
        1 => { // Highlight Recovery
            let delta = match step { StepSize::Small => HIGHLIGHT_RECOVERY_RANGE.step as f64, StepSize::Large => HIGHLIGHT_RECOVERY_RANGE.large_step as f64 };
            params.highlight_recovery = (params.highlight_recovery + (sign * delta) as i32)
                .clamp(HIGHLIGHT_RECOVERY_RANGE.min, HIGHLIGHT_RECOVERY_RANGE.max);
            true
        }
        2 | 3 | 4 | 5 => { // White Balance channels
            let delta = match step { StepSize::Small => WHITE_BALANCE_RANGE.step as f64, StepSize::Large => WHITE_BALANCE_RANGE.large_step as f64 };
            let v = wb_channel_mut(params, idx);
            *v = (*v as f64 + sign * delta).clamp(WHITE_BALANCE_RANGE.min as f64, WHITE_BALANCE_RANGE.max as f64) as f32;
            true
        }
        6 => { // Noise Reduction
            let delta = match step { StepSize::Small => NOISE_REDUCTION_RANGE.step as f64, StepSize::Large => NOISE_REDUCTION_RANGE.large_step as f64 };
            let current = params.noise_reduction as f64;
            let new_val = (current + sign * delta).clamp(NOISE_REDUCTION_RANGE.min as f64, NOISE_REDUCTION_RANGE.max as f64);
            params.noise_reduction = new_val.round() as u32;
            true
        }
        TONE_CURVE_PARAM_INDEX => {
            let point_idx = tone_curve_point_idx.min(TONE_CURVE_POINT_COUNT - 1);
            let delta = match step {
                StepSize::Small => TONE_CURVE_RANGE.step as f64,
                StepSize::Large => TONE_CURVE_RANGE.large_step as f64,
            };
            let old = params.tone_curve.points[point_idx];
            let v = (old as f64 + sign * delta).clamp(TONE_CURVE_RANGE.min as f64, TONE_CURVE_RANGE.max as f64) as f32;
            params.tone_curve.points[point_idx] = v;
            params.tone_curve.enabled = true;
            (params.tone_curve.points[point_idx] - old).abs() > f32::EPSILON
        }
        SATURATION_CURVE_PARAM_INDEX => {
            let point_idx = saturation_curve_point_idx.min(TONE_CURVE_POINT_COUNT - 1);
            let delta = match step {
                StepSize::Small => SATURATION_CURVE_RANGE.step as f64,
                StepSize::Large => SATURATION_CURVE_RANGE.large_step as f64,
            };
            let old = params.saturation_curve.points[point_idx];
            let v = (old as f64 + sign * delta)
                .clamp(SATURATION_CURVE_RANGE.min as f64, SATURATION_CURVE_RANGE.max as f64)
                as f32;
            params.saturation_curve.points[point_idx] = v;
            params.saturation_curve.enabled = true;
            (params.saturation_curve.points[point_idx] - old).abs() > f32::EPSILON
        }
        _ => false,
    }
}

fn reset_param(
    params: &mut DevelopParams,
    idx: usize,
    _tone_curve_point_idx: usize,
    _saturation_curve_point_idx: usize,
) {
    match idx {
        0 => params.exposure = EXPOSURE_RANGE.default,
        1 => params.highlight_recovery = HIGHLIGHT_RECOVERY_RANGE.default,
        2 | 3 | 4 | 5 => {
            *wb_channel_mut(params, idx) = WHITE_BALANCE_RANGE.default;
        }
        6 => params.noise_reduction = NOISE_REDUCTION_RANGE.default,
        TONE_CURVE_PARAM_INDEX => params.tone_curve = ToneCurve::linear(),
        SATURATION_CURVE_PARAM_INDEX => params.saturation_curve = SaturationCurve::neutral(),
        _ => {}
    }
}

fn wb_channel_mut(params: &mut DevelopParams, idx: usize) -> &mut f32 {
    match idx {
        2 => &mut params.white_balance.r,
        3 => &mut params.white_balance.g1,
        4 => &mut params.white_balance.b,
        _ => &mut params.white_balance.g2,
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::MouseEvent;

    fn make_state() -> AppState {
        AppState::default()
    }

    fn key_event(code: KeyCode) -> Event {
        Event::Key(crossterm::event::KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn key_event_shift(code: KeyCode) -> Event {
        Event::Key(crossterm::event::KeyEvent::new(code, KeyModifiers::SHIFT))
    }

    fn key_ctrl(code: KeyCode) -> Event {
        Event::Key(crossterm::event::KeyEvent::new(code, KeyModifiers::CONTROL))
    }

    fn mouse_left_down(column: u16, row: u16) -> Event {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    }

    #[test]
    fn navigate_down_and_up() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;

        handle_event(&mut state, &key_event(KeyCode::Down));
        assert_eq!(state.control_panel_state.selected_param_index, 1);
        handle_event(&mut state, &key_event(KeyCode::Up));
        assert_eq!(state.control_panel_state.selected_param_index, 0);
    }

    #[test]
    fn navigate_wraps_at_boundaries() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;

        // Up at 0 stays at 0
        handle_event(&mut state, &key_event(KeyCode::Up));
        assert_eq!(state.control_panel_state.selected_param_index, 0);

        // Down to last item
        for _ in 0..7 {
            handle_event(&mut state, &key_event(KeyCode::Down));
        }
        assert_eq!(state.control_panel_state.selected_param_index, 7);

        // Down at last stays at last
        handle_event(&mut state, &key_event(KeyCode::Down));
        assert_eq!(state.control_panel_state.selected_param_index, 7);
    }

    #[test]
    fn right_increases_exposure() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.control_panel_state.selected_param_index = 0;

        let action = handle_event(&mut state, &key_event(KeyCode::Right));
        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert!((state.params.exposure - EXPOSURE_RANGE.step).abs() < 1e-9);
    }

    #[test]
    fn shift_right_uses_large_step() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.control_panel_state.selected_param_index = 0;

        handle_event(&mut state, &key_event_shift(KeyCode::Right));
        assert!((state.params.exposure - EXPOSURE_RANGE.large_step).abs() < 1e-9);
    }

    #[test]
    fn zero_resets_exposure_to_default() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.params.exposure = 1.5;
        state.control_panel_state.selected_param_index = 0;

        handle_event(&mut state, &key_event(KeyCode::Char('0')));
        assert_eq!(state.params.exposure, EXPOSURE_RANGE.default);
    }

    #[test]
    fn yaml_ctrl_enter_applies_valid_yaml() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Yaml;

        let yaml = "exposure: 1.5\nhighlight_recovery: 3\nwhite_balance:\n  r: 2.0\n  g1: 1.0\n  b: 1.5\n  g2: 1.0\nnoise_reduction: 0\n";
        state.control_panel_state.yaml_lines = yaml.lines().map(|l| l.to_string()).collect();

        let action = handle_event(&mut state, &key_ctrl(KeyCode::Enter));
        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert!((state.params.exposure - 1.5).abs() < 1e-9);
        assert!(state.control_panel_state.last_yaml_error.is_none());
    }

    #[test]
    fn yaml_ctrl_enter_invalid_yaml_shows_error() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Yaml;

        state.control_panel_state.yaml_lines = vec!["exposure: [bad yaml".to_string()];
        let action = handle_event(&mut state, &key_ctrl(KeyCode::Enter));
        assert!(action.is_none());
        assert!(state.control_panel_state.last_yaml_error.is_some());
    }

    #[test]
    fn yaml_params_sync_on_change() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.control_panel_state.selected_param_index = 0;

        handle_event(&mut state, &key_event(KeyCode::Right));
        // YAML buffer should reflect the updated exposure
        let yaml_str = state.control_panel_state.yaml_as_string();
        assert!(yaml_str.contains("exposure:"));
    }

    #[test]
    fn mouse_click_on_exposure_slider_updates_value() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.ui_state.control_panel_area = Some(Rect::new(10, 2, 30, 25));

        // Exposure slider row: area.y + 1(outer inner) + 1(tab) + 1(block inner slider)
        let slider_row = 2 + 1 + 1 + 1;
        let slider_col = 10 + 1 + 12;
        let action = handle_event(&mut state, &mouse_left_down(slider_col, slider_row));

        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert_eq!(state.control_panel_state.selected_param_index, 0);
        assert!(state.params.exposure > EXPOSURE_RANGE.min);
    }

    #[test]
    fn tone_curve_right_adjusts_selected_point() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.control_panel_state.selected_param_index = TONE_CURVE_PARAM_INDEX;
        state.control_panel_state.selected_tone_curve_point_index = 2;
        state.params.tone_curve.enabled = true;

        let before = state.params.tone_curve.points[2];
        let action = handle_event(&mut state, &key_event(KeyCode::Right));
        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert!(state.params.tone_curve.points[2] > before);
    }

    #[test]
    fn tone_curve_up_changes_selected_point_index() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.control_panel_state.selected_param_index = TONE_CURVE_PARAM_INDEX;
        state.control_panel_state.selected_tone_curve_point_index = 2;

        handle_event(&mut state, &key_event(KeyCode::Up));
        assert_eq!(state.control_panel_state.selected_tone_curve_point_index, 1);
    }

    #[test]
    fn mouse_click_on_tone_curve_updates_point_and_selects_control() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.ui_state.control_panel_area = Some(Rect::new(10, 2, 30, 40));

        // Click in tone-curve P1 slider row and mid x.
        let tone_row = 2 + 1 + 1 + 3 + 3 + 10 + 3 + 2;
        let tone_col = 10 + 1 + 14;
        let action = handle_event(&mut state, &mouse_left_down(tone_col, tone_row));

        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert_eq!(state.control_panel_state.selected_param_index, TONE_CURVE_PARAM_INDEX);
        assert!(state.params.tone_curve.enabled);
    }
}
