use crate::app::{AppState, ControlTab, PaneFocus};
use crate::develop::params::{
    DevelopParams, EXPOSURE_RANGE, HIGHLIGHT_RECOVERY_RANGE, NOISE_REDUCTION_RANGE,
    WHITE_BALANCE_RANGE, TONE_CURVE_RANGE, COLOR_CAST_CURVE_AMOUNT_RANGE,
    COLOR_CAST_CURVE_HUE_RANGE, COLOR_CAST_CURVE_SATURATION_RANGE, LENS_CORR_CENTER_RANGE,
    LENS_CORR_K_RANGE, ColorCastCurve, ToneCurve,
};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    symbols::border,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

// ─── State ──────────────────────────────────────────────────────────────────

/// Param items addressable by `selected_param_index` (0-14).
const PARAM_COUNT: usize = 15;

const LENS_CORR_K0_PARAM_INDEX: usize = 7;
const LENS_CORR_K1_PARAM_INDEX: usize = 8;
const LENS_CORR_K2_PARAM_INDEX: usize = 9;
const LENS_CORR_K3_PARAM_INDEX: usize = 10;
const LENS_CORR_CX_PARAM_INDEX: usize = 11;
const LENS_CORR_CY_PARAM_INDEX: usize = 12;
const TONE_CURVE_PARAM_INDEX: usize = 13;
const COLOR_CAST_CURVE_PARAM_INDEX: usize = 14;
const TONE_CURVE_POINT_COUNT: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColorCastField {
    Hue,
    Amount,
    Saturation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParamBlockKind {
    Exposure,
    HighlightRecovery,
    WhiteBalance,
    NoiseReduction,
    ToneCurve,
    ColorCastCurve,
    LensCorrection,
}

fn tone_curve_block_height() -> u16 {
    // label row + slider row per point, plus top/bottom border
    (TONE_CURVE_POINT_COUNT as u16 * 2) + 2
}

fn color_cast_curve_block_height() -> u16 {
    // label row + hue slider row + amount slider row + saturation slider row per point.
    (TONE_CURVE_POINT_COUNT as u16 * 4) + 2
}

fn lens_correction_block_height() -> u16 {
    // label row + slider row per channel for k0..k3,cx,cy + border
    (6_u16 * 2) + 2
}

pub struct ControlPanelState {
    /// Index of the currently edited param (0=Exposure … 7=Tone Curve, 8=Color Cast Curve).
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
    /// Selected color-cast curve point index (0..4).
    pub selected_color_cast_curve_point_index: usize,
    /// Selected field within the color-cast curve point (Hue / Amount / Saturation).
    pub selected_color_cast_curve_field: ColorCastField,
    /// Scroll offset in block units for Params tab.
    pub params_scroll_index: usize,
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
            selected_color_cast_curve_point_index: 2,
            selected_color_cast_curve_field: ColorCastField::Hue,
            params_scroll_index: 0,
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

fn block_specs() -> [(ParamBlockKind, u16); 7] {
    [
        (ParamBlockKind::Exposure, 3),
        (ParamBlockKind::HighlightRecovery, 3),
        (ParamBlockKind::WhiteBalance, (4_u16 * 2) + 2),
        (ParamBlockKind::NoiseReduction, 3),
        (ParamBlockKind::LensCorrection, lens_correction_block_height()),
        (ParamBlockKind::ToneCurve, tone_curve_block_height()),
        (ParamBlockKind::ColorCastCurve, color_cast_curve_block_height()),
    ]
}

fn param_index_to_block_kind(idx: usize) -> ParamBlockKind {
    match idx {
        0 => ParamBlockKind::Exposure,
        1 => ParamBlockKind::HighlightRecovery,
        2 | 3 | 4 | 5 => ParamBlockKind::WhiteBalance,
        6 => ParamBlockKind::NoiseReduction,
        LENS_CORR_K0_PARAM_INDEX..=LENS_CORR_CY_PARAM_INDEX => ParamBlockKind::LensCorrection,
        TONE_CURVE_PARAM_INDEX => ParamBlockKind::ToneCurve,
        COLOR_CAST_CURVE_PARAM_INDEX => ParamBlockKind::ColorCastCurve,
        _ => ParamBlockKind::ColorCastCurve,
    }
}

fn block_kind_to_scroll_index(kind: ParamBlockKind) -> usize {
    match kind {
        ParamBlockKind::Exposure => 0,
        ParamBlockKind::HighlightRecovery => 1,
        ParamBlockKind::WhiteBalance => 2,
        ParamBlockKind::NoiseReduction => 3,
        ParamBlockKind::LensCorrection => 4,
        ParamBlockKind::ToneCurve => 5,
        ParamBlockKind::ColorCastCurve => 6,
    }
}

fn max_params_scroll_index() -> usize {
    block_specs().len().saturating_sub(1)
}

fn params_content_area_from_panel(area: Rect) -> Option<Rect> {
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
    if content.width == 0 || content.height == 0 {
        return None;
    }
    Some(content)
}

fn layout_visible_param_blocks(content: Rect, scroll_index: usize) -> Vec<(ParamBlockKind, Rect)> {
    let mut out = Vec::new();
    let mut y = content.y;
    let bottom = content.y + content.height;

    for (kind, h) in block_specs().into_iter().skip(scroll_index) {
        if h == 0 || y >= bottom {
            break;
        }
        let available = bottom.saturating_sub(y);
        let actual_h = h.min(available);
        let rect = Rect::new(content.x, y, content.width, actual_h);
        out.push((kind, rect));
        y += actual_h;
    }

    out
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

    // Keep one column for the scrollbar so it never overlaps parameter controls.
    let (content_area, scrollbar_area) = if area.width >= 2 {
        (
            Rect::new(area.x, area.y, area.width - 1, area.height),
            Some(Rect::new(area.x + area.width - 1, area.y, 1, area.height)),
        )
    } else {
        (area, None)
    };

    let blocks = layout_visible_param_blocks(content_area, cp.params_scroll_index);
    for (kind, rect) in blocks {
        match kind {
            ParamBlockKind::Exposure => {
                let sel = focused && cp.selected_param_index == 0;
                let title = format!("Exposure  {:+.2} EV", p.exposure);
                let ratio = ((p.exposure - EXPOSURE_RANGE.min)
                    / (EXPOSURE_RANGE.max - EXPOSURE_RANGE.min))
                    .clamp(0.0, 1.0);
                render_param_block(frame, rect, &title, ratio, sel);
            }
            ParamBlockKind::HighlightRecovery => {
                let sel = focused && cp.selected_param_index == 1;
                let title = format!("Highlight Recovery  {}", p.highlight_recovery);
                let ratio = (p.highlight_recovery as f64 / HIGHLIGHT_RECOVERY_RANGE.max as f64)
                    .clamp(0.0, 1.0);
                render_param_block(frame, rect, &title, ratio, sel);
            }
            ParamBlockKind::WhiteBalance => {
                render_white_balance_block(frame, rect, p, cp, focused);
            }
            ParamBlockKind::NoiseReduction => {
                let sel = focused && cp.selected_param_index == 6;
                let title = format!("Noise Reduction  {}", p.noise_reduction);
                let ratio =
                    (p.noise_reduction as f64 / NOISE_REDUCTION_RANGE.max as f64).clamp(0.0, 1.0);
                render_param_block(frame, rect, &title, ratio, sel);
            }
            ParamBlockKind::ToneCurve => {
                let selected = focused && cp.selected_param_index == TONE_CURVE_PARAM_INDEX;
                render_tone_curve_block(
                    frame,
                    rect,
                    &p.tone_curve,
                    cp.selected_tone_curve_point_index,
                    selected,
                );
            }
            ParamBlockKind::ColorCastCurve => {
                let selected = focused && cp.selected_param_index == COLOR_CAST_CURVE_PARAM_INDEX;
                render_color_cast_curve_block(
                    frame,
                    rect,
                    &p.color_cast_curve,
                    cp.selected_color_cast_curve_point_index,
                    cp.selected_color_cast_curve_field,
                    selected,
                );
            }
            ParamBlockKind::LensCorrection => {
                let selected = focused
                    && (LENS_CORR_K0_PARAM_INDEX..=LENS_CORR_CY_PARAM_INDEX)
                        .contains(&cp.selected_param_index);
                render_lens_correction_block(frame, rect, p, cp, selected);
            }
        }
    }

    // ── Scrollbar ───────────────────────────────────────────────────────────
    if let Some(scrollbar_area) = scrollbar_area {
        let total_height: usize = block_specs().iter().map(|(_, h)| *h as usize).sum();
        let scroll_pos: usize = block_specs()
            .iter()
            .take(cp.params_scroll_index)
            .map(|(_, h)| *h as usize)
            .sum();
        let mut scrollbar_state = ScrollbarState::new(total_height)
            .position(scroll_pos)
            .viewport_content_length(content_area.height as usize);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None)
                .track_style(Style::default().fg(Color::DarkGray))
                .thumb_style(Style::default().fg(Color::Cyan)),
            scrollbar_area,
            &mut scrollbar_state,
        );
    }
}

fn render_white_balance_block(
    frame: &mut Frame,
    area: Rect,
    p: &DevelopParams,
    cp: &ControlPanelState,
    focused: bool,
) {
    let wb_items = [
        ("R ", p.white_balance.r as f64, 2),
        ("G1", p.white_balance.g1 as f64, 3),
        ("B ", p.white_balance.b as f64, 4),
        ("G2", p.white_balance.g2 as f64, 5),
    ];

    let wb_block = Block::default()
        .title(Span::styled(
            " White Balance ",
            if focused && cp.selected_param_index >= 2 && cp.selected_param_index <= 5 {
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            },
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(
            if focused && cp.selected_param_index >= 2 && cp.selected_param_index <= 5 {
                Color::Cyan
            } else {
                Color::DarkGray
            },
        ));
    let wb_inner = wb_block.inner(area);
    frame.render_widget(wb_block, area);

    let mut wy = wb_inner.y;
    for (label, val, idx) in &wb_items {
        if wy + 2 > wb_inner.y + wb_inner.height {
            break;
        }
        let sel = focused && cp.selected_param_index == *idx;
        let label_line = Line::from(vec![Span::styled(
            format!(" {} {:5.2} ", label, val),
            if sel {
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            },
        )]);
        frame.render_widget(
            Paragraph::new(label_line),
            Rect::new(wb_inner.x, wy, wb_inner.width, 1),
        );
        wy += 1;

        let ratio = ((val - WHITE_BALANCE_RANGE.min as f64)
            / (WHITE_BALANCE_RANGE.max as f64 - WHITE_BALANCE_RANGE.min as f64))
            .clamp(0.0, 1.0);
        let slider_str = build_slider(ratio, wb_inner.width.saturating_sub(2) as usize);
        let slider_line = Line::from(Span::styled(
            format!(" {} ", slider_str),
            if sel {
                Style::default().fg(Color::Cyan)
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
}

fn render_param_block(frame: &mut Frame, area: Rect, title: &str, ratio: f64, selected: bool) {
    let border_style = if selected {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let title_style = if selected {
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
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
            Style::default().fg(Color::Cyan)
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
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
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
        let sel = selected && idx == selected_point;

        let label_line = Line::from(vec![
            Span::styled(
                format!(" P{} x={:.2} y={:.2} ", idx + 1, x_label, y_val),
                if sel {
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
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
                Style::default().fg(Color::Cyan)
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

fn render_color_cast_curve_block(
    frame: &mut Frame,
    area: Rect,
    curve: &ColorCastCurve,
    selected_point: usize,
    selected_field: ColorCastField,
    selected: bool,
) {
    let border_style = if selected {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let title_style = if selected {
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::White)
    };
    let state_label = if curve.enabled { "ON" } else { "OFF" };
    let block = Block::default()
        .title(Span::styled(
            format!(" Color Cast Curve [{}] ", state_label),
            title_style,
        ))
        .borders(Borders::ALL)
        .border_style(border_style);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 4 || inner.width < 5 {
        return;
    }

    let mut wy = inner.y;
    for idx in 0..TONE_CURVE_POINT_COUNT {
        if wy + 4 > inner.y + inner.height {
            break;
        }
        let x_label = ColorCastCurve::FIXED_X[idx];
        let h_val = curve.hue_degrees[idx].clamp(0.0, 360.0);
        let a_val = curve.amount[idx].clamp(0.0, 1.0);
        let s_val = curve.saturation[idx].clamp(0.0, 1.0);
        let sel = selected && idx == selected_point;
        let preview_color = color_cast_preview_color(h_val, a_val, s_val);

        let label_line = Line::from(vec![
            Span::styled(
                format!(
                    " P{} x={:.2} h={:>6.1} a={:.2} s={:.2} ",
                    idx + 1,
                    x_label,
                    h_val,
                    a_val,
                    s_val,
                ),
                if sel {
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::White)
                },
            ),
            Span::styled(
                if idx == 0 { "  (↑↓:field/point  ←→:adjust)" } else { "" },
                Style::default().fg(Color::DarkGray),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(label_line),
            Rect::new(inner.x, wy, inner.width, 1),
        );
        wy += 1;

        let hue_line = build_hue_gradient_line(
            inner.width.saturating_sub(2) as usize,
            (h_val as f64 / 360.0).clamp(0.0, 1.0),
            sel && selected_field == ColorCastField::Hue,
        );
        frame.render_widget(
            Paragraph::new(hue_line),
            Rect::new(inner.x, wy, inner.width, 1),
        );
        wy += 1;

        let amount_slider = build_slider(
            (a_val as f64).clamp(0.0, 1.0),
            inner.width.saturating_sub(2) as usize,
        );
        let amount_line = Line::from(Span::styled(
            format!(" A {} ", amount_slider),
            if sel && selected_field == ColorCastField::Amount {
                Style::default().fg(preview_color).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(preview_color)
            },
        ));
        frame.render_widget(
            Paragraph::new(amount_line),
            Rect::new(inner.x, wy, inner.width, 1),
        );
        wy += 1;

        let saturation_slider = build_slider(
            s_val as f64,
            inner.width.saturating_sub(2) as usize,
        );
        let saturation_line = Line::from(Span::styled(
            format!(" S {} ", saturation_slider),
            if sel && selected_field == ColorCastField::Saturation {
                Style::default().fg(preview_color).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(preview_color)
            },
        ));
        frame.render_widget(
            Paragraph::new(saturation_line),
            Rect::new(inner.x, wy, inner.width, 1),
        );
        wy += 1;
    }
}

fn render_lens_correction_block(
    frame: &mut Frame,
    area: Rect,
    p: &DevelopParams,
    cp: &ControlPanelState,
    selected: bool,
) {
    let block = Block::default()
        .title(Span::styled(
            format!(
                " Lens Correction [{}] ",
                if p.lens_correction.enabled { "ON" } else { "OFF" }
            ),
            if selected {
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            },
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if selected {
            Color::Cyan
        } else {
            Color::DarkGray
        }));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let items = [
        ("k0", p.lens_correction.k0, LENS_CORR_K0_PARAM_INDEX),
        ("k1", p.lens_correction.k1, LENS_CORR_K1_PARAM_INDEX),
        ("k2", p.lens_correction.k2, LENS_CORR_K2_PARAM_INDEX),
        ("k3", p.lens_correction.k3, LENS_CORR_K3_PARAM_INDEX),
        ("cx", p.lens_correction.cx, LENS_CORR_CX_PARAM_INDEX),
        ("cy", p.lens_correction.cy, LENS_CORR_CY_PARAM_INDEX),
    ];

    let mut y = inner.y;
    for (label, val, idx) in items {
        if y + 2 > inner.y + inner.height {
            break;
        }
        let sel = cp.selected_param_index == idx;
        let line = Line::from(vec![Span::styled(
            format!(" {} {:>+8.4} ", label, val),
            if sel {
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            },
        )]);
        frame.render_widget(Paragraph::new(line), Rect::new(inner.x, y, inner.width, 1));
        y += 1;

        let (min, max) = if idx <= LENS_CORR_K3_PARAM_INDEX {
            (LENS_CORR_K_RANGE.min, LENS_CORR_K_RANGE.max)
        } else {
            (LENS_CORR_CENTER_RANGE.min, LENS_CORR_CENTER_RANGE.max)
        };
        let ratio = ((val - min) / (max - min)).clamp(0.0, 1.0);
        let slider = build_slider(ratio, inner.width.saturating_sub(2) as usize);
        let slider_line = Line::from(Span::styled(
            format!(" {} ", slider),
            if sel {
                Style::default().fg(Color::Cyan)
            } else {
                Style::default().fg(Color::DarkGray)
            },
        ));
        frame.render_widget(
            Paragraph::new(slider_line),
            Rect::new(inner.x, y, inner.width, 1),
        );
        y += 1;
    }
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

fn build_hue_gradient_line(width: usize, indicator_ratio: f64, selected: bool) -> Line<'static> {
    let mut spans = Vec::with_capacity(width + 2);
    spans.push(Span::styled(
        " H ",
        if selected {
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        },
    ));

    if width == 0 {
        spans.push(Span::raw(" "));
        return Line::from(spans);
    }

    let marker_index = (indicator_ratio.clamp(0.0, 1.0) * width.saturating_sub(1) as f64).round() as usize;
    for i in 0..width {
        if i == marker_index {
            spans.push(Span::styled(
                "│",
                if selected {
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::White)
                },
            ));
            continue;
        }

        let t = if width <= 1 {
            0.0
        } else {
            i as f32 / (width as f32 - 1.0)
        };
        let hue = t * 360.0;
        let (r, g, b) = hsl_degrees_to_rgb(hue, 1.0, 0.5);
        spans.push(Span::styled("█", Style::default().fg(Color::Rgb(r, g, b))));
    }

    spans.push(Span::raw(" "));
    Line::from(spans)
}

fn color_cast_preview_color(hue_degrees: f32, amount: f32, saturation_amount: f32) -> Color {
    let effective_hue = normalize_preview_hue(hue_degrees);
    let saturation = (amount.clamp(0.0, 1.0) * saturation_amount.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let (r, g, b) = hsl_degrees_to_rgb(effective_hue, saturation, 0.5);
    Color::Rgb(r, g, b)
}

fn normalize_preview_hue(hue_degrees: f32) -> f32 {
    hue_degrees.rem_euclid(360.0)
}

fn hsl_degrees_to_rgb(hue_degrees: f32, saturation: f32, lightness: f32) -> (u8, u8, u8) {
    let h = normalize_preview_hue(hue_degrees) / 360.0;
    let s = saturation.clamp(0.0, 1.0);
    let l = lightness.clamp(0.0, 1.0);

    let (r, g, b) = if s < f32::EPSILON {
        (l, l, l)
    } else {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let h_prime = h * 6.0;
        let x = c * (1.0 - ((h_prime % 2.0) - 1.0).abs());
        let m = l - c / 2.0;

        let (r1, g1, b1) = match h_prime.floor() as i32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };

        (r1 + m, g1 + m, b1 + m)
    };

    (
        (r * 255.0).round().clamp(0.0, 255.0) as u8,
        (g * 255.0).round().clamp(0.0, 255.0) as u8,
        (b * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

// ── YAML tab ─────────────────────────────────────────────────────────────────

fn render_yaml_tab(frame: &mut Frame, state: &AppState, area: Rect) {
    let cp = &state.control_panel_state;
    if area.height == 0 || area.width == 0 {
        return;
    }

    // If there's an error, show it at the bottom.
    let (text_area, err_area) = if cp.last_yaml_error.is_some() && area.height > 2 {
        let ta = Rect::new(area.x, area.y, area.width, area.height - 1);
        let ea = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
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
                        let mut moved_block = false;
                        let cp = &mut state.control_panel_state;
                        if cp.selected_tone_curve_point_index > 0 {
                            cp.selected_tone_curve_point_index -= 1;
                        } else if cp.selected_param_index > 0 {
                            cp.selected_param_index -= 1;
                            moved_block = true;
                        }
                        if moved_block {
                            ensure_selected_param_visible(state);
                        }
                        return None;
                    }
                    if state.control_panel_state.selected_param_index == COLOR_CAST_CURVE_PARAM_INDEX {
                        let mut moved_block = false;
                        let cp = &mut state.control_panel_state;
                        match cp.selected_color_cast_curve_field {
                            ColorCastField::Saturation => {
                                cp.selected_color_cast_curve_field = ColorCastField::Amount;
                            }
                            ColorCastField::Amount => {
                                cp.selected_color_cast_curve_field = ColorCastField::Hue;
                            }
                            ColorCastField::Hue => {
                                if cp.selected_color_cast_curve_point_index > 0 {
                                    cp.selected_color_cast_curve_point_index -= 1;
                                    cp.selected_color_cast_curve_field = ColorCastField::Saturation;
                                } else if cp.selected_param_index > 0 {
                                    cp.selected_param_index -= 1;
                                    moved_block = true;
                                }
                            }
                        }
                        if moved_block {
                            ensure_selected_param_visible(state);
                        }
                        return None;
                    }
                    if state.control_panel_state.selected_param_index > 0 {
                        state.control_panel_state.selected_param_index -= 1;
                        ensure_selected_param_visible(state);
                    }
                    None
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if state.control_panel_state.selected_param_index == TONE_CURVE_PARAM_INDEX {
                        let mut moved_block = false;
                        let cp = &mut state.control_panel_state;
                        if cp.selected_tone_curve_point_index + 1 < TONE_CURVE_POINT_COUNT {
                            cp.selected_tone_curve_point_index += 1;
                        } else if cp.selected_param_index + 1 < PARAM_COUNT {
                            cp.selected_param_index += 1;
                            moved_block = true;
                        }
                        if moved_block {
                            ensure_selected_param_visible(state);
                        }
                        return None;
                    }
                    if state.control_panel_state.selected_param_index == COLOR_CAST_CURVE_PARAM_INDEX {
                        let mut moved_block = false;
                        let cp = &mut state.control_panel_state;
                        match cp.selected_color_cast_curve_field {
                            ColorCastField::Hue => {
                                cp.selected_color_cast_curve_field = ColorCastField::Amount;
                            }
                            ColorCastField::Amount => {
                                cp.selected_color_cast_curve_field = ColorCastField::Saturation;
                            }
                            ColorCastField::Saturation => {
                                if cp.selected_color_cast_curve_point_index + 1 < TONE_CURVE_POINT_COUNT {
                                    cp.selected_color_cast_curve_point_index += 1;
                                    cp.selected_color_cast_curve_field = ColorCastField::Hue;
                                } else if cp.selected_param_index + 1 < PARAM_COUNT {
                                    cp.selected_param_index += 1;
                                    moved_block = true;
                                }
                            }
                        }
                        if moved_block {
                            ensure_selected_param_visible(state);
                        }
                        return None;
                    }
                    if state.control_panel_state.selected_param_index < PARAM_COUNT - 1 {
                        state.control_panel_state.selected_param_index += 1;
                        ensure_selected_param_visible(state);
                    }
                    None
                }

                KeyCode::PageDown => {
                    let cp = &mut state.control_panel_state;
                    cp.params_scroll_index =
                        (cp.params_scroll_index + 1).min(max_params_scroll_index());
                    None
                }
                KeyCode::PageUp => {
                    let cp = &mut state.control_panel_state;
                    cp.params_scroll_index = cp.params_scroll_index.saturating_sub(1);
                    None
                }

                // Adjust value
                KeyCode::Right | KeyCode::Char('l') => {
                    let changed = adjust_param(
                        &mut state.params,
                        state.control_panel_state.selected_param_index,
                        state.control_panel_state.selected_tone_curve_point_index,
                        state.control_panel_state.selected_color_cast_curve_point_index,
                        state.control_panel_state.selected_color_cast_curve_field,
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
                        state.control_panel_state.selected_color_cast_curve_point_index,
                        state.control_panel_state.selected_color_cast_curve_field,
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
                        state.control_panel_state.selected_color_cast_curve_point_index,
                    );
                    state.control_panel_state.sync_yaml_from_params(&state.params);
                    Some(ControlPanelAction::RequestDevelop(state.params.clone()))
                }

                KeyCode::Char('=') | KeyCode::Char('+') => {
                    if state.control_panel_state.selected_param_index != COLOR_CAST_CURVE_PARAM_INDEX {
                        return None;
                    }
                    state.control_panel_state.selected_color_cast_curve_field = ColorCastField::Saturation;
                    let point_idx = state
                        .control_panel_state
                        .selected_color_cast_curve_point_index
                        .min(TONE_CURVE_POINT_COUNT - 1);
                    let delta = if shift {
                        COLOR_CAST_CURVE_SATURATION_RANGE.large_step
                    } else {
                        COLOR_CAST_CURVE_SATURATION_RANGE.step
                    };
                    let old = state.params.color_cast_curve.saturation[point_idx];
                    let v = (old + delta).clamp(
                        COLOR_CAST_CURVE_SATURATION_RANGE.min,
                        COLOR_CAST_CURVE_SATURATION_RANGE.max,
                    );
                    state.params.color_cast_curve.saturation[point_idx] = v;
                    state.params.color_cast_curve.enabled = true;
                    if (v - old).abs() > f32::EPSILON {
                        state.control_panel_state.sync_yaml_from_params(&state.params);
                        return Some(ControlPanelAction::RequestDevelop(state.params.clone()));
                    }
                    None
                }

                KeyCode::Char('-') | KeyCode::Char('_') => {
                    if state.control_panel_state.selected_param_index != COLOR_CAST_CURVE_PARAM_INDEX {
                        return None;
                    }
                    state.control_panel_state.selected_color_cast_curve_field = ColorCastField::Saturation;
                    let point_idx = state
                        .control_panel_state
                        .selected_color_cast_curve_point_index
                        .min(TONE_CURVE_POINT_COUNT - 1);
                    let delta = if shift {
                        COLOR_CAST_CURVE_SATURATION_RANGE.large_step
                    } else {
                        COLOR_CAST_CURVE_SATURATION_RANGE.step
                    };
                    let old = state.params.color_cast_curve.saturation[point_idx];
                    let v = (old - delta).clamp(
                        COLOR_CAST_CURVE_SATURATION_RANGE.min,
                        COLOR_CAST_CURVE_SATURATION_RANGE.max,
                    );
                    state.params.color_cast_curve.saturation[point_idx] = v;
                    state.params.color_cast_curve.enabled = true;
                    if (v - old).abs() > f32::EPSILON {
                        state.control_panel_state.sync_yaml_from_params(&state.params);
                        return Some(ControlPanelAction::RequestDevelop(state.params.clone()));
                    }
                    None
                }

                KeyCode::Char(']') => {
                    if state.control_panel_state.selected_param_index != COLOR_CAST_CURVE_PARAM_INDEX {
                        return None;
                    }
                    state.control_panel_state.selected_color_cast_curve_field = ColorCastField::Hue;
                    let point_idx = state
                        .control_panel_state
                        .selected_color_cast_curve_point_index
                        .min(TONE_CURVE_POINT_COUNT - 1);
                    let delta = if shift {
                        COLOR_CAST_CURVE_HUE_RANGE.large_step
                    } else {
                        COLOR_CAST_CURVE_HUE_RANGE.step
                    };
                    let old = state.params.color_cast_curve.hue_degrees[point_idx];
                    let v = (old + delta)
                        .clamp(COLOR_CAST_CURVE_HUE_RANGE.min, COLOR_CAST_CURVE_HUE_RANGE.max);
                    state.params.color_cast_curve.hue_degrees[point_idx] = v;
                    state.params.color_cast_curve.enabled = true;
                    if (v - old).abs() > f32::EPSILON {
                        state.control_panel_state.sync_yaml_from_params(&state.params);
                        return Some(ControlPanelAction::RequestDevelop(state.params.clone()));
                    }
                    None
                }

                KeyCode::Char('[') => {
                    if state.control_panel_state.selected_param_index != COLOR_CAST_CURVE_PARAM_INDEX {
                        return None;
                    }
                    state.control_panel_state.selected_color_cast_curve_field = ColorCastField::Hue;
                    let point_idx = state
                        .control_panel_state
                        .selected_color_cast_curve_point_index
                        .min(TONE_CURVE_POINT_COUNT - 1);
                    let delta = if shift {
                        COLOR_CAST_CURVE_HUE_RANGE.large_step
                    } else {
                        COLOR_CAST_CURVE_HUE_RANGE.step
                    };
                    let old = state.params.color_cast_curve.hue_degrees[point_idx];
                    let v = (old - delta)
                        .clamp(COLOR_CAST_CURVE_HUE_RANGE.min, COLOR_CAST_CURVE_HUE_RANGE.max);
                    state.params.color_cast_curve.hue_degrees[point_idx] = v;
                    state.params.color_cast_curve.enabled = true;
                    if (v - old).abs() > f32::EPSILON {
                        state.control_panel_state.sync_yaml_from_params(&state.params);
                        return Some(ControlPanelAction::RequestDevelop(state.params.clone()));
                    }
                    None
                }

                _ => None,
            }
        }
        Event::Mouse(mouse) => {
            if matches!(mouse.kind, MouseEventKind::ScrollDown) {
                let cp = &mut state.control_panel_state;
                cp.params_scroll_index =
                    (cp.params_scroll_index + 1).min(max_params_scroll_index());
                return None;
            }
            if matches!(mouse.kind, MouseEventKind::ScrollUp) {
                let cp = &mut state.control_panel_state;
                cp.params_scroll_index = cp.params_scroll_index.saturating_sub(1);
                return None;
            }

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

            if let Some((point_idx, component, ratio)) =
                color_cast_curve_hit_test(state, mouse.column, mouse.row)
            {
                state.control_panel_state.selected_param_index = COLOR_CAST_CURVE_PARAM_INDEX;
                state.control_panel_state.selected_color_cast_curve_point_index = point_idx;
                let changed = match component {
                    ColorCastComponent::Hue => {
                        state.control_panel_state.selected_color_cast_curve_field = ColorCastField::Hue;
                        set_color_cast_curve_hue_from_ratio(&mut state.params, point_idx, ratio)
                    }
                    ColorCastComponent::Amount => {
                        state.control_panel_state.selected_color_cast_curve_field = ColorCastField::Amount;
                        set_color_cast_curve_amount_from_ratio(&mut state.params, point_idx, ratio)
                    }
                    ColorCastComponent::Saturation => {
                        state.control_panel_state.selected_color_cast_curve_field = ColorCastField::Saturation;
                        set_color_cast_curve_saturation_from_ratio(&mut state.params, point_idx, ratio)
                    }
                };
                if changed {
                    state.params.color_cast_curve.enabled = true;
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

fn ensure_selected_param_visible(state: &mut AppState) {
    let selected_kind = param_index_to_block_kind(state.control_panel_state.selected_param_index);
    let selected_scroll = block_kind_to_scroll_index(selected_kind);
    let cp = &mut state.control_panel_state;

    if selected_scroll < cp.params_scroll_index {
        cp.params_scroll_index = selected_scroll;
        return;
    }

    let Some(content) = state
        .ui_state
        .control_panel_area
        .and_then(params_content_area_from_panel)
    else {
        return;
    };

    let visible = layout_visible_param_blocks(content, cp.params_scroll_index);
    if visible.iter().all(|(kind, _)| *kind != selected_kind) {
        cp.params_scroll_index = selected_scroll.min(max_params_scroll_index());
    }
}

fn slider_hit_test(state: &AppState, column: u16, row: u16) -> Option<(usize, f64)> {
    let panel_area = state.ui_state.control_panel_area?;
    let content = params_content_area_from_panel(panel_area)?;

    if column < content.x
        || column >= content.x + content.width
        || row < content.y
        || row >= content.y + content.height
    {
        return None;
    }

    let blocks = layout_visible_param_blocks(content, state.control_panel_state.params_scroll_index);
    for (kind, block) in blocks {
        match kind {
            ParamBlockKind::Exposure => {
                if row == block.y + 1 {
                    let ratio = ratio_from_column(column, block.x + 1, block.width.saturating_sub(2));
                    return Some((0, ratio));
                }
            }
            ParamBlockKind::HighlightRecovery => {
                if row == block.y + 1 {
                    let ratio = ratio_from_column(column, block.x + 1, block.width.saturating_sub(2));
                    return Some((1, ratio));
                }
            }
            ParamBlockKind::WhiteBalance => {
                let wb_inner_x = block.x + 1;
                let wb_inner_width = block.width.saturating_sub(2);
                for ch in 0..4_u16 {
                    let slider_row = block.y + 1 + ch * 2 + 1;
                    if row == slider_row {
                        let ratio = ratio_from_column(column, wb_inner_x, wb_inner_width);
                        return Some(((2 + ch) as usize, ratio));
                    }
                }
            }
            ParamBlockKind::NoiseReduction => {
                if row == block.y + 1 {
                    let ratio = ratio_from_column(column, block.x + 1, block.width.saturating_sub(2));
                    return Some((6, ratio));
                }
            }
            ParamBlockKind::LensCorrection => {
                let inner_x = block.x + 1;
                let inner_width = block.width.saturating_sub(2);
                for ch in 0..6_u16 {
                    let slider_row = block.y + 1 + ch * 2 + 1;
                    if row == slider_row {
                        let ratio = ratio_from_column(column, inner_x, inner_width);
                        return Some(((LENS_CORR_K0_PARAM_INDEX as u16 + ch) as usize, ratio));
                    }
                }
            }
            _ => {}
        }
    }

    None
}

fn tone_curve_hit_test(state: &AppState, column: u16, row: u16) -> Option<(usize, f64)> {
    let panel_area = state.ui_state.control_panel_area?;
    let content = params_content_area_from_panel(panel_area)?;
    if content.width < 8 || content.height == 0 {
        return None;
    }

    let tone_area = layout_visible_param_blocks(content, state.control_panel_state.params_scroll_index)
        .into_iter()
        .find_map(|(kind, rect)| (kind == ParamBlockKind::ToneCurve).then_some(rect))?;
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

enum ColorCastComponent {
    Hue,
    Amount,
    Saturation,
}

fn color_cast_curve_hit_test(
    state: &AppState,
    column: u16,
    row: u16,
) -> Option<(usize, ColorCastComponent, f64)> {
    let panel_area = state.ui_state.control_panel_area?;
    let content = params_content_area_from_panel(panel_area)?;
    if content.width < 8 || content.height == 0 {
        return None;
    }

    let cc_area = layout_visible_param_blocks(content, state.control_panel_state.params_scroll_index)
        .into_iter()
        .find_map(|(kind, rect)| (kind == ParamBlockKind::ColorCastCurve).then_some(rect))?;
    if row < cc_area.y
        || row >= cc_area.y + cc_area.height
        || column < cc_area.x
        || column >= cc_area.x + cc_area.width
    {
        return None;
    }

    let inner_x = cc_area.x + 1;
    let inner_w = cc_area.width.saturating_sub(2);
    if inner_w < 10 {
        return None;
    }

    let inner_y = cc_area.y + 1;
    for idx in 0..TONE_CURVE_POINT_COUNT {
        let hue_row = inner_y + (idx as u16) * 4 + 1;
        let amount_row = inner_y + (idx as u16) * 4 + 2;
        let saturation_row = inner_y + (idx as u16) * 4 + 3;
        if row == hue_row {
            let ratio = ratio_from_column(column, inner_x, inner_w);
            return Some((idx, ColorCastComponent::Hue, ratio));
        }
        if row == amount_row {
            let ratio = ratio_from_column(column, inner_x, inner_w);
            return Some((idx, ColorCastComponent::Amount, ratio));
        }
        if row == saturation_row {
            let ratio = ratio_from_column(column, inner_x, inner_w);
            return Some((idx, ColorCastComponent::Saturation, ratio));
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
        LENS_CORR_K0_PARAM_INDEX..=LENS_CORR_K3_PARAM_INDEX => {
            let old;
            let changed;
            let min = LENS_CORR_K_RANGE.min;
            let max = LENS_CORR_K_RANGE.max;
            let step = LENS_CORR_K_RANGE.step;
            let v = min + r * (max - min);
            let quantized = (v / step).round() * step;
            {
                let channel = lens_channel_mut(params, idx);
                old = *channel;
                *channel = quantized.clamp(min, max);
                changed = (*channel - old).abs() > f64::EPSILON;
            }
            params.lens_correction.enabled = true;
            changed
        }
        LENS_CORR_CX_PARAM_INDEX | LENS_CORR_CY_PARAM_INDEX => {
            let old;
            let changed;
            let min = LENS_CORR_CENTER_RANGE.min;
            let max = LENS_CORR_CENTER_RANGE.max;
            let step = LENS_CORR_CENTER_RANGE.step;
            let v = min + r * (max - min);
            let quantized = (v / step).round() * step;
            {
                let channel = lens_channel_mut(params, idx);
                old = *channel;
                *channel = quantized.clamp(min, max);
                changed = (*channel - old).abs() > f64::EPSILON;
            }
            params.lens_correction.enabled = true;
            changed
        }
        COLOR_CAST_CURVE_PARAM_INDEX => {
            set_color_cast_curve_amount_from_ratio(params, 2, r)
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

fn set_color_cast_curve_hue_from_ratio(
    params: &mut DevelopParams,
    point_idx: usize,
    ratio: f64,
) -> bool {
    if point_idx >= TONE_CURVE_POINT_COUNT {
        return false;
    }
    let old = params.color_cast_curve.hue_degrees[point_idx];
    let r = ratio.clamp(0.0, 1.0) as f32;
    let val = COLOR_CAST_CURVE_HUE_RANGE.min
        + r * (COLOR_CAST_CURVE_HUE_RANGE.max - COLOR_CAST_CURVE_HUE_RANGE.min);
    let quantized = (val / COLOR_CAST_CURVE_HUE_RANGE.step).round() * COLOR_CAST_CURVE_HUE_RANGE.step;
    params.color_cast_curve.hue_degrees[point_idx] =
        quantized.clamp(COLOR_CAST_CURVE_HUE_RANGE.min, COLOR_CAST_CURVE_HUE_RANGE.max);
    (params.color_cast_curve.hue_degrees[point_idx] - old).abs() > f32::EPSILON
}

fn set_color_cast_curve_amount_from_ratio(
    params: &mut DevelopParams,
    point_idx: usize,
    ratio: f64,
) -> bool {
    if point_idx >= TONE_CURVE_POINT_COUNT {
        return false;
    }
    let old = params.color_cast_curve.amount[point_idx];
    let r = ratio.clamp(0.0, 1.0) as f32;
    let val = COLOR_CAST_CURVE_AMOUNT_RANGE.min
        + r * (COLOR_CAST_CURVE_AMOUNT_RANGE.max - COLOR_CAST_CURVE_AMOUNT_RANGE.min);
    let quantized =
        (val / COLOR_CAST_CURVE_AMOUNT_RANGE.step).round() * COLOR_CAST_CURVE_AMOUNT_RANGE.step;
    params.color_cast_curve.amount[point_idx] =
        quantized.clamp(COLOR_CAST_CURVE_AMOUNT_RANGE.min, COLOR_CAST_CURVE_AMOUNT_RANGE.max);
    (params.color_cast_curve.amount[point_idx] - old).abs() > f32::EPSILON
}

fn set_color_cast_curve_saturation_from_ratio(
    params: &mut DevelopParams,
    point_idx: usize,
    ratio: f64,
) -> bool {
    if point_idx >= TONE_CURVE_POINT_COUNT {
        return false;
    }
    let old = params.color_cast_curve.saturation[point_idx];
    let r = ratio.clamp(0.0, 1.0) as f32;
    let val = COLOR_CAST_CURVE_SATURATION_RANGE.min
        + r * (COLOR_CAST_CURVE_SATURATION_RANGE.max - COLOR_CAST_CURVE_SATURATION_RANGE.min);
    let quantized =
        (val / COLOR_CAST_CURVE_SATURATION_RANGE.step).round() * COLOR_CAST_CURVE_SATURATION_RANGE.step;
    params.color_cast_curve.saturation[point_idx] = quantized.clamp(
        COLOR_CAST_CURVE_SATURATION_RANGE.min,
        COLOR_CAST_CURVE_SATURATION_RANGE.max,
    );
    (params.color_cast_curve.saturation[point_idx] - old).abs() > f32::EPSILON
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
    color_cast_curve_point_idx: usize,
    color_cast_curve_field: ColorCastField,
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
        LENS_CORR_K0_PARAM_INDEX..=LENS_CORR_K3_PARAM_INDEX => {
            let delta = match step {
                StepSize::Small => LENS_CORR_K_RANGE.step,
                StepSize::Large => LENS_CORR_K_RANGE.large_step,
            };
            let old;
            let changed;
            {
                let ch = lens_channel_mut(params, idx);
                old = *ch;
                *ch = (*ch + sign * delta).clamp(LENS_CORR_K_RANGE.min, LENS_CORR_K_RANGE.max);
                changed = (*ch - old).abs() > f64::EPSILON;
            }
            params.lens_correction.enabled = true;
            changed
        }
        LENS_CORR_CX_PARAM_INDEX | LENS_CORR_CY_PARAM_INDEX => {
            let delta = match step {
                StepSize::Small => LENS_CORR_CENTER_RANGE.step,
                StepSize::Large => LENS_CORR_CENTER_RANGE.large_step,
            };
            let old;
            let changed;
            {
                let ch = lens_channel_mut(params, idx);
                old = *ch;
                *ch = (*ch + sign * delta)
                    .clamp(LENS_CORR_CENTER_RANGE.min, LENS_CORR_CENTER_RANGE.max);
                changed = (*ch - old).abs() > f64::EPSILON;
            }
            params.lens_correction.enabled = true;
            changed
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
        COLOR_CAST_CURVE_PARAM_INDEX => {
            let point_idx = color_cast_curve_point_idx.min(TONE_CURVE_POINT_COUNT - 1);
            match color_cast_curve_field {
                ColorCastField::Hue => {
                    let delta = match step {
                        StepSize::Small => COLOR_CAST_CURVE_HUE_RANGE.step as f64,
                        StepSize::Large => COLOR_CAST_CURVE_HUE_RANGE.large_step as f64,
                    };
                    let old = params.color_cast_curve.hue_degrees[point_idx];
                    let v = (old as f64 + sign * delta)
                        .clamp(COLOR_CAST_CURVE_HUE_RANGE.min as f64, COLOR_CAST_CURVE_HUE_RANGE.max as f64) as f32;
                    params.color_cast_curve.hue_degrees[point_idx] = v;
                    params.color_cast_curve.enabled = true;
                    (params.color_cast_curve.hue_degrees[point_idx] - old).abs() > f32::EPSILON
                }
                ColorCastField::Amount => {
                    let delta = match step {
                        StepSize::Small => COLOR_CAST_CURVE_AMOUNT_RANGE.step as f64,
                        StepSize::Large => COLOR_CAST_CURVE_AMOUNT_RANGE.large_step as f64,
                    };
                    let old = params.color_cast_curve.amount[point_idx];
                    let v = (old as f64 + sign * delta)
                        .clamp(
                            COLOR_CAST_CURVE_AMOUNT_RANGE.min as f64,
                            COLOR_CAST_CURVE_AMOUNT_RANGE.max as f64,
                        ) as f32;
                    params.color_cast_curve.amount[point_idx] = v;
                    params.color_cast_curve.enabled = true;
                    (params.color_cast_curve.amount[point_idx] - old).abs() > f32::EPSILON
                }
                ColorCastField::Saturation => {
                    let delta = match step {
                        StepSize::Small => COLOR_CAST_CURVE_SATURATION_RANGE.step as f64,
                        StepSize::Large => COLOR_CAST_CURVE_SATURATION_RANGE.large_step as f64,
                    };
                    let old = params.color_cast_curve.saturation[point_idx];
                    let v = (old as f64 + sign * delta)
                        .clamp(
                            COLOR_CAST_CURVE_SATURATION_RANGE.min as f64,
                            COLOR_CAST_CURVE_SATURATION_RANGE.max as f64,
                        ) as f32;
                    params.color_cast_curve.saturation[point_idx] = v;
                    params.color_cast_curve.enabled = true;
                    (params.color_cast_curve.saturation[point_idx] - old).abs() > f32::EPSILON
                }
            }
        }
        _ => false,
    }
}

fn reset_param(
    params: &mut DevelopParams,
    idx: usize,
    _tone_curve_point_idx: usize,
    _color_cast_curve_point_idx: usize,
) {
    match idx {
        0 => params.exposure = EXPOSURE_RANGE.default,
        1 => params.highlight_recovery = HIGHLIGHT_RECOVERY_RANGE.default,
        2 | 3 | 4 | 5 => {
            *wb_channel_mut(params, idx) = WHITE_BALANCE_RANGE.default;
        }
        6 => params.noise_reduction = NOISE_REDUCTION_RANGE.default,
        TONE_CURVE_PARAM_INDEX => params.tone_curve = ToneCurve::linear(),
        COLOR_CAST_CURVE_PARAM_INDEX => params.color_cast_curve = ColorCastCurve::neutral(),
        LENS_CORR_K0_PARAM_INDEX..=LENS_CORR_CY_PARAM_INDEX => {
            params.lens_correction = crate::develop::params::LensCorrection::neutral();
        }
        _ => {}
    }
}

fn lens_channel_mut(params: &mut DevelopParams, idx: usize) -> &mut f64 {
    match idx {
        LENS_CORR_K0_PARAM_INDEX => &mut params.lens_correction.k0,
        LENS_CORR_K1_PARAM_INDEX => &mut params.lens_correction.k1,
        LENS_CORR_K2_PARAM_INDEX => &mut params.lens_correction.k2,
        LENS_CORR_K3_PARAM_INDEX => &mut params.lens_correction.k3,
        LENS_CORR_CX_PARAM_INDEX => &mut params.lens_correction.cx,
        _ => &mut params.lens_correction.cy,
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

        // Down to last item (curve controls consume extra Down presses for point navigation)
        for _ in 0..40 {
            handle_event(&mut state, &key_event(KeyCode::Down));
        }
        assert_eq!(state.control_panel_state.selected_param_index, PARAM_COUNT - 1);

        // Down at last stays at last
        handle_event(&mut state, &key_event(KeyCode::Down));
        assert_eq!(state.control_panel_state.selected_param_index, PARAM_COUNT - 1);
    }

    #[test]
    fn lens_correction_right_adjusts_k0() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.control_panel_state.selected_param_index = LENS_CORR_K0_PARAM_INDEX;

        let before = state.params.lens_correction.k0;
        let action = handle_event(&mut state, &key_event(KeyCode::Right));
        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert!(state.params.lens_correction.k0 > before);
        assert!(state.params.lens_correction.enabled);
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
        let tone_row = 39;
        let tone_col = 10 + 1 + 14;
        let action = handle_event(&mut state, &mouse_left_down(tone_col, tone_row));

        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert_eq!(state.control_panel_state.selected_param_index, TONE_CURVE_PARAM_INDEX);
        assert!(state.params.tone_curve.enabled);
    }

    #[test]
    fn color_cast_curve_right_adjusts_selected_point_amount() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.control_panel_state.selected_param_index = COLOR_CAST_CURVE_PARAM_INDEX;
        state.control_panel_state.selected_color_cast_curve_point_index = 2;
        state.control_panel_state.selected_color_cast_curve_field = ColorCastField::Amount;
        state.params.color_cast_curve.enabled = true;

        let before = state.params.color_cast_curve.amount[2];
        let action = handle_event(&mut state, &key_event(KeyCode::Right));
        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert!(state.params.color_cast_curve.amount[2] > before);
    }

    #[test]
    fn mouse_click_on_color_cast_curve_updates_amount_and_selects_control() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.ui_state.control_panel_area = Some(Rect::new(10, 2, 30, 60));

        // Click in color-cast P1 amount slider row and mid x.
        let cc_amount_row = 52;
        let cc_col = 10 + 1 + 14;
        let action = handle_event(&mut state, &mouse_left_down(cc_col, cc_amount_row));

        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert_eq!(state.control_panel_state.selected_param_index, COLOR_CAST_CURVE_PARAM_INDEX);
        assert!(state.params.color_cast_curve.enabled);
    }

    #[test]
    fn mouse_click_on_color_cast_curve_updates_saturation() {
        let mut state = make_state();
        state.ui_state.focus = PaneFocus::ControlPanel;
        state.ui_state.control_tab = ControlTab::Params;
        state.ui_state.control_panel_area = Some(Rect::new(10, 2, 30, 60));

        let cc_saturation_row = 53;
        let cc_col = 10 + 1 + 14;
        let action = handle_event(&mut state, &mouse_left_down(cc_col, cc_saturation_row));

        assert!(matches!(action, Some(ControlPanelAction::RequestDevelop(_))));
        assert!(state.params.color_cast_curve.saturation[0] > 0.0);
    }

    #[test]
    fn color_cast_preview_color_uses_target_hue_for_positive_amount() {
        let color = color_cast_preview_color(30.0, 1.0, 1.0);
        assert_eq!(color, Color::Rgb(255, 128, 0));
    }

    #[test]
    fn color_cast_preview_color_uses_target_hue_for_positive_amount_with_saturation() {
        let color = color_cast_preview_color(30.0, 1.0, 1.0);
        assert_eq!(color, Color::Rgb(255, 128, 0));
    }

    #[test]
    fn color_cast_preview_color_is_gray_when_amount_is_zero() {
        let color = color_cast_preview_color(190.0, 0.0, 1.0);
        assert_eq!(color, Color::Rgb(128, 128, 128));
    }

    #[test]
    fn color_cast_preview_color_is_gray_when_saturation_is_zero() {
        let color = color_cast_preview_color(190.0, 1.0, 0.0);
        assert_eq!(color, Color::Rgb(128, 128, 128));
    }
}
