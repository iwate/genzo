use crate::app::AppState;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExifInfo {
    pub date_time: Option<String>,
    pub width: u32,
    pub height: u32,
    pub iso: Option<u32>,
    pub shutter_speed: Option<String>,
    pub aperture: Option<String>,
    pub camera_model: Option<String>,
    pub lens: Option<String>,
}

impl ExifInfo {
    pub fn megapixels(&self) -> f64 {
        (self.width as f64 * self.height as f64) / 1_000_000.0
    }

    pub fn resolution_str(&self) -> String {
        format!("{}×{}", self.width, self.height)
    }
}

pub fn render(frame: &mut Frame, state: &AppState, area: Rect) {
    let line = format_info_bar(&state.exif, &state.ui_state.status_message);
    frame.render_widget(Paragraph::new(line), area);
}

fn format_info_bar<'a>(exif: &'a Option<ExifInfo>, status: &'a str) -> Line<'a> {
    let mut spans: Vec<Span<'a>> = Vec::new();
    let mut push_segment = |text: String| {
        if !spans.is_empty() {
            spans.push(Span::raw(" │ "));
        }
        spans.push(Span::raw(format!(" {} ", text)));
    };

    match exif {
        Some(exif) => {
            if let Some(v) = &exif.date_time {
                push_segment(v.clone());
            }
            push_segment(exif.resolution_str());
            push_segment(format!("{:.1} MP", exif.megapixels()));
            if let Some(v) = exif.iso {
                push_segment(format!("ISO {}", v));
            }
            if let Some(v) = &exif.shutter_speed {
                push_segment(v.clone());
            }
            if let Some(v) = &exif.aperture {
                push_segment(v.clone());
            }
        }
        None => push_segment("No file selected".to_string()),
    }

    if !spans.is_empty() {
        spans.push(Span::raw(" │ "));
    }
    let status_style = if status == "Processing..." {
        Style::default().fg(Color::Yellow)
    } else if status.to_ascii_lowercase().contains("error") {
        Style::default().fg(Color::Red)
    } else {
        Style::default()
    };
    spans.push(Span::styled(format!(" {} ", status), status_style));

    Line::from(spans)
}

#[cfg(test)]
fn format_info_text(exif: &Option<ExifInfo>, status: &str) -> String {
    format_info_bar(exif, status).to_string()
}

#[cfg(test)]
mod tests {
    use super::ExifInfo;
    use super::format_info_text;

    #[test]
    fn megapixels_is_calculated() {
        let exif = ExifInfo {
            width: 6000,
            height: 4000,
            ..ExifInfo::default()
        };
        assert!((exif.megapixels() - 24.0).abs() < f64::EPSILON);
    }

    #[test]
    fn resolution_string_format_is_correct() {
        let exif = ExifInfo {
            width: 6000,
            height: 4000,
            ..ExifInfo::default()
        };
        assert_eq!(exif.resolution_str(), "6000×4000");
    }

    #[test]
    fn format_with_full_exif() {
        let exif = ExifInfo {
            date_time: Some("2024-03-15 14:30:00".to_string()),
            width: 6000,
            height: 4000,
            iso: Some(400),
            shutter_speed: Some("1/250s".to_string()),
            aperture: Some("f/2.8".to_string()),
            camera_model: None,
            lens: None,
        };
        let text = format_info_text(&Some(exif), "Ready");
        assert!(text.contains("6000×4000"));
        assert!(text.contains("24.0 MP"));
        assert!(text.contains("ISO 400"));
        assert!(text.contains("Ready"));
    }

    #[test]
    fn format_without_exif() {
        let text = format_info_text(&None, "Ready");
        assert!(text.contains("No file selected"));
        assert!(text.contains("Ready"));
    }
}
