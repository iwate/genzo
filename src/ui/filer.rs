use crate::app::{AppState, PaneFocus};
use crossterm::event::{Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    Frame, layout::Rect, style::{Color, Style}, symbols::border, text::Line, widgets::{Block, Borders, Paragraph}
};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTree {
    pub root: PathBuf,
    pub items: Vec<FileTreeItem>,
    pub selected: usize,
    pub scroll_offset: usize,
}

impl Default for FileTree {
    fn default() -> Self {
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            items: scan_directory(&root, false),
            root,
            selected: 0,
            scroll_offset: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTreeItem {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub is_parent: bool,
    pub is_supported: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAction {
    EnterDirectory(PathBuf),
    SelectFile(PathBuf),
}

pub fn render(frame: &mut Frame, state: &AppState, area: Rect) {
    let border_color = if state.ui_state.focus == PaneFocus::Filer {
        Color::Cyan
    } else {
        Color::Reset
    };
    let block = Block::default()
        // .title(" Files ")
        .borders(Borders::ALL)
		.border_set(border::THICK)
        .border_style(Style::default().fg(border_color));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let tree = &state.file_tree;
    let visible_rows = inner.height as usize;

    let mut lines = Vec::with_capacity(visible_rows);
    for (i, item) in tree
        .items
        .iter()
        .skip(tree.scroll_offset)
        .take(visible_rows)
        .enumerate()
    {
        let idx = tree.scroll_offset + i;
        let prefix = if item.is_dir { "   " } else { "    " };
        let label = format!("{}{}", prefix, item.name);

        let mut style = if item.is_supported || item.is_dir {
            Style::default()
        } else {
            Style::default().fg(Color::DarkGray)
        };
        if idx == tree.selected && state.ui_state.focus == PaneFocus::Filer {
            style = style.bg(Color::Cyan).fg(Color::Black);
        }
        lines.push(Line::styled(label, style));
    }

    if lines.is_empty() {
        lines.push(Line::from(" No files"));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

pub fn handle_event(state: &mut AppState, event: &Event) -> Option<FileAction> {
    let tree = &mut state.file_tree;
    if tree.items.is_empty() {
        return None;
    }

    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                tree.selected = tree.selected.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                tree.selected = (tree.selected + 1).min(tree.items.len() - 1);
            }
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter | KeyCode::Char(' ') => {
                return activate_selected(tree);
            }
            _ => {}
        },
        Event::Mouse(mouse) => match mouse.kind {
            MouseEventKind::ScrollDown => {
                tree.scroll_offset = (tree.scroll_offset + 1).min(tree.items.len().saturating_sub(1));
            }
            MouseEventKind::ScrollUp => {
                tree.scroll_offset = tree.scroll_offset.saturating_sub(1);
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(area) = state.ui_state.filer_area {
                    // Ignore clicks on border; list content is rendered in the block inner area.
                    let in_x = mouse.column > area.x && mouse.column < area.x + area.width.saturating_sub(1);
                    let in_y = mouse.row > area.y && mouse.row < area.y + area.height.saturating_sub(1);
                    if in_x && in_y {
                        let row_in_inner = usize::from(mouse.row.saturating_sub(area.y + 1));
                        let clicked = tree.scroll_offset + row_in_inner;
                        if clicked < tree.items.len() {
                            tree.selected = clicked;
                            return activate_selected(tree);
                        }
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }

    ensure_visible(tree, 10);
    None
}

fn activate_selected(tree: &mut FileTree) -> Option<FileAction> {
    let item = tree.items.get(tree.selected)?.clone();
    if item.is_dir {
        Some(FileAction::EnterDirectory(item.path))
    } else if item.is_supported {
        Some(FileAction::SelectFile(item.path))
    } else {
        None
    }
}

fn ensure_visible(tree: &mut FileTree, viewport_height: usize) {
    if tree.selected < tree.scroll_offset {
        tree.scroll_offset = tree.selected;
    } else if tree.selected >= tree.scroll_offset.saturating_add(viewport_height) {
        tree.scroll_offset = tree.selected.saturating_sub(viewport_height.saturating_sub(1));
    }
}

pub fn scan_directory(root: &Path, skip_parent: bool) -> Vec<FileTreeItem> {
    let mut items = Vec::new();
    if !skip_parent {
        if let Some(parent) = root.parent() {
            items.push(FileTreeItem {
                path: parent.to_path_buf(),
                name: "..".to_string(),
                is_dir: true,
                is_parent: true,
                is_supported: true,
            });
        }
    }

    let mut children = read_children(root);
    items.append(&mut children);
    items
}

fn read_children(dir: &Path) -> Vec<FileTreeItem> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in read_dir.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let name = name.to_string();
        if name.starts_with('.') {
            continue;
        }

        let is_dir = path.is_dir();
        let display_name = if is_dir {
            format!("{}/", name)
        } else {
            name.clone()
        };

        let item = FileTreeItem {
            path,
            name: display_name,
            is_dir,
            is_parent: false,
            is_supported: is_dir || is_supported_file(&name),
        };

        if is_dir {
            dirs.push(item);
        } else {
            files.push(item);
        }
    }

    dirs.sort_by(|a, b| a.name.cmp(&b.name));
    files.sort_by(|a, b| a.name.cmp(&b.name));
    dirs.extend(files);
    dirs
}

fn is_supported_file(name: &str) -> bool {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    matches!(
        ext.as_deref(),
        Some("dng" | "cr2" | "cr3" | "nef" | "arw" | "orf" | "rw2" | "raf" | "pef")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::{SystemTime, UNIX_EPOCH}};

    fn make_temp_dir() -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock before unix epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("mytuiapp-filer-{}", unique));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn supported_extensions_are_detected_case_insensitively() {
        assert!(is_supported_file("photo.dng"));
        assert!(is_supported_file("photo.CR3"));
        assert!(!is_supported_file("photo.jpg"));
        assert!(!is_supported_file("README"));
    }

    #[test]
    fn scan_directory_hides_dotfiles_and_marks_supported_files() {
        let root = make_temp_dir();
        let subdir = root.join("subdir");
        fs::create_dir_all(&subdir).expect("create subdir");
        fs::write(root.join("a.dng"), b"x").expect("create dng");
        fs::write(root.join("z.txt"), b"x").expect("create txt");
        fs::write(root.join(".hidden.dng"), b"x").expect("create hidden");

        let items = scan_directory(&root, false);
        assert!(!items.is_empty());

        let names: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
        assert!(names.iter().any(|n| n == ".."));
        assert!(names.iter().any(|n| n == "subdir/"));
        assert!(names.iter().any(|n| n == "a.dng"));
        assert!(names.iter().any(|n| n == "z.txt"));
        assert!(!names.iter().any(|n| n.starts_with('.') && n != ".."));

        let dng = items.iter().find(|i| i.name == "a.dng").expect("dng item");
        let txt = items.iter().find(|i| i.name == "z.txt").expect("txt item");
        assert!(dng.is_supported);
        assert!(!txt.is_supported);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn scan_directory_hides_parent_entry_at_filesystem_root() {
        let items = scan_directory(Path::new("/"), false);
        assert!(!items.iter().any(|i| i.name == "."));
    }

    #[test]
    fn scan_directory_skips_parent_when_flag_is_true() {
        let root = make_temp_dir();
        fs::write(root.join("file.txt"), b"x").expect("create file");
        
        let items_with_parent = scan_directory(&root, false);
        let items_skip_parent = scan_directory(&root, true);
        
        assert!(items_with_parent.iter().any(|i| i.name == ".."));
        assert!(!items_skip_parent.iter().any(|i| i.name == ".."));
        
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn activate_selected_directory_enters_directory() {
        let root = make_temp_dir();
        let subdir = root.join("subdir");
        fs::create_dir_all(&subdir).expect("create subdir");

        let mut tree = FileTree {
            root: root.clone(),
            items: scan_directory(&root, false),
            selected: 0,
            scroll_offset: 0,
        };
        tree.selected = tree
            .items
            .iter()
            .position(|i| i.path == subdir)
            .expect("subdir exists");

        let action = activate_selected(&mut tree);
        assert_eq!(action, Some(FileAction::EnterDirectory(subdir)));

        let _ = fs::remove_dir_all(root);
    }
}
