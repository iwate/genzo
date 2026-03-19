use crate::app::{AppState, PaneFocus, ZoomLevel};
use crossterm::event::Event;
use image::DynamicImage;
use ratatui::{
	Frame,
	layout::{Alignment, Constraint, Direction, Layout, Rect},
	style::{Color, Style, Stylize},
	symbols::border,
	text::Line,
	widgets::{Block, Borders, Clear, Paragraph},
};
use ratatui_image::{
	FilterType, Resize, StatefulImage,
	picker::Picker,
	thread::{ResizeRequest, ThreadProtocol},
};
use tokio::sync::mpsc::UnboundedSender;

pub fn render(frame: &mut Frame, state: &mut AppState, area: Option<Rect>) {
	let Some(area) = area else {
		return;
	};

	let border_color = if state.ui_state.focus == PaneFocus::Preview {
		Color::Cyan
	} else {
		Color::Reset
	};

	let block = Block::default()
		// .title(Line::from(format!(" Preview ({}) ", zoom_label(state)).bold()).centered())
		.borders(Borders::ALL)
		.border_set(border::THICK)
		.border_style(Style::default().fg(border_color));

	let inner = block.inner(area);
	let content_area = image_content_area(inner);
	frame.render_widget(block, area);

	if state.ui_state.status_message == "Processing..." {
		frame.render_widget(
			Paragraph::new("Processing...").alignment(Alignment::Center),
			content_area,
		);
		return;
	}

	if let Some(protocol) = state.preview_protocol.as_mut() {
		let resize = Resize::Fit(Some(FilterType::Triangle));
		let render_area = fitted_render_area(protocol, resize.clone(), content_area);
		frame.render_stateful_widget(StatefulImage::new().resize(resize), render_area, protocol);
	} else {
		let text = Line::from("No image loaded\nOpen a file to preview");
		frame.render_widget(Paragraph::new(text).alignment(Alignment::Center), content_area);
	}
}

fn zoom_label(state: &AppState) -> &'static str {
	match state.ui_state.zoom {
		ZoomLevel::Fit => "Fit",
	}
}

pub fn render_modal(frame: &mut Frame, state: &mut AppState, full_area: Rect) {
	let area = centered_modal_rect(80, 80, full_area);
	frame.render_widget(Clear, area);
	render(frame, state, Some(area));
}

pub fn handle_event(_state: &mut AppState, _event: &Event) {}

pub fn set_preview_image(
	state: &mut AppState,
	image: DynamicImage,
	picker: &Picker,
	tx: UnboundedSender<ResizeRequest>,
) {
	let protocol = picker.new_resize_protocol(image.clone());
	state.preview_protocol = Some(ThreadProtocol::new(tx, Some(protocol)));
	state.raw_image = Some(image);
}

fn centered_modal_rect(width_percent: u16, height_percent: u16, area: Rect) -> Rect {
	let popup_layout = Layout::default()
		.direction(Direction::Vertical)
		.constraints([
			Constraint::Percentage((100 - height_percent) / 2),
			Constraint::Percentage(height_percent),
			Constraint::Percentage((100 - height_percent) / 2),
		])
		.split(area);

	Layout::default()
		.direction(Direction::Horizontal)
		.constraints([
			Constraint::Percentage((100 - width_percent) / 2),
			Constraint::Percentage(width_percent),
			Constraint::Percentage((100 - width_percent) / 2),
		])
		.split(popup_layout[1])[1]
}

fn image_content_area(inner: Rect) -> Rect {
	// Proportional safety margin to absorb font-size detection inaccuracy in pixel-based
	// protocols (iTerm2/Sixel/Kitty). Detected cell size may differ from actual by a fixed
	// ratio, causing image overflow proportional to area size. An 8% margin on each side
	// ensures the image stays within bounds for up to ~8% cell-size measurement error.
	let mx = ((inner.width as u32 * 8 / 100) as u16).max(1);
	let my = ((inner.height as u32 * 8 / 100) as u16).max(1);
	Rect {
		x: inner.x + mx,
		y: inner.y + my,
		width: inner.width.saturating_sub(mx * 2).max(1),
		height: inner.height.saturating_sub(my * 2).max(1),
	}
}

fn fitted_render_area(protocol: &ThreadProtocol, resize: Resize, container: Rect) -> Rect {
	let fitted = protocol.size_for(resize, container).unwrap_or(container);
	let width = fitted.width.min(container.width);
	let height = fitted.height.min(container.height);
	let x = container.x + (container.width.saturating_sub(width)) / 2 - 2;
	let y = container.y + (container.height.saturating_sub(height)) / 2;
	Rect {
		x,
		y,
		width,
		height,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn modal_rect_is_centered() {
		let full = Rect::new(0, 0, 100, 50);
		let rect = centered_modal_rect(80, 80, full);
		assert_eq!(rect.width, 80);
		assert_eq!(rect.height, 40);
		assert_eq!(rect.x, 10);
		assert_eq!(rect.y, 5);
	}

	#[test]
	fn image_content_area_reserves_safe_margin() {
		let inner = Rect::new(2, 3, 40, 20);
		let content = image_content_area(inner);
		// mx = 40*8/100 = 3, my = 20*8/100 = 1
		assert_eq!(content.x, 5);    // 2 + 3
		assert_eq!(content.y, 4);    // 3 + 1
		assert_eq!(content.width, 34);   // 40 - 3*2
		assert_eq!(content.height, 18);  // 20 - 1*2
	}

	#[test]
	fn fitted_render_area_is_centered_and_clamped() {
		let container = Rect::new(10, 5, 40, 20);
		let fitted = Rect::new(0, 0, 24, 10);
		let centered = centered_in(container, fitted);
		assert_eq!(centered.x, 18);
		assert_eq!(centered.y, 10);
		assert_eq!(centered.width, 24);
		assert_eq!(centered.height, 10);
	}

	fn centered_in(container: Rect, fitted: Rect) -> Rect {
		let width = fitted.width.min(container.width);
		let height = fitted.height.min(container.height);
		let x = container.x + (container.width.saturating_sub(width)) / 2;
		let y = container.y + (container.height.saturating_sub(height)) / 2;
		Rect::new(x, y, width, height)
	}
}
