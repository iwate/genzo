pub mod control_panel;
pub mod export_modal;
pub mod filer;
pub mod info_bar;
pub mod layout;
pub mod menu;
pub mod metadata_modal;
pub mod preview;
pub mod settings_modal;

use crate::app::AppState;
use ratatui::Frame;

pub fn render(frame: &mut Frame, state: &mut AppState) {
    layout::render(frame, state);
}
