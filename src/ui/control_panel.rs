use crate::app::{AppState, ControlTab, PaneFocus};
use crossterm::event::{Event, KeyCode, KeyEventKind};
use ratatui::{
	Frame, layout::Rect, style::{Color, Modifier, Style}, symbols::border, text::{Line, Span, Text}, widgets::{Block, Borders, Paragraph}
};

pub fn render(frame: &mut Frame, state: &AppState, area: Rect) {
	let border_color = if state.ui_state.focus == PaneFocus::ControlPanel {
		Color::Cyan
	} else {
		Color::Reset
	};

	let block = Block::default()
		// .title(" Controls ")
		.borders(Borders::ALL)
		.border_set(border::THICK)
		.border_style(Style::default().fg(border_color));

	let inner = block.inner(area);
	frame.render_widget(block, area);

	if inner.height == 0 || inner.width == 0 {
		return;
	}

	let tabs = [
		(
			"Params",
			if state.ui_state.control_tab == ControlTab::Params {
				Style::default().add_modifier(Modifier::BOLD).fg(Color::White)
			} else {
				Style::default().fg(Color::DarkGray)
			},
		),
		(
			"YAML",
			if state.ui_state.control_tab == ControlTab::Yaml {
				Style::default().add_modifier(Modifier::BOLD).fg(Color::White)
			} else {
				Style::default().fg(Color::DarkGray)
			},
		),
	];

	let tab_line = Line::from(vec![
		Span::styled(format!(" [{}] ", tabs[0].0), tabs[0].1),
		Span::raw(" │ "),
		Span::styled(format!(" {} ", tabs[1].0), tabs[1].1),
	]);

	frame.render_widget(Paragraph::new(tab_line), Rect::new(inner.x, inner.y, inner.width, 1));

	if inner.height < 2 {
		return;
	}

	let content = Rect::new(inner.x, inner.y + 1, inner.width, inner.height - 1);
	match state.ui_state.control_tab {
		ControlTab::Params => render_params_tab(frame, state, content),
		ControlTab::Yaml => render_yaml_tab(frame, state, content),
	}
}

pub fn handle_event(state: &mut AppState, event: &Event) {
	if let Event::Key(key) = event {
		if key.kind != KeyEventKind::Press {
			return;
		}
		match key.code {
			KeyCode::Tab | KeyCode::Left | KeyCode::Right => {
				state.ui_state.control_tab = match state.ui_state.control_tab {
					ControlTab::Params => ControlTab::Yaml,
					ControlTab::Yaml => ControlTab::Params,
				};
			}
			_ => {}
		}
	}
}

fn render_params_tab(frame: &mut Frame, state: &AppState, area: Rect) {
	let wb = state.auto_white_balance;
	let wb_or_dash = |idx: usize| {
		wb.map(|v| format!("{:.4}", v[idx]))
			.unwrap_or_else(|| "-".to_string())
	};

	let lines = vec![
		Line::from(format!(" Exposure             {:+.1} EV", state.params.exposure)),
		Line::from(format!(
			" Highlight Recovery    {}",
			state.params.highlight_recovery
		)),
		Line::from(format!(" White Balance R      {}", wb_or_dash(0))),
		Line::from(format!(" White Balance G1     {}", wb_or_dash(1))),
		Line::from(format!(" White Balance B      {}", wb_or_dash(2))),
		Line::from(format!(" White Balance G2     {}", wb_or_dash(3))),
		Line::from(format!(
			" Noise Reduction      {}",
			state.params.noise_reduction
		)),
	];
	frame.render_widget(Paragraph::new(Text::from(lines)), area);
}

fn render_yaml_tab(frame: &mut Frame, state: &AppState, area: Rect) {
	let yaml = state
		.params
		.to_yaml()
		.unwrap_or_else(|e| format!("# Failed to serialize params\n# {}", e));
	frame.render_widget(Paragraph::new(yaml), area);
}
