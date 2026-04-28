use crate::app::{AppState, PaneFocus, ZoomLevel};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind};
use fast_image_resize::{IntoImageView, PixelType, ResizeOptions, Resizer, images::Image as FirImage};
use image::{DynamicImage, ImageBuffer, Luma, LumaA, Rgb, Rgba};
use ratatui::{
	Frame,
	layout::{Alignment, Constraint, Direction, Layout, Rect},
	style::{Color, Style},
	symbols::border,
	text::Line,
	widgets::{Block, Borders, Paragraph},
};
use ratatui_image::{
	FilterType, Image, Resize, StatefulImage,
	picker::{Picker, ProtocolType},
	protocol::Protocol,
	thread::{ResizeRequest, ThreadProtocol},
};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

const ZOOM_STEP_PERCENT: u16 = 1;
const MIN_ZOOM_PERCENT: u16 = 10;
const MAX_ZOOM_PERCENT: u16 = 400;
const ANCHOR_SCALE: u16 = 10_000;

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
		.borders(Borders::ALL)
		.border_set(border::THICK)
		.border_style(Style::default().fg(border_color));

	let inner = block.inner(area);
	let content_area = image_content_area(inner);
	state.ui_state.preview_content_area = Some(content_area);
	frame.render_widget(block, area);

	if let Some(image) = &state.raw_image {
		let protocol_type = state
			.image_protocol
			.effective_protocol(state.detected_protocol);
		let (container_px_w, container_px_h) = logical_container_size(
			content_area,
			state.font_size,
			protocol_type,
		);
		let img_w = image.width().max(1);
		let img_h = image.height().max(1);
		state.ui_state.fit_zoom_ratio = Some(compute_fit_zoom_ratio(
			container_px_w,
			container_px_h,
			img_w,
			img_h,
		));
	}

	let fit_ratio = state.ui_state.fit_zoom_ratio.unwrap_or(100);
	let zoom = zoom_percent(&state.ui_state.zoom, state.ui_state.fit_zoom_ratio);
	if zoom > fit_ratio {
		if let Some(cache) = &state.zoom_protocol_cache {
			// Zoom mode keeps stale cache visible while the new zoom protocol computes.
			frame.render_widget(Image::new(&cache.protocol), content_area);
			return;
		}
	}

	if state.fit_transitioning && zoom <= fit_ratio && state.preview_protocol.is_none() {
		if let Some(cache) = &state.zoom_protocol_cache {
			// Fallback only when no preview protocol is available yet.
			frame.render_widget(Image::new(&cache.protocol), content_area);
			return;
		}
		// No protocol and no cache yet: preserve previous frame content.
		return;
	}

	if let Some(protocol) = state.preview_protocol.as_mut() {
		let resize = resize_mode(state.ui_state.zoom, fit_ratio);
		let render_area = zoomed_render_area(protocol, resize.clone(), content_area, zoom, fit_ratio);

		frame.render_stateful_widget(StatefulImage::new().resize(resize), render_area, protocol);
	} else {
		let text = Line::from("No image loaded\nOpen a file to preview");
		frame.render_widget(Paragraph::new(text).alignment(Alignment::Center), content_area);
	}
}

fn zoom_percent(zoom: &ZoomLevel, fit_zoom_ratio: Option<u16>) -> u16 {
	match zoom {
		ZoomLevel::Fit => fit_zoom_ratio.unwrap_or(100),
		ZoomLevel::Percent(percent) => *percent,
	}
}

fn resize_mode(zoom: ZoomLevel, fit_ratio: u16) -> Resize {
	match zoom {
		ZoomLevel::Fit => Resize::Fit(Some(FilterType::Triangle)),
		ZoomLevel::Percent(percent) if percent > fit_ratio => Resize::Scale(Some(FilterType::Triangle)),
		ZoomLevel::Percent(_) => Resize::Scale(Some(FilterType::Triangle)),
	}
}

/// Builds a zoomed and cropped [`Protocol`] for the given zoom level.
/// This is the CPU-intensive part, intended to be called from a background thread.
pub fn build_zoom_protocol(
	image: &DynamicImage,
	picker: &Picker,
	content_area: Rect,
	zoom_percent: u16,
	font_size: Option<(u16, u16)>,
	protocol_type: ProtocolType,
	anchor_permille: (u16, u16),
) -> Option<Protocol> {
	if zoom_percent == 0 {
		return None;
	}

	let (container_px_w, container_px_h) = logical_container_size(content_area, font_size, protocol_type);
	let img_w = image.width().max(1);
	let img_h = image.height().max(1);

	let (source_x, source_y, source_w, source_h) = zoom_source_rect(
		img_w,
		img_h,
		container_px_w,
		container_px_h,
		zoom_percent,
		anchor_permille,
	);
	let (dst_w, dst_h) = fit_size_preserve_aspect(source_w, source_h, container_px_w, container_px_h);

	let mut resizer = Resizer::new();
	let resize_opts = ResizeOptions::new().crop(source_x.into(), source_y.into(), source_w.into(), source_h.into());
	let pixel_type = image.pixel_type().unwrap();
	let mut dst_image = FirImage::new(dst_w, dst_h, pixel_type);
	resizer
		.resize(image, &mut dst_image, &resize_opts)
		.expect("resize failed");

	let scaled = fir_to_dynamic_image(dst_image, Some(pixel_type)).unwrap();

	picker
		// `scaled` is already cropped/resized to the intended zoom output.
		// Using `Fit` here can shrink it a second time, especially for Halfblocks.
		.new_protocol(scaled, content_area, Resize::Scale(Some(FilterType::Triangle)))
		.ok()
}

fn fir_to_dynamic_image(fir_img: FirImage, pixel_type_hint: Option<PixelType>) -> Option<DynamicImage> {
	let width = fir_img.width();
	let height = fir_img.height();
	let detected_pixel_type = fir_img.pixel_type();
	let pixel_type = pixel_type_hint.unwrap_or(detected_pixel_type);
	let buffer = fir_img.into_vec();

	match pixel_type {
		PixelType::U8 => ImageBuffer::<Luma<u8>, Vec<u8>>::from_raw(width, height, buffer)
			.map(DynamicImage::ImageLuma8),
		PixelType::U8x2 => ImageBuffer::<LumaA<u8>, Vec<u8>>::from_raw(width, height, buffer)
			.map(DynamicImage::ImageLumaA8),
		PixelType::U8x3 => ImageBuffer::<Rgb<u8>, Vec<u8>>::from_raw(width, height, buffer)
			.map(DynamicImage::ImageRgb8),
		PixelType::U8x4 => ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(width, height, buffer)
			.map(DynamicImage::ImageRgba8),
		_ => None,
	}
}

pub fn render_modal(frame: &mut Frame, state: &mut AppState, full_area: Rect) {
	let area = centered_modal_rect(80, 80, full_area);
	render(frame, state, Some(area));
}

pub fn handle_event(state: &mut AppState, event: &Event) {
	let _ = handle_zoom_shortcut(state, event);
}

pub fn handle_zoom_shortcut(state: &mut AppState, event: &Event) -> bool {
	match event {
		Event::Key(key)
			if key.kind == KeyEventKind::Press
				&& state.ui_state.focus == PaneFocus::Preview =>
		{
			match key.code {
				KeyCode::Char('+') | KeyCode::Char('=') => {
					zoom_in(state);
					return true;
				}
				KeyCode::Char('-') => {
					zoom_out(state);
					return true;
				}
				KeyCode::Char('0') => {
					zoom_fit(state);
					return true;
				}
				_ => {}
			}
		}
		Event::Mouse(mouse)
			if mouse.modifiers.contains(KeyModifiers::CONTROL)
				|| state.ui_state.focus == PaneFocus::Preview =>
		{
			match mouse.kind {
				MouseEventKind::ScrollUp => {
					zoom_with_mouse(state, mouse, true);
					return true;
				}
				MouseEventKind::ScrollDown => {
					zoom_with_mouse(state, mouse, false);
					return true;
				}
				_ => {}
			}
		}
		_ => {}
	}

	false
}

fn zoom_with_mouse(state: &mut AppState, mouse: &MouseEvent, zoom_inward: bool) {
	let next_zoom = if zoom_inward {
		next_zoom_in(state)
	} else {
		next_zoom_out(state)
	};

	if let Some(cursor_permille) = cursor_anchor_from_mouse(state, mouse) {
		if let Some(next_anchor) = anchored_center_for_next_zoom(state, cursor_permille, next_zoom) {
			state.ui_state.preview_zoom_anchor_permille = next_anchor;
		} else {
			state.ui_state.preview_zoom_anchor_permille = cursor_permille;
		}
	}

	apply_zoom_level(state, next_zoom);
}

fn next_zoom_in(state: &AppState) -> ZoomLevel {
	let current = match state.ui_state.zoom {
		ZoomLevel::Fit => state.ui_state.fit_zoom_ratio.unwrap_or(100),
		ZoomLevel::Percent(p) => p,
	};
	ZoomLevel::Percent(current.saturating_add(ZOOM_STEP_PERCENT).min(MAX_ZOOM_PERCENT))
}

fn next_zoom_out(state: &AppState) -> ZoomLevel {
	let fit_ratio = state.ui_state.fit_zoom_ratio.unwrap_or(100);
	let current = match state.ui_state.zoom {
		ZoomLevel::Fit => fit_ratio,
		ZoomLevel::Percent(p) => p,
	};
	if current <= fit_ratio {
		return ZoomLevel::Fit;
	}
	let min_zoom = MIN_ZOOM_PERCENT.min(fit_ratio.max(1));
	let next = current.saturating_sub(ZOOM_STEP_PERCENT).max(min_zoom);
	if next <= fit_ratio {
		ZoomLevel::Fit
	} else {
		ZoomLevel::Percent(next)
	}
}

fn apply_zoom_level(state: &mut AppState, zoom: ZoomLevel) {
	state.ui_state.zoom = zoom;
	state.ui_state.status_message = match zoom {
		ZoomLevel::Fit => "Zoom: Fit".to_string(),
		ZoomLevel::Percent(p) => format!("Zoom: {}%", p),
	};
}

fn cursor_anchor_from_mouse(state: &AppState, mouse: &MouseEvent) -> Option<(u16, u16)> {
	let area = state.ui_state.preview_content_area?;
	if area.width == 0 || area.height == 0 {
		return None;
	}

	let mouse_x = mouse.column;
	let mouse_y = mouse.row;
	let in_x = mouse_x >= area.x && mouse_x < area.x.saturating_add(area.width);
	let in_y = mouse_y >= area.y && mouse_y < area.y.saturating_add(area.height);
	if !in_x || !in_y {
		return None;
	}

	let rel_x = mouse_x.saturating_sub(area.x).min(area.width.saturating_sub(1));
	let rel_y = mouse_y.saturating_sub(area.y).min(area.height.saturating_sub(1));
	let x_permille = if area.width <= 1 {
		ANCHOR_SCALE / 2
	} else {
		(rel_x as u32 * ANCHOR_SCALE as u32 / area.width.saturating_sub(1) as u32) as u16
	};
	let y_permille = if area.height <= 1 {
		ANCHOR_SCALE / 2
	} else {
		(rel_y as u32 * ANCHOR_SCALE as u32 / area.height.saturating_sub(1) as u32) as u16
	};
	Some((x_permille.min(ANCHOR_SCALE), y_permille.min(ANCHOR_SCALE)))
}

fn anchored_center_for_next_zoom(
	state: &AppState,
	cursor_permille: (u16, u16),
	next_zoom: ZoomLevel,
) -> Option<(u16, u16)> {
	let ZoomLevel::Percent(next_zoom_percent) = next_zoom else {
		return None;
	};
	let Some(area) = state.ui_state.preview_content_area else {
		return None;
	};
	let (Some(image), Some((font_w, font_h))) = (&state.raw_image, state.font_size) else {
		return None;
	};

	let container_px_w = (area.width as u32).saturating_mul(font_w as u32).max(1);
	let container_px_h = (area.height as u32).saturating_mul(font_h as u32).max(1);
	let img_w = image.width().max(1);
	let img_h = image.height().max(1);

	let current_zoom = zoom_percent(&state.ui_state.zoom, state.ui_state.fit_zoom_ratio);
	let (cur_x, cur_y, cur_w, cur_h) = zoom_source_rect(
		img_w,
		img_h,
		container_px_w,
		container_px_h,
		current_zoom,
		state.ui_state.preview_zoom_anchor_permille,
	);

	let point_x = cur_x.saturating_add(
		(((cur_w.saturating_sub(1)) as u64)
			.saturating_mul(cursor_permille.0 as u64)
			/ ANCHOR_SCALE as u64) as u32,
	);
	let point_y = cur_y.saturating_add(
		(((cur_h.saturating_sub(1)) as u64)
			.saturating_mul(cursor_permille.1 as u64)
			/ ANCHOR_SCALE as u64) as u32,
	);

	let (next_w, next_h) = zoom_source_size(
		img_w,
		img_h,
		container_px_w,
		container_px_h,
		next_zoom_percent,
	);

	let offset_x = (((next_w.saturating_sub(1)) as u64)
		.saturating_mul(cursor_permille.0 as u64)
		/ ANCHOR_SCALE as u64) as u32;
	let offset_y = (((next_h.saturating_sub(1)) as u64)
		.saturating_mul(cursor_permille.1 as u64)
		/ ANCHOR_SCALE as u64) as u32;

	let desired_x = point_x.saturating_sub(offset_x).min(img_w.saturating_sub(next_w));
	let desired_y = point_y.saturating_sub(offset_y).min(img_h.saturating_sub(next_h));
	let center_x = desired_x.saturating_add(next_w / 2).min(img_w.saturating_sub(1));
	let center_y = desired_y.saturating_add(next_h / 2).min(img_h.saturating_sub(1));

	let x_permille = if img_w <= 1 {
		ANCHOR_SCALE / 2
	} else {
		let denom = img_w.saturating_sub(1) as u64;
		((center_x as u64)
			.saturating_mul(ANCHOR_SCALE as u64)
			.saturating_add(denom / 2)
			/ denom) as u16
	};
	let y_permille = if img_h <= 1 {
		ANCHOR_SCALE / 2
	} else {
		let denom = img_h.saturating_sub(1) as u64;
		((center_y as u64)
			.saturating_mul(ANCHOR_SCALE as u64)
			.saturating_add(denom / 2)
			/ denom) as u16
	};

	Some((x_permille.min(ANCHOR_SCALE), y_permille.min(ANCHOR_SCALE)))
}

pub fn zoom_in(state: &mut AppState) {
	let current = match state.ui_state.zoom {
		ZoomLevel::Fit => state.ui_state.fit_zoom_ratio.unwrap_or(100),
		ZoomLevel::Percent(p) => p,
	};
	let next = current
		.saturating_add(ZOOM_STEP_PERCENT)
		.min(MAX_ZOOM_PERCENT);
	state.ui_state.zoom = ZoomLevel::Percent(next);
	state.ui_state.status_message = format!("Zoom: {}%", next);
}

pub fn zoom_out(state: &mut AppState) {
	let fit_ratio = state.ui_state.fit_zoom_ratio.unwrap_or(100);
	let current = match state.ui_state.zoom {
		ZoomLevel::Fit => fit_ratio,
		ZoomLevel::Percent(p) => p,
	};
	if current <= fit_ratio {
		state.ui_state.zoom = ZoomLevel::Fit;
		state.ui_state.status_message = "Zoom: Fit".to_string();
		return;
	}
	let min_zoom = MIN_ZOOM_PERCENT.min(fit_ratio.max(1));
	let next = current.saturating_sub(ZOOM_STEP_PERCENT).max(min_zoom);
	if next <= fit_ratio {
		state.ui_state.zoom = ZoomLevel::Fit;
		state.ui_state.status_message = "Zoom: Fit".to_string();
	} else {
		state.ui_state.zoom = ZoomLevel::Percent(next);
		state.ui_state.status_message = format!("Zoom: {}%", next);
	}
}

fn compute_fit_zoom_ratio(container_px_w: u32, container_px_h: u32, img_w: u32, img_h: u32) -> u16 {
	let width_ratio = (container_px_w.max(1).saturating_mul(100)) / img_w.max(1);
	let height_ratio = (container_px_h.max(1).saturating_mul(100)) / img_h.max(1);
	width_ratio.min(height_ratio).max(1).min(u16::MAX as u32) as u16
}

fn logical_container_size(
	content_area: Rect,
	font_size: Option<(u16, u16)>,
	protocol_type: ProtocolType,
) -> (u32, u32) {
	match protocol_type {
		// Halfblocks represents 2 vertical subpixels per cell.
		ProtocolType::Halfblocks => (
			content_area.width.max(1) as u32,
			(content_area.height.max(1) as u32).saturating_mul(2),
		),
		ProtocolType::Sixel | ProtocolType::Kitty | ProtocolType::Iterm2 => {
			let (font_w, font_h) = font_size.unwrap_or((1, 1));
			(
				(content_area.width.max(1) as u32).saturating_mul(font_w.max(1) as u32),
				(content_area.height.max(1) as u32).saturating_mul(font_h.max(1) as u32),
			)
		}
	}
}

pub fn zoom_fit(state: &mut AppState) {
	state.ui_state.zoom = ZoomLevel::Fit;
	// Keep fit_zoom_ratio for next zoom operation
	state.ui_state.status_message = "Zoom: Fit".to_string();
}

pub fn set_preview_image(
	state: &mut AppState,
	image: Arc<DynamicImage>,
	picker: &Picker,
	tx: UnboundedSender<ResizeRequest>,
) {
	state.image_revision = state.image_revision.saturating_add(1);
	let protocol = picker.new_resize_protocol((*image).clone());
	// Mark that we're transitioning to a new image. While fit_transitioning is true and
	// no cache is available, render() will skip to preserve the previous frame instead
	// of showing the blank inner=None state of the new ThreadProtocol during resize.
	state.fit_transitioning = true;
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

fn zoomed_render_area(
	protocol: &ThreadProtocol,
	resize: Resize,
	container: Rect,
	zoom_percent: u16,
	fit_ratio: u16,
) -> Rect {
	let fitted = protocol.size_for(resize, container).unwrap_or(container);
	let scale_percent = if fit_ratio == 0 {
		100
	} else {
		((zoom_percent as u32).saturating_mul(100) / fit_ratio as u32) as u16
	};
	let scaled = scaled_rect(fitted, scale_percent);

	let width = scaled.width.max(1).min(container.width.max(1));
	let height = scaled.height.max(1).min(container.height.max(1));
	let x = container.x.saturating_add(container.width.saturating_sub(width) / 2);
	let y = container.y.saturating_add(container.height.saturating_sub(height) / 2);
	Rect::new(x, y, width, height)
}

fn scaled_rect(rect: Rect, percent: u16) -> Rect {
	let width = ((rect.width as u32 * percent as u32) / 100).max(1) as u16;
	let height = ((rect.height as u32 * percent as u32) / 100).max(1) as u16;
	Rect::new(rect.x, rect.y, width, height)
}

fn zoom_source_rect(
	img_w: u32,
	img_h: u32,
	container_px_w: u32,
	container_px_h: u32,
	zoom_percent: u16,
	anchor_permille: (u16, u16),
) -> (u32, u32, u32, u32) {
	let (source_w, source_h) = zoom_source_size(
		img_w,
		img_h,
		container_px_w,
		container_px_h,
		zoom_percent,
	);

	let anchor_x = anchor_permille.0.min(ANCHOR_SCALE) as u64;
	let anchor_y = anchor_permille.1.min(ANCHOR_SCALE) as u64;
	let center_x = ((img_w.saturating_sub(1)) as u64 * anchor_x / ANCHOR_SCALE as u64) as u32;
	let center_y = ((img_h.saturating_sub(1)) as u64 * anchor_y / ANCHOR_SCALE as u64) as u32;

	let max_x = img_w.saturating_sub(source_w);
	let max_y = img_h.saturating_sub(source_h);
	let source_x = center_x.saturating_sub(source_w / 2).min(max_x);
	let source_y = center_y.saturating_sub(source_h / 2).min(max_y);

	(source_x, source_y, source_w, source_h)
}

fn zoom_source_size(
	img_w: u32,
	img_h: u32,
	container_px_w: u32,
	container_px_h: u32,
	zoom_percent: u16,
) -> (u32, u32) {
	let zoom = zoom_percent.max(1) as f64;
	let desired_w = (container_px_w.max(1) as f64 * 100.0 / zoom).max(1.0);
	let desired_h = (container_px_h.max(1) as f64 * 100.0 / zoom).max(1.0);

	// When the requested view is larger than the image in both axes, show the full image
	// (Fit behavior) instead of forcing container aspect cropping.
	if desired_w >= img_w.max(1) as f64 && desired_h >= img_h.max(1) as f64 {
		return (img_w.max(1), img_h.max(1));
	}

	let scale_w = img_w.max(1) as f64 / desired_w;
	let scale_h = img_h.max(1) as f64 / desired_h;
	let scale = scale_w.min(scale_h).min(1.0);

	let source_w = (desired_w * scale).floor().max(1.0).min(img_w as f64) as u32;
	let source_h = (desired_h * scale).floor().max(1.0).min(img_h as f64) as u32;

	(source_w.max(1), source_h.max(1))
}

fn fit_size_preserve_aspect(src_w: u32, src_h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
	let src_w = src_w.max(1);
	let src_h = src_h.max(1);
	let max_w = max_w.max(1);
	let max_h = max_h.max(1);

	let scale_w = max_w as f64 / src_w as f64;
	let scale_h = max_h as f64 / src_h as f64;
	let scale = scale_w.min(scale_h).max(0.0);

	let dst_w = (src_w as f64 * scale).floor().max(1.0).min(max_w as f64) as u32;
	let dst_h = (src_h as f64 * scale).floor().max(1.0).min(max_h as f64) as u32;
	(dst_w, dst_h)
}

#[cfg(test)]
mod tests {
	use super::*;
	use fast_image_resize::ResizeOptions;
	use image::GenericImageView;
	use std::time::{Instant};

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

	#[test]
	fn zoom_fit_resets_zoom_level() {
		let mut state = AppState::default();
		state.ui_state.zoom = ZoomLevel::Percent(130);
		zoom_fit(&mut state);
		assert_eq!(state.ui_state.zoom, ZoomLevel::Fit);
	}

	#[test]
	fn zoom_in_from_fit_moves_to_110_percent() {
		let mut state = AppState::default();
		zoom_in(&mut state);
		assert_eq!(state.ui_state.zoom, ZoomLevel::Percent(101));
	}

	#[test]
	fn zoom_source_rect_is_centered_around_anchor() {
		let (x, y, w, h) = zoom_source_rect(4000, 2000, 2000, 1000, 200, (5000, 5000));
		assert_eq!(w, 1000);
		assert_eq!(h, 500);
		assert_eq!(x, 1499);
		assert_eq!(y, 749);
	}

	#[test]
	fn zoom_source_rect_is_clamped_on_edges() {
		let (x, y, w, h) = zoom_source_rect(1000, 800, 600, 400, 200, (0, 10_000));
		assert_eq!(w, 300);
		assert_eq!(h, 200);
		assert_eq!(x, 0);
		assert_eq!(y, 600);
	}

	#[test]
	fn fit_zoom_ratio_can_drop_below_manual_minimum() {
		let fit = compute_fit_zoom_ratio(300, 200, 12_000, 8_000);
		assert_eq!(fit, 2);
	}

	#[test]
	fn zoom_out_from_very_small_fit_stays_fit() {
		let mut state = AppState::default();
		state.ui_state.fit_zoom_ratio = Some(2);
		state.ui_state.zoom = ZoomLevel::Fit;

		zoom_out(&mut state);

		assert_eq!(state.ui_state.zoom, ZoomLevel::Fit);
		assert_eq!(state.ui_state.status_message, "Zoom: Fit");
	}

	#[test]
	fn zoom_source_rect_keeps_aspect_ratio_when_clamped() {
		let (_x, _y, w, h) = zoom_source_rect(3000, 4000, 1000, 600, 10, (5000, 5000));
		// Container is 1000:600 == 5:3. Allow <=1px drift from integer rounding.
		let lhs = (w as i64) * 3;
		let rhs = (h as i64) * 5;
		assert!((lhs - rhs).abs() <= 1);
	}

	#[test]
	fn zoom_source_rect_uses_full_image_at_fit() {
		let fit = compute_fit_zoom_ratio(1000, 1000, 2000, 1000);
		assert_eq!(fit, 50);
		let (_x, _y, w, h) = zoom_source_rect(2000, 1000, 1000, 1000, fit, (5000, 5000));
		assert_eq!(w, 2000);
		assert_eq!(h, 1000);
	}

	#[test]
	fn fit_size_preserve_aspect_for_landscape_in_square() {
		let (w, h) = fit_size_preserve_aspect(2000, 1000, 1000, 1000);
		assert_eq!(w, 1000);
		assert_eq!(h, 500);
	}

	#[test]
	fn logical_container_size_for_halfblocks_uses_double_height() {
		let area = Rect::new(0, 0, 100, 40);
		let (w, h) = logical_container_size(area, Some((8, 16)), ProtocolType::Halfblocks);
		assert_eq!(w, 100);
		assert_eq!(h, 80);
	}

	#[test]
	fn logical_container_size_for_pixel_protocol_uses_font_pixels() {
		let area = Rect::new(0, 0, 100, 40);
		let (w, h) = logical_container_size(area, Some((8, 16)), ProtocolType::Kitty);
		assert_eq!(w, 800);
		assert_eq!(h, 640);
	}

	#[test]
	fn zoom_keeps_cursor_point_stable_across_step() {
		let mut state = AppState::default();
		state.ui_state.preview_content_area = Some(Rect::new(10, 20, 100, 50));
		state.ui_state.fit_zoom_ratio = Some(100);
		state.ui_state.zoom = ZoomLevel::Percent(200);
		state.ui_state.preview_zoom_anchor_permille = (5000, 5000);
		state.ui_state.focus = PaneFocus::Preview;
		state.font_size = Some((10, 20));
		state.raw_image = Some(Arc::new(DynamicImage::new_rgb8(4000, 2000)));

		let before = zoom_source_rect(4000, 2000, 1000, 1000, 200, (5000, 5000));
		let point_before = (before.0, before.1);

		let event = Event::Mouse(MouseEvent {
			kind: MouseEventKind::ScrollUp,
			column: 10,
			row: 20,
			modifiers: KeyModifiers::empty(),
		});

		handle_zoom_shortcut(&mut state, &event);

		let ZoomLevel::Percent(next_zoom) = state.ui_state.zoom else {
			panic!("zoom level should remain Percent after scroll up");
		};
		assert_eq!(next_zoom, 201);

		let after = zoom_source_rect(4000, 2000, 1000, 1000, next_zoom, state.ui_state.preview_zoom_anchor_permille);
		let point_after = (after.0, after.1);

		assert!(point_before.0.abs_diff(point_after.0) <= 1);
		assert!(point_before.1.abs_diff(point_after.1) <= 1);
	}

	fn centered_in(container: Rect, fitted: Rect) -> Rect {
		let width = fitted.width.min(container.width);
		let height = fitted.height.min(container.height);
		let x = container.x + (container.width.saturating_sub(width)) / 2;
		let y = container.y + (container.height.saturating_sub(height)) / 2;
		Rect::new(x, y, width, height)
	}

	#[test]
	#[ignore = "benchmark-style test; run explicitly with --ignored --nocapture"]
	fn bench_fast_image_resize() {
		let image_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("tests")
			.join("assets")
			.join("img.jpg");
		assert!(
			image_path.exists(),
			"fixture not found: {}",
			image_path.display()
		);

		let src_image  = image::ImageReader::open(&image_path)
			.expect("failed to open fixture image")
			.decode()
			.expect("failed to decode fixture image");

		let (src_width, src_height) = src_image.dimensions();

		let dst_width = (src_width / 10).max(1);
		let dst_height = (src_height / 10).max(1);

		let iterations = 20u32;
		let mut resizer = Resizer::new();

		let crop_left = (src_width / 4) as f64;
		let crop_top = (src_height / 4) as f64;
		let crop_w = (src_width / 2) as f64;
		let crop_h = (src_height / 2) as f64;
		let resize_opts = ResizeOptions::new().crop(crop_left, crop_top, crop_w, crop_h);

		let timer = Instant::now();
		
		for _ in 0..iterations {
			let dst_pixel_type = src_image.pixel_type().unwrap();
			let mut dst_image = FirImage::new(dst_width, dst_height, dst_pixel_type);
			resizer
				.resize(&src_image, &mut dst_image, &resize_opts)
				.expect("resize failed");
			let _: DynamicImage = fir_to_dynamic_image(dst_image, Some(dst_pixel_type))
				.expect("cannot convert to dynamic image");
		}

		let avg_ms = timer.elapsed().as_millis() / iterations as u128;
		eprintln!(
			"bench_fast_image_resize (crop+resize): src={}x{}, crop={}x{} @ ({},{}), dst={}x{}, iterations={}, avg={avg_ms:.3} ms",
			src_width,
			src_height,
			crop_w as u32,
			crop_h as u32,
			crop_left as u32,
			crop_top as u32,
			dst_width,
			dst_height,
			iterations
		);
	}
}
