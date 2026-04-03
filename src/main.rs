use color_eyre::eyre::Result;
use crossterm::{event::{DisableMouseCapture, EnableMouseCapture}, execute};
use genzo::app::{App, AppState, DevelopMessage, ZoomProtocolCache};
use genzo::ui;
use ratatui_image::{picker::Picker, thread::ResizeRequest};
use std::{env, io::stdout, path::{Path, PathBuf}};
use tokio::sync::mpsc::unbounded_channel;

#[tokio::main]
async fn main() -> Result<()> {
    color_eyre::install()?;

    let mut state = AppState::default();
    apply_cli_arg(&mut state, env::args().nth(1).map(PathBuf::from));

    let mut picker = Picker::from_query_stdio()?;
    picker.set_sixel_clear(false);
    let (tx_resize, rx_resize) = unbounded_channel::<ResizeRequest>();
    let (tx_develop, rx_develop) = unbounded_channel::<DevelopMessage>();
    let (tx_zoom, rx_zoom) = unbounded_channel::<ZoomProtocolCache>();
    let app = App::new(state, picker, tx_resize, rx_resize, tx_develop, rx_develop, tx_zoom, rx_zoom);

    execute!(stdout(), EnableMouseCapture)?;
    let terminal = ratatui::init();
    let result = app.run(terminal).await;
    ratatui::restore();
    let _ = execute!(stdout(), DisableMouseCapture);
    result
}

fn apply_cli_arg(state: &mut AppState, source: Option<PathBuf>) {
    match source {
        Some(path) if path.is_file() => {
            let root = path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            state.source_path = Some(path.clone());
            state.opened_root = root.clone();
            state.file_tree.root = root.clone();
            state.file_tree.items = ui::filer::scan_directory(&root, true);
            state.file_tree.selected = find_item_index(&state.file_tree.items, &path).unwrap_or(0);
            state.file_tree.scroll_offset = 0;
            state.selected_file = Some(path);
        }
        Some(path) if path.is_dir() => {
            state.source_path = Some(path.clone());
            state.opened_root = path.clone();
            state.file_tree.root = path.clone();
            state.file_tree.items = ui::filer::scan_directory(&path, true);
            state.file_tree.selected = 0;
            state.file_tree.scroll_offset = 0;
            state.selected_file = None;
        }
        Some(path) => {
            state.source_path = Some(path);
        }
        None => {
            let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            state.opened_root = root.clone();
            state.file_tree.root = root.clone();
            state.file_tree.items = ui::filer::scan_directory(&root, true);
            state.file_tree.selected = 0;
            state.file_tree.scroll_offset = 0;
        }
    }
}

fn find_item_index(items: &[ui::filer::FileTreeItem], path: &Path) -> Option<usize> {
    items.iter().position(|item| item.path == path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_arg_sets_source_path() {
        let mut state = AppState::default();
        apply_cli_arg(&mut state, Some(PathBuf::from("./tests")));
        assert_eq!(state.source_path, Some(PathBuf::from("./tests")));
    }
}