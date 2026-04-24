use crate::develop::{DevelopParams, ExportFormat, decode, export, save};
use crate::ui::{
    self, control_panel, export_modal, filer, menu, metadata_modal, preview, settings_modal,
};
use crate::ui::{info_bar::ExifInfo, menu::MenuState};
use color_eyre::eyre::Result;
use crossterm::event::{
    Event,
    EventStream,
    KeyCode,
    KeyEventKind,
    KeyModifiers,
    MouseEventKind,
};
use futures::{FutureExt, StreamExt};
use image::DynamicImage;
use ratatui::DefaultTerminal;
use ratatui::layout::Rect;
use ratatui_image::{
    picker::{Picker, ProtocolType},
    protocol::Protocol,
    thread::{ResizeRequest, ThreadProtocol},
};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    select,
    sync::mpsc::{UnboundedReceiver, UnboundedSender},
};

#[derive(Debug)]
pub enum DevelopMessage {
    Success { result: decode::DecodeResult, source: DevelopSource },
    Saved,
    Exported(PathBuf),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevelopSource {
    /// Initial file load — params should be initialised from the decoded result.
    FileSelect,
    /// Parameter-change redevelop — params are already set by the user.
    ParamChange,
}

/// Commands dispatched from UI modules (menu, control panel) to App.
#[derive(Debug, Clone)]
pub enum AppCommand {
    SaveParams,
    ResetParams,
    RotateClockwise,
    OpenExportModal(ExportFormat),
    ConfirmExport,
    ApplyImageProtocol(ImageProtocolSetting),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneFocus {
    Menu,
    Filer,
    Preview,
    ControlPanel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlTab {
    Params,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomLevel {
    Fit,
    Percent(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageProtocolSetting {
    Auto,
    Halfblocks,
    Sixel,
    Kitty,
    Iterm2,
}

impl ImageProtocolSetting {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Halfblocks,
        Self::Sixel,
        Self::Kitty,
        Self::Iterm2,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Halfblocks => "Halfblocks",
            Self::Sixel => "Sixel",
            Self::Kitty => "Kitty",
            Self::Iterm2 => "iTerm2",
        }
    }

    pub fn effective_protocol(self, detected: ProtocolType) -> ProtocolType {
        match self {
            Self::Auto => detected,
            Self::Halfblocks => ProtocolType::Halfblocks,
            Self::Sixel => ProtocolType::Sixel,
            Self::Kitty => ProtocolType::Kitty,
            Self::Iterm2 => ProtocolType::Iterm2,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Auto => 0,
            Self::Halfblocks => 1,
            Self::Sixel => 2,
            Self::Kitty => 3,
            Self::Iterm2 => 4,
        }
    }
}

pub struct ZoomProtocolCache {
    pub image_revision: u64,
    pub zoom_percent: u16,
    pub content_area: Rect,
    pub anchor_permille: (u16, u16),
    pub protocol: Protocol,
}

#[derive(Debug, Clone)]
pub struct UiState {
    pub focus: PaneFocus,
    pub control_tab: ControlTab,
    pub menu_state: MenuState,
    pub menu_area: Option<Rect>,
    pub frame_area: Option<Rect>,
    pub show_metadata_modal: bool,
    pub show_preview_modal: bool,
    pub show_export_modal: bool,
    pub show_settings_modal: bool,
    pub metadata_scroll: usize,
    pub metadata_search: Option<String>,
    pub zoom: ZoomLevel,
    pub fit_zoom_ratio: Option<u16>,
    pub filer_area: Option<Rect>,
    pub control_panel_area: Option<Rect>,
    pub preview_content_area: Option<Rect>,
    pub preview_zoom_anchor_permille: (u16, u16),
    pub status_message: String,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            focus: PaneFocus::Filer,
            control_tab: ControlTab::Params,
            menu_state: MenuState::default(),
            menu_area: None,
            frame_area: None,
            show_metadata_modal: false,
            show_preview_modal: false,
            show_export_modal: false,
            show_settings_modal: false,
            metadata_scroll: 0,
            metadata_search: None,
            zoom: ZoomLevel::Fit,
            fit_zoom_ratio: None,
            filer_area: None,
            control_panel_area: None,
            preview_content_area: None,
            preview_zoom_anchor_permille: (5000, 5000),
            status_message: "Ready".to_string(),
        }
    }
}

pub struct AppState {
    pub running: bool,
    pub source_path: Option<PathBuf>,
    pub opened_root: PathBuf,
    pub file_tree: filer::FileTree,
    pub selected_file: Option<PathBuf>,
    pub picker: Option<Picker>,
    pub detected_protocol: ProtocolType,
    pub image_protocol: ImageProtocolSetting,
    pub font_size: Option<(u16, u16)>,
    pub raw_image: Option<Arc<DynamicImage>>,
    pub raw_file_bytes: Option<Arc<Vec<u8>>>,
    pub image_revision: u64,
    pub zoom_protocol_cache: Option<ZoomProtocolCache>,
    pub preview_protocol: Option<ThreadProtocol>,
    /// True from the moment a new `preview_protocol` is installed until its first
    /// background resize finishes.  Used by `preview::render` to avoid rendering a blank
    /// frame while the ThreadProtocol's inner is `None` (mid-resize).
    pub fit_transitioning: bool,
    pub exif: Option<ExifInfo>,
    pub metadata: Option<metadata_modal::Metadata>,
    pub params: DevelopParams,
    pub pending_params: Option<DevelopParams>,
    pub developing: bool,
    pub control_panel_state: control_panel::ControlPanelState,
    pub pending_command: Option<AppCommand>,
    pub export_modal_state: export_modal::ExportModalState,
    pub settings_modal_state: settings_modal::SettingsModalState,
    pub ui_state: UiState,
}

impl Default for AppState {
    fn default() -> Self {
        let default_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            running: true,
            source_path: None,
            opened_root: default_root.clone(),
            file_tree: filer::FileTree::default(),
            selected_file: None,
            picker: None,
            detected_protocol: ProtocolType::Halfblocks,
            image_protocol: ImageProtocolSetting::Auto,
            font_size: None,
            raw_image: None,
            raw_file_bytes: None,
            image_revision: 0,
            zoom_protocol_cache: None,
            preview_protocol: None,
            fit_transitioning: false,
            exif: None,
            metadata: None,
            params: DevelopParams::default(),
            pending_params: None,
            developing: false,
            control_panel_state: control_panel::ControlPanelState::new(&DevelopParams::default()),
            pending_command: None,
            export_modal_state: export_modal::ExportModalState::default(),
            settings_modal_state: settings_modal::SettingsModalState::default(),
            ui_state: UiState::default(),
        }
    }
}

pub struct App {
    pub state: AppState,
    event_stream: EventStream,
    picker: Picker,
    tx_resize: UnboundedSender<ResizeRequest>,
    rx_resize: UnboundedReceiver<ResizeRequest>,
    tx_develop: UnboundedSender<DevelopMessage>,
    rx_develop: UnboundedReceiver<DevelopMessage>,
    zoom_task_abort: Option<tokio::task::AbortHandle>,
    tx_zoom: UnboundedSender<ZoomProtocolCache>,
    rx_zoom: UnboundedReceiver<ZoomProtocolCache>,
    tx_debounce: UnboundedSender<()>,
    rx_debounce: UnboundedReceiver<()>,
    debounce_abort: Option<tokio::task::AbortHandle>,
}

impl App {
    pub fn new(
        mut state: AppState,
        picker: Picker,
        tx_resize: UnboundedSender<ResizeRequest>,
        rx_resize: UnboundedReceiver<ResizeRequest>,
        tx_develop: UnboundedSender<DevelopMessage>,
        rx_develop: UnboundedReceiver<DevelopMessage>,
        tx_zoom: UnboundedSender<ZoomProtocolCache>,
        rx_zoom: UnboundedReceiver<ZoomProtocolCache>,
    ) -> Self {
        state.detected_protocol = picker.protocol_type();
        state.settings_modal_state.selected_protocol = state.image_protocol;
        state.picker = Some(picker.clone());
        state.font_size = Some(picker.font_size());
        let (tx_debounce, rx_debounce) = tokio::sync::mpsc::unbounded_channel();
        Self {
            state,
            event_stream: EventStream::new(),
            picker,
            tx_resize,
            rx_resize,
            tx_develop,
            rx_develop,
            zoom_task_abort: None,
            tx_zoom,
            rx_zoom,
            tx_debounce,
            rx_debounce,
            debounce_abort: None,
        }
    }

    pub async fn run(mut self, mut terminal: DefaultTerminal) -> Result<()> {
        if let Some(path) = self.state.selected_file.clone() {
            self.handle_file_action(filer::FileAction::SelectFile(path));
        }
        // Re-initialize filer at opened root to ensure correct state after late binding
        let opened_root = self.state.opened_root.clone();
        let skip_parent = self.state.file_tree.root == opened_root;
        self.state.file_tree.items = filer::scan_directory(&self.state.file_tree.root, skip_parent);

        while self.state.running {
            terminal.draw(|f| ui::render(f, &mut self.state))?;
            self.maybe_trigger_zoom_compute();

            select! {
                Some(event) = self.event_stream.next().fuse() => {
                    self.handle_event(event?)
                }
                Some(request) = self.rx_resize.recv() => {
                    self.handle_resize_request(request)?
                }
                Some(result) = self.rx_develop.recv() => {
                    self.handle_develop_result(result)
                }
                Some(cache) = self.rx_zoom.recv() => {
                    // For Fit mode, accept stale cache (old image_revision) until a newer
                    // one arrives. This allows displaying the previous image while a new
                    // ThreadProtocol is resizing, preventing the dark flash. Zoom mode uses
                    // its own cache validation, but Fit relies on this grace period.
                    let in_fit_mode = matches!(self.state.ui_state.zoom, ZoomLevel::Fit);
                    let acceptable = cache.image_revision == self.state.image_revision || in_fit_mode;
                    if acceptable {
                        self.state.zoom_protocol_cache = Some(cache);
                    }
                }
                Some(()) = self.rx_debounce.recv() => {
                    self.handle_debounce_fired();
                }
            }

            // Process any pending command set by UI modules (menu, etc.)
            if let Some(cmd) = self.state.pending_command.take() {
                self.handle_app_command(cmd);
            }
        }

        Ok(())
    }

    fn handle_event(&mut self, event: Event) {
        if let Event::Key(key) = event {
            if key.kind != KeyEventKind::Press {
                return;
            }

            if matches!(key.code, KeyCode::Char('q'))
                || (matches!(key.code, KeyCode::Char('c'))
                    && key.modifiers.contains(KeyModifiers::CONTROL))
            {
                self.state.running = false;
                return;
            }

            // Ctrl+S: Save params
            if matches!(key.code, KeyCode::Char('s'))
                && key.modifiers.contains(KeyModifiers::CONTROL)
            {
                self.handle_app_command(AppCommand::SaveParams);
                return;
            }

            // Ctrl+R: Rotate +90°
            if matches!(key.code, KeyCode::Char('r'))
                && key.modifiers.contains(KeyModifiers::CONTROL)
            {
                self.handle_app_command(AppCommand::RotateClockwise);
                return;
            }

            match key.code {
                KeyCode::Tab => {
                    self.state.ui_state.focus = next_focus(self.state.ui_state.focus);
                    return;
                }
                KeyCode::BackTab => {
                    self.state.ui_state.focus = prev_focus(self.state.ui_state.focus);
                    return;
                }
                KeyCode::F(1) => {
                    self.state.ui_state.focus = PaneFocus::Menu;
                    return;
                }
                KeyCode::Esc => {
                    self.state.ui_state.show_metadata_modal = false;
                    self.state.ui_state.show_preview_modal = false;
                    self.state.ui_state.show_export_modal = false;
                    self.state.ui_state.show_settings_modal = false;
                    self.state.ui_state.menu_state.open = false;
                    self.state.ui_state.focus = PaneFocus::Preview;
                    return;
                }
                _ => {}
            }
        }

        if let Event::Key(key) = event {
            if key.kind == KeyEventKind::Press {
                match key.code {
                    KeyCode::Char('m') => {
                        let next = !self.state.ui_state.show_metadata_modal;
                        self.state.ui_state.show_metadata_modal = next;
                        if next {
                            self.state.ui_state.show_preview_modal = false;
                            self.state.ui_state.show_export_modal = false;
                            self.state.ui_state.show_settings_modal = false;
                            self.state.ui_state.menu_state.open = false;
                        }
                        return;
                    }
                    KeyCode::Char('p') => {
                        let next = !self.state.ui_state.show_preview_modal;
                        self.state.ui_state.show_preview_modal = next;
                        if next {
                            self.state.ui_state.show_metadata_modal = false;
                            self.state.ui_state.show_export_modal = false;
                            self.state.ui_state.show_settings_modal = false;
                            self.state.ui_state.menu_state.open = false;
                        }
                        return;
                    }
                    _ => {}
                }
            }
        }

        if self.state.ui_state.show_metadata_modal {
            metadata_modal::handle_event(&mut self.state, &event);
            return;
        }

        if self.state.ui_state.show_settings_modal {
            settings_modal::handle_event(&mut self.state, &event);
            return;
        }

        if self.state.ui_state.show_export_modal {
            export_modal::handle_event(&mut self.state, &event);
            return;
        }

        self.update_focus_from_mouse_event(&event);

        if menu::handle_event(&mut self.state, &event) {
            return;
        }

        match self.state.ui_state.focus {
            PaneFocus::Menu => {}
            PaneFocus::Filer => {
                if let Some(action) = filer::handle_event(&mut self.state, &event) {
                    self.handle_file_action(action);
                }
            }
            PaneFocus::Preview => preview::handle_event(&mut self.state, &event),
            PaneFocus::ControlPanel => {
                if let Some(action) = control_panel::handle_event(&mut self.state, &event) {
                    match action {
                        control_panel::ControlPanelAction::RequestDevelop(params) => {
                            self.request_develop(params);
                        }
                    }
                }
            }
        }
    }

    fn update_focus_from_mouse_event(&mut self, event: &Event) {
        let Event::Mouse(mouse) = event else {
            return;
        };

        if !is_focus_switch_mouse_kind(mouse.kind) {
            return;
        }

        if let Some(next_focus) = pane_focus_at_mouse(&self.state, mouse.column, mouse.row) {
            self.state.ui_state.focus = next_focus;
        }
    }

    fn handle_resize_request(&mut self, request: ResizeRequest) -> Result<()> {
        if let Some(protocol) = self.state.preview_protocol.as_mut() {
            if protocol.update_resized_protocol(request.resize_encode()?) {
                // The new protocol's first resize completed. Mark transition complete so
                // render will stop skipping frames and can display the new protocol.
                self.state.fit_transitioning = false;
            }
        }
        Ok(())
    }

    fn handle_develop_result(&mut self, result: DevelopMessage) {
        match result {
            DevelopMessage::Success { result: decoded, source } => {
                if let Some(handle) = self.zoom_task_abort.take() {
                    handle.abort();
                }
                // For initial file load, initialise params from the decoded camera values.
                if source == DevelopSource::FileSelect {
                    self.state.params.exposure = decoded.exposure;
                    self.state.params.highlight_recovery = decoded.highlight_recovery;
                    self.state.params.white_balance = decoded.white_balance.clone();
                    self.state.params.noise_reduction = decoded.noise_reduction;
                    self.state.params.rotation = decoded.rotation;
                    self.state.params.tone_curve = decoded.tone_curve.clone();
                    self.state.params.color_cast_curve = decoded.color_cast_curve.clone();
                    self.state.params.lens_correction = decoded.lens_correction.clone();
                    self.state.control_panel_state =
                        control_panel::ControlPanelState::new(&self.state.params);
                }
                let image = Arc::new(decoded.image);
                // Only update exif/metadata on initial file load; ParamChange
                // returns empty values to avoid the expensive re-read.
                if source == DevelopSource::FileSelect {
                    self.state.exif = Some(decoded.exif);
                    self.state.metadata = Some(metadata_modal::Metadata {
                        entries: decoded.metadata,
                    });
                }
                preview::set_preview_image(
                    &mut self.state,
                    image,
                    &self.picker,
                    self.tx_resize.clone(),
                );
                self.state.ui_state.status_message = "Ready".to_string();
                self.state.developing = false;

                // If params changed while this decode was running, start the next one.
                if let Some(pending) = self.state.pending_params.take() {
                    self.start_develop(pending);
                }
            }
            DevelopMessage::Saved => {
                self.state.ui_state.status_message = "Saved embedded XMP".to_string();
            }
            DevelopMessage::Exported(path) => {
                self.state.ui_state.show_export_modal = false;
                self.state.ui_state.status_message =
                    format!("Exported: {}", path.to_string_lossy());
            }
            DevelopMessage::Error(err) => {
                self.state.ui_state.status_message = format!("Error: {}", err);
                self.state.developing = false;

                // Still retry pending if any.
                if let Some(pending) = self.state.pending_params.take() {
                    self.start_develop(pending);
                }
            }
        }
    }

    fn maybe_trigger_zoom_compute(&mut self) {
        let fit_ratio = self.state.ui_state.fit_zoom_ratio.unwrap_or(100);
        let zoom = match self.state.ui_state.zoom {
            // Keep a fit-sized cache warm so Fit-mode transitions can render the previous
            // image while the new ThreadProtocol is resizing (no background flash).
            ZoomLevel::Fit => fit_ratio,
            ZoomLevel::Percent(p) => p,
        };
        let should_compute = match self.state.ui_state.zoom {
            ZoomLevel::Fit => true,
            ZoomLevel::Percent(_) => zoom > fit_ratio,
        };
        if !should_compute {
            return;
        }
        let content_area = match self.state.ui_state.preview_content_area {
            Some(a) => a,
            None => return,
        };
        if let Some(cache) = &self.state.zoom_protocol_cache {
            if cache.zoom_percent == zoom
                && cache.image_revision == self.state.image_revision
                && cache.content_area == content_area
                && cache.anchor_permille == self.state.ui_state.preview_zoom_anchor_permille
            {
                return;
            }
        }
        self.trigger_zoom_compute(zoom, content_area, self.state.ui_state.preview_zoom_anchor_permille);
    }

    fn trigger_zoom_compute(
        &mut self,
        zoom_percent: u16,
        content_area: Rect,
        anchor_permille: (u16, u16),
    ) {
        let Some(raw_image) = &self.state.raw_image else {
            return;
        };
        let Some(picker) = &self.state.picker else {
            return;
        };
        let Some((font_w, font_h)) = self.state.font_size else {
            return;
        };
        if let Some(handle) = self.zoom_task_abort.take() {
            handle.abort();
        }
        let image = Arc::clone(raw_image);
        let image_revision = self.state.image_revision;
        let picker = picker.clone();
        let tx = self.tx_zoom.clone();
        let join = tokio::spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                preview::build_zoom_protocol(
                    &image,
                    &picker,
                    content_area,
                    zoom_percent,
                    font_w,
                    font_h,
                    anchor_permille,
                )
            })
            .await;
            if let Ok(Some(protocol)) = result {
                let _ = tx.send(ZoomProtocolCache {
                    image_revision,
                    zoom_percent,
                    content_area,
                    anchor_permille,
                    protocol,
                });
            }
        });
        self.zoom_task_abort = Some(join.abort_handle());
    }

    fn handle_file_action(&mut self, action: filer::FileAction) {
        match action {
            filer::FileAction::EnterDirectory(path) => {
                self.state.source_path = Some(path.clone());
                self.state.file_tree.root = path.clone();
                let skip_parent = path == self.state.opened_root;
                self.state.file_tree.items = filer::scan_directory(&path, skip_parent);
                self.state.file_tree.selected = 0;
                self.state.file_tree.scroll_offset = 0;
            }
            filer::FileAction::SelectFile(path) => {
                self.state.selected_file = Some(path.clone());
                self.state.ui_state.status_message = "Processing...".to_string();
                self.state.raw_file_bytes = std::fs::read(&path).ok().map(Arc::new);
                // Cancel any pending debounce — new file takes priority.
                if let Some(handle) = self.debounce_abort.take() {
                    handle.abort();
                }
                self.state.pending_params = None;
                self.state.developing = true;
                let tx = self.tx_develop.clone();
                tokio::spawn(async move {
                    match decode::decode_async(path).await {
                        Ok(result) => {
                            let _ = tx.send(DevelopMessage::Success {
                                result,
                                source: DevelopSource::FileSelect,
                            });
                        }
                        Err(err) => {
                            let _ = tx.send(DevelopMessage::Error(err.to_string()));
                        }
                    }
                });
            }
        }
    }

    /// Schedule a debounced redevelop with new params (150 ms window).
    fn request_develop(&mut self, params: DevelopParams) {
        self.state.pending_params = Some(params);
        self.state.ui_state.status_message = "Processing...".to_string();

        // Abort any previous debounce timer and start a fresh one.
        if let Some(handle) = self.debounce_abort.take() {
            handle.abort();
        }
        let tx = self.tx_debounce.clone();
        let handle = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let _ = tx.send(());
        });
        self.debounce_abort = Some(handle.abort_handle());
    }

    fn handle_debounce_fired(&mut self) {
        if self.state.developing {
            // A decode is already running; pending_params will be picked up when it finishes.
            return;
        }
        if let Some(params) = self.state.pending_params.take() {
            self.start_develop(params);
        }
    }

    fn start_develop(&mut self, params: DevelopParams) {
        let Some(path) = self.state.selected_file.clone() else {
            return;
        };
        let raw_bytes = self.state.raw_file_bytes.clone();
        self.state.developing = true;
        let tx = self.tx_develop.clone();
        tokio::spawn(async move {
            let result = if let Some(raw_bytes) = raw_bytes {
                decode::decode_with_params_from_bytes_async(raw_bytes, params).await
            } else {
                decode::decode_with_params_async(path, params).await
            };
            match result {
                Ok(result) => {
                    let _ = tx.send(DevelopMessage::Success {
                        result,
                        source: DevelopSource::ParamChange,
                    });
                }
                Err(err) => {
                    let _ = tx.send(DevelopMessage::Error(err.to_string()));
                }
            }
        });
    }

    fn apply_image_protocol(&mut self, selection: ImageProtocolSetting) {
        self.state.image_protocol = selection;
        self.state.settings_modal_state.selected_protocol = selection;

        let protocol = selection.effective_protocol(self.state.detected_protocol);
        self.picker.set_protocol_type(protocol);
        self.state.picker = Some(self.picker.clone());

        if let Some(handle) = self.zoom_task_abort.take() {
            handle.abort();
        }
        self.state.zoom_protocol_cache = None;
        self.state.preview_protocol = None;

        if let Some(image) = self.state.raw_image.clone() {
            preview::set_preview_image(
                &mut self.state,
                image,
                &self.picker,
                self.tx_resize.clone(),
            );
        }

        self.state.ui_state.show_settings_modal = false;
        self.state.ui_state.status_message = format!(
            "Protocol: {}",
            match selection {
                ImageProtocolSetting::Auto => {
                    return_auto_label(self.state.detected_protocol)
                }
                _ => selection.label().to_string(),
            }
        );
    }

    fn handle_app_command(&mut self, cmd: AppCommand) {
        match cmd {
            AppCommand::SaveParams => {
                let Some(path) = self.state.selected_file.clone() else {
                    self.state.ui_state.status_message =
                        "Error: no file selected".to_string();
                    return;
                };
                let params = self.state.params.clone();
                let tx = self.tx_develop.clone();
                tokio::spawn(async move {
                    match save::save_params_to_dng_async(path, params).await {
                        Ok(()) => {
                            let _ = tx.send(DevelopMessage::Saved);
                        }
                        Err(e) => {
                            let _ = tx.send(DevelopMessage::Error(format!("Save error: {}", e)));
                        }
                    }
                });
                self.state.ui_state.status_message = "Saving embedded XMP...".to_string();
            }
            AppCommand::ResetParams => {
                let reset = DevelopParams::default();
                self.state.params = reset.clone();
                self.state.control_panel_state =
                    control_panel::ControlPanelState::new(&reset);
                self.request_develop(reset);
            }
            AppCommand::RotateClockwise => {
                if self.state.selected_file.is_none() {
                    self.state.ui_state.status_message =
                        "Error: no file selected".to_string();
                    return;
                }

                let next = (self.state.params.rotation + 1) % 4;
                self.state.params.rotation = next;
                self.request_develop(self.state.params.clone());
                self.state.ui_state.status_message =
                    format!("Rotated to {}°", u16::from(next) * 90);
            }
            AppCommand::OpenExportModal(format) => {
                export_modal::open_for_file(&mut self.state, format);
            }
            AppCommand::ConfirmExport => {
                let Some(raw_path) = self.state.selected_file.clone() else {
                    self.state.ui_state.status_message =
                        "Error: no file selected".to_string();
                    return;
                };

                let mut export_params = self.state.export_modal_state.params.clone();
                export_params.clamp_in_place();
                self.state.export_modal_state.params = export_params.clone();

                let output_path = match export::build_output_path(&export_params) {
                    Ok(path) => path,
                    Err(err) => {
                        self.state.ui_state.status_message =
                            format!("Error: {}", err);
                        return;
                    }
                };

                if output_path.exists() && !export_params.overwrite_confirmed {
                    self.state.ui_state.status_message =
                        "Error: output exists (enable overwrite)".to_string();
                    return;
                }

                let develop_params = self.state.params.clone();
                let tx = self.tx_develop.clone();
                self.state.ui_state.status_message = "Exporting...".to_string();
                tokio::spawn(async move {
                    // Re-decode at full resolution with AHD for export quality.
                    let decoded = match decode::decode_for_export_async(raw_path, develop_params).await {
                        Ok(result) => result,
                        Err(err) => {
                            let _ = tx.send(DevelopMessage::Error(format!("Export decode error: {}", err)));
                            return;
                        }
                    };
                    let image = std::sync::Arc::new(decoded.image);
                    match export::export_image_async(output_path.clone(), image, export_params).await {
                        Ok(()) => {
                            let _ = tx.send(DevelopMessage::Exported(output_path));
                        }
                        Err(err) => {
                            let _ = tx.send(DevelopMessage::Error(format!("Export error: {}", err)));
                        }
                    }
                });
            }
            AppCommand::ApplyImageProtocol(selection) => {
                self.apply_image_protocol(selection);
            }
        }
    }
}

fn return_auto_label(protocol: ProtocolType) -> String {
    format!("Auto ({})", protocol_label(protocol))
}

pub fn protocol_label(protocol: ProtocolType) -> &'static str {
    match protocol {
        ProtocolType::Halfblocks => "Halfblocks",
        ProtocolType::Sixel => "Sixel",
        ProtocolType::Kitty => "Kitty",
        ProtocolType::Iterm2 => "iTerm2",
    }
}

fn next_focus(current: PaneFocus) -> PaneFocus {
    match current {
        PaneFocus::Menu => PaneFocus::Filer,
        PaneFocus::Filer => PaneFocus::Preview,
        PaneFocus::Preview => PaneFocus::ControlPanel,
        PaneFocus::ControlPanel => PaneFocus::Menu,
    }
}

fn prev_focus(current: PaneFocus) -> PaneFocus {
    match current {
        PaneFocus::Menu => PaneFocus::ControlPanel,
        PaneFocus::Filer => PaneFocus::Menu,
        PaneFocus::Preview => PaneFocus::Filer,
        PaneFocus::ControlPanel => PaneFocus::Preview,
    }
}

fn is_focus_switch_mouse_kind(kind: MouseEventKind) -> bool {
    matches!(
        kind,
        MouseEventKind::Down(crossterm::event::MouseButton::Left)
            | MouseEventKind::ScrollUp
            | MouseEventKind::ScrollDown
    )
}

fn pane_focus_at_mouse(state: &AppState, column: u16, row: u16) -> Option<PaneFocus> {
    if menu::is_point_in_menu_ui(state, column, row) {
        return Some(PaneFocus::Menu);
    }

    if state
        .ui_state
        .control_panel_area
        .is_some_and(|area| rect_contains(area, column, row))
    {
        return Some(PaneFocus::ControlPanel);
    }

    if state
        .ui_state
        .filer_area
        .is_some_and(|area| rect_contains(area, column, row))
    {
        return Some(PaneFocus::Filer);
    }

    if state
        .ui_state
        .preview_content_area
        .is_some_and(|area| rect_contains(area, column, row))
    {
        return Some(PaneFocus::Preview);
    }

    None
}

fn rect_contains(rect: Rect, column: u16, row: u16) -> bool {
    let in_x = column >= rect.x && column < rect.x.saturating_add(rect.width);
    let in_y = row >= rect.y && row < rect.y.saturating_add(rect.height);
    in_x && in_y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::develop::{params::ColorCastCurve, WhiteBalance};
    use image::DynamicImage;
    use crossterm::event::{KeyEvent, MouseButton, MouseEventKind};
    use ratatui::layout::Rect;
    use ratatui_image::picker::Picker;
    use tokio::sync::mpsc::unbounded_channel;

    fn make_app() -> App {
        let state = AppState::default();
        let picker = Picker::halfblocks();
        let (tx_resize, rx_resize) = unbounded_channel::<ResizeRequest>();
        let (tx_develop, rx_develop) = unbounded_channel::<DevelopMessage>();
        let (tx_zoom, rx_zoom) = unbounded_channel::<ZoomProtocolCache>();
        App::new(
            state,
            picker,
            tx_resize,
            rx_resize,
            tx_develop,
            rx_develop,
            tx_zoom,
            rx_zoom,
        )
    }

    #[test]
    fn app_state_default_values_are_initialized() {
        let app = AppState::default();
        assert!(app.running);
        assert!(app.source_path.is_none());
        assert!(app.selected_file.is_none());
        assert!(app.raw_image.is_none());
        assert!(app.preview_protocol.is_none());
        assert!(app.exif.is_none());
        assert!(app.metadata.is_none());
        assert_eq!(app.ui_state.focus, PaneFocus::Filer);
        assert_eq!(app.ui_state.control_tab, ControlTab::Params);
        assert_eq!(app.ui_state.zoom, ZoomLevel::Fit);
        assert_eq!(app.ui_state.status_message, "Ready");
        assert!(!app.ui_state.show_preview_modal);
        assert!(!app.ui_state.show_settings_modal);
        assert!(!app.opened_root.as_os_str().is_empty());
    }

    #[test]
    fn apply_image_protocol_updates_picker_and_status() {
        let mut app = make_app();

        app.handle_app_command(AppCommand::ApplyImageProtocol(ImageProtocolSetting::Kitty));

        assert_eq!(app.state.image_protocol, ImageProtocolSetting::Kitty);
        assert_eq!(app.picker.protocol_type(), ProtocolType::Kitty);
        assert_eq!(
            app.state.picker.as_ref().map(Picker::protocol_type),
            Some(ProtocolType::Kitty)
        );
        assert_eq!(app.state.ui_state.status_message, "Protocol: Kitty");
    }

    #[test]
    fn focus_moves_forward() {
        assert_eq!(next_focus(PaneFocus::Menu), PaneFocus::Filer);
        assert_eq!(next_focus(PaneFocus::Filer), PaneFocus::Preview);
        assert_eq!(next_focus(PaneFocus::Preview), PaneFocus::ControlPanel);
        assert_eq!(next_focus(PaneFocus::ControlPanel), PaneFocus::Menu);
    }

    #[test]
    fn focus_moves_backward() {
        assert_eq!(prev_focus(PaneFocus::Menu), PaneFocus::ControlPanel);
        assert_eq!(prev_focus(PaneFocus::ControlPanel), PaneFocus::Preview);
        assert_eq!(prev_focus(PaneFocus::Preview), PaneFocus::Filer);
        assert_eq!(prev_focus(PaneFocus::Filer), PaneFocus::Menu);
    }

    #[test]
    fn focus_switch_mouse_kind_is_limited_to_click_and_scroll() {
        assert!(is_focus_switch_mouse_kind(MouseEventKind::Down(MouseButton::Left)));
        assert!(is_focus_switch_mouse_kind(MouseEventKind::ScrollUp));
        assert!(is_focus_switch_mouse_kind(MouseEventKind::ScrollDown));
        assert!(!is_focus_switch_mouse_kind(MouseEventKind::Moved));
        assert!(!is_focus_switch_mouse_kind(MouseEventKind::Down(MouseButton::Right)));
    }

    #[test]
    fn pane_focus_at_mouse_resolves_priority_order() {
        let mut state = AppState::default();
        state.ui_state.menu_area = Some(Rect::new(0, 0, 40, 1));
        state.ui_state.control_panel_area = Some(Rect::new(20, 1, 20, 10));
        state.ui_state.filer_area = Some(Rect::new(0, 1, 20, 10));
        state.ui_state.preview_content_area = Some(Rect::new(40, 1, 20, 10));

        assert_eq!(pane_focus_at_mouse(&state, 2, 0), Some(PaneFocus::Menu));
        assert_eq!(pane_focus_at_mouse(&state, 22, 3), Some(PaneFocus::ControlPanel));
        assert_eq!(pane_focus_at_mouse(&state, 3, 3), Some(PaneFocus::Filer));
        assert_eq!(pane_focus_at_mouse(&state, 42, 4), Some(PaneFocus::Preview));
    }

    #[test]
    fn file_select_result_reflects_color_cast_curve_into_params() {
        let mut app = make_app();
        let color_cast_curve = ColorCastCurve {
            hue_degrees: [190.0, 170.0, 45.0, 30.0, 20.0],
            amount: [0.4, 0.3, 0.2, 0.1, 0.2],
            saturation: [0.5, 0.4, 0.3, 0.2, 0.1],
            enabled: true,
        };

        app.handle_develop_result(DevelopMessage::Success {
            result: decode::DecodeResult {
                image: DynamicImage::new_rgb8(1, 1),
                exif: ExifInfo::default(),
                metadata: Vec::new(),
                exposure: 0.3,
                highlight_recovery: 2,
                white_balance: WhiteBalance {
                    r: 1.2,
                    g1: 1.0,
                    b: 1.1,
                    g2: 1.0,
                },
                noise_reduction: 20,
                rotation: 2,
                tone_curve: Default::default(),
                color_cast_curve: color_cast_curve.clone(),
                lens_correction: Default::default(),
            },
            source: DevelopSource::FileSelect,
        });

        assert_eq!(app.state.params.color_cast_curve, color_cast_curve);
        assert_eq!(app.state.params.rotation, 2);
    }

    #[tokio::test]
    async fn rotate_command_cycles_rotation() {
        let mut app = make_app();
        app.state.selected_file = Some(PathBuf::from("tests/assets/img.dng"));

        app.handle_app_command(AppCommand::RotateClockwise);
        assert_eq!(app.state.params.rotation, 1);

        app.handle_app_command(AppCommand::RotateClockwise);
        app.handle_app_command(AppCommand::RotateClockwise);
        app.handle_app_command(AppCommand::RotateClockwise);
        assert_eq!(app.state.params.rotation, 0);
    }

    #[tokio::test]
    async fn ctrl_r_shortcut_rotates_image() {
        let mut app = make_app();
        app.state.selected_file = Some(PathBuf::from("tests/assets/img.dng"));

        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('r'),
            KeyModifiers::CONTROL,
        )));

        assert_eq!(app.state.params.rotation, 1);
        assert_eq!(app.state.ui_state.status_message, "Rotated to 90°");
    }
}
