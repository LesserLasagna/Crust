//! Thin `eframe::App` declarative view rendering [`PaintAppState`].

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;

use crust_core::{Color, ImageTransform, ResizeMode, Tool};
use eframe::egui;

#[cfg(not(target_arch = "wasm32"))]
use crate::clipboard::ArboardClipboard;
use crate::clipboard::ImageClipboard;
use crate::state::{
    ActiveModal, COMMANDS, CommandEntry, OmniCommand, PaintAppState, PendingAction, PointerButton,
    ShortcutCommand, chord_command, global_chord_command, menu_text,
};
use crate::theme;
#[cfg(not(target_arch = "wasm32"))]
use crate::updates::UpdateCheckState;
#[cfg(target_arch = "wasm32")]
use crate::web_clipboard::{WebClipboardBridge, WebClipboardEvent};
#[cfg(target_arch = "wasm32")]
use crate::web_io::{WebIoBridge, WebIoEvent};

mod chrome;
mod help;
mod omni_bar;
mod pixel_grid;
mod pixel_icons;
mod resize_handles;
mod settings;
mod text_overlay;
mod timeline;

/// Converts a [`Color`] to [`egui::Color32`].
fn to_color32(color: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

/// Converts an [`egui::Color32`] to [`Color`].
fn from_color32(color: egui::Color32) -> Color {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color::rgba(r, g, b, a)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenModalKind {
    None,
    ConfirmUnsaved,
    NewCanvas,
    ResizeCanvas,
    OpenPath,
    PlaceImagePath,
    SaveAsPath,
    About,
    CheckUpdates,
    Settings,
    OmniBar,
}

const fn modal_kind(modal: &ActiveModal) -> OpenModalKind {
    match modal {
        ActiveModal::None => OpenModalKind::None,
        ActiveModal::ConfirmUnsaved { .. } => OpenModalKind::ConfirmUnsaved,
        ActiveModal::NewCanvas { .. } => OpenModalKind::NewCanvas,
        ActiveModal::ResizeCanvas { .. } => OpenModalKind::ResizeCanvas,
        ActiveModal::OpenPath { .. } => OpenModalKind::OpenPath,
        ActiveModal::PlaceImagePath { .. } => OpenModalKind::PlaceImagePath,
        ActiveModal::SaveAsPath { .. } => OpenModalKind::SaveAsPath,
        ActiveModal::About => OpenModalKind::About,
        ActiveModal::CheckUpdates => OpenModalKind::CheckUpdates,
        ActiveModal::Settings(_) => OpenModalKind::Settings,
        ActiveModal::OmniBar(_) => OpenModalKind::OmniBar,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalOutcome {
    None,
    Confirm,
    Discard,
    ResetDefaults,
    Cancel,
}

fn forge_primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(theme::VIEWPORT))
        .fill(theme::ACCENT_CORAL)
        .stroke(egui::Stroke::new(
            theme::HAIRLINE_WIDTH,
            theme::ACCENT_CORAL,
        ))
        .corner_radius(theme::RADIUS_FRAME);
    ui.add(btn)
}

fn forge_secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(theme::TEXT))
        .stroke(theme::hairline_stroke())
        .corner_radius(theme::RADIUS_FRAME);
    ui.add(btn)
}

/// Validates canvas dimensions against the active renderer's `max_texture_side`
/// limit and [`crust_core::MAX_PNG_DIMENSION`], returning `(width, height)` as `usize`.
fn validate_texture_dimensions(
    width: u32,
    height: u32,
    max_texture_side: usize,
) -> Result<(usize, usize), String> {
    if width == 0 || height == 0 {
        return Err("Cannot upload empty canvas texture".to_owned());
    }
    let max_dim = usize::try_from(crust_core::MAX_PNG_DIMENSION).unwrap_or(16_384);
    let limit = max_dim.min(max_texture_side);
    if limit == 0 {
        return Err("Renderer reports an invalid zero texture limit".to_owned());
    }
    let (Ok(w), Ok(h)) = (usize::try_from(width), usize::try_from(height)) else {
        return Err(format!(
            "Canvas {width}x{height} exceeds addressable texture dimensions"
        ));
    };
    if w > limit || h > limit {
        return Err(format!(
            "Canvas {width}x{height} exceeds renderer texture limit ({limit} px)"
        ));
    }
    Ok((w, h))
}

/// Top-level `eframe` application wrapper holding document state and GPU textures.
pub struct PaintApp {
    state: PaintAppState,
    texture: Option<egui::TextureHandle>,
    /// Error recorded when the active canvas exceeds GPU texture upload bounds.
    texture_error: Option<String>,
    checker_texture: Option<egui::TextureHandle>,
    /// Snapshot thumbnails of the miniature history timeline.
    timeline_thumbs: timeline::TimelineThumbs,
    last_title: String,
    theme_applied: bool,
    last_modal_kind: OpenModalKind,
    /// Screen rectangle of the canvas image from the latest frame.
    canvas_rect: Option<egui::Rect>,
    /// Identity of the text entry the `Place Text` overlay showed last frame.
    text_overlay_entry_id: Option<u64>,
    /// Measured screen rectangle of the `Place Text` overlay window from the latest frame.
    text_overlay_rect: Option<egui::Rect>,
    /// Receiver for explicit desktop `Help -> Check for Updates...` worker results.
    #[cfg(not(target_arch = "wasm32"))]
    update_rx: Option<mpsc::Receiver<UpdateCheckState>>,
    /// Embedded loopback `OpenAPI` server lifetime handle (`crust-api`).
    #[cfg(not(target_arch = "wasm32"))]
    api_server: Option<crate::api::ApiServerHandle>,
    /// UI-thread command bridge for the embedded loopback `OpenAPI` server.
    #[cfg(not(target_arch = "wasm32"))]
    api_bridge: Option<crate::api::ApiBridge>,
    /// Non-blocking browser file I/O bridge for `wasm32`.
    #[cfg(target_arch = "wasm32")]
    web_io: WebIoBridge,
    /// Non-blocking browser OS clipboard image bridge for `wasm32`.
    #[cfg(target_arch = "wasm32")]
    web_clipboard: WebClipboardBridge,
}

impl Default for PaintApp {
    fn default() -> Self {
        let state = PaintAppState::default();
        let last_title = state.window_title();
        Self {
            state,
            texture: None,
            texture_error: None,
            checker_texture: None,
            timeline_thumbs: timeline::TimelineThumbs::default(),
            last_title,
            theme_applied: false,
            last_modal_kind: OpenModalKind::None,
            canvas_rect: None,
            text_overlay_entry_id: None,
            text_overlay_rect: None,
            #[cfg(not(target_arch = "wasm32"))]
            update_rx: None,
            #[cfg(not(target_arch = "wasm32"))]
            api_server: None,
            #[cfg(not(target_arch = "wasm32"))]
            api_bridge: None,
            #[cfg(target_arch = "wasm32")]
            web_io: WebIoBridge::default(),
            #[cfg(target_arch = "wasm32")]
            web_clipboard: WebClipboardBridge::default(),
        }
    }
}

impl PaintApp {
    /// Creates a new [`PaintApp`] with default state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new [`PaintApp`] and immediately applies the `forge` theme to `ctx`.
    #[must_use]
    pub fn new_with_ctx(ctx: &egui::Context) -> Self {
        theme::apply_forge_theme(ctx);
        let prefs = crate::preferences::load_user_preferences();
        #[cfg(not(target_arch = "wasm32"))]
        let app = {
            let mut state = PaintAppState::with_preferences(prefs);
            state.set_clipboard_backend(Box::new(ArboardClipboard::default()));
            let last_title = state.window_title();
            #[cfg_attr(
                test,
                expect(unused_mut, reason = "api_server is populated only outside tests")
            )]
            let mut app = Self {
                state,
                last_title,
                theme_applied: true,
                ..Self::default()
            };
            #[cfg(not(test))]
            {
                let wake_ctx = ctx.clone();
                let waker = std::sync::Arc::new(move || wake_ctx.request_repaint());
                match crate::api::ApiServerHandle::start_default(Some(waker)) {
                    Ok((server, bridge)) => {
                        app.api_server = Some(server);
                        app.api_bridge = Some(bridge);
                    }
                    Err(err) => {
                        tracing::warn!("failed to start embedded crust-api server: {err}");
                    }
                }
            }
            app
        };
        #[cfg(target_arch = "wasm32")]
        let app = {
            let state = PaintAppState::with_preferences(prefs);
            let last_title = state.window_title();
            Self {
                state,
                last_title,
                theme_applied: true,
                ..Self::default()
            }
        };
        app
    }

    /// Starts (or replaces) the embedded loopback `OpenAPI` server on this desktop [`PaintApp`]
    /// using an explicit [`crate::api::ApiConfig`] and wiring `ctx.request_repaint()`.
    ///
    /// # Errors
    /// Returns an `io::Error` if binding `127.0.0.1:0` or writing the configured `session.json` fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn start_api_server(
        &mut self,
        ctx: &egui::Context,
        mut config: crate::api::ApiConfig,
    ) -> std::io::Result<&crate::api::SessionInfo> {
        if config.repaint_waker.is_none() {
            let wake_ctx = ctx.clone();
            config.repaint_waker = Some(std::sync::Arc::new(move || wake_ctx.request_repaint()));
        }
        if let Some(mut existing) = self.api_server.take() {
            existing.shutdown();
        }
        self.api_bridge = None;
        let (server, bridge) = crate::api::ApiServerHandle::start(config)?;
        self.api_bridge = Some(bridge);
        let stored = self.api_server.insert(server);
        Ok(stored.session())
    }

    /// Creates a [`PaintApp`] backed by the provided [`ImageClipboard`] backend (for tests).
    #[must_use]
    pub fn with_clipboard(clipboard: Box<dyn ImageClipboard>) -> Self {
        let mut app = Self::default();
        app.state.set_clipboard_backend(clipboard);
        app
    }

    /// Records a texture upload failure once per distinct error and drops any stale handle.
    fn record_texture_error(
        &mut self,
        width: u32,
        height: u32,
        max_texture_side: usize,
        err: String,
    ) {
        if self.texture_error.as_deref() != Some(err.as_str()) {
            tracing::warn!(width, height, max_texture_side, "{err}");
            self.state.status_message.clone_from(&err);
            self.texture_error = Some(err);
        }
        self.texture = None;
        self.state.texture_dirty = false;
    }

    /// Uploads the canvas texture when it is stale, returning `true` when it did.
    fn sync_texture(&mut self, ctx: &egui::Context) -> bool {
        if !self.state.texture_dirty && self.texture.is_some() {
            return false;
        }
        let cw = self.state.canvas.width();
        let ch = self.state.canvas.height();
        let max_texture_side = ctx.input(|i| i.max_texture_side);
        let (w, h) = match validate_texture_dimensions(cw, ch, max_texture_side) {
            Ok(dims) => dims,
            Err(err) => {
                self.record_texture_error(cw, ch, max_texture_side, err);
                return false;
            }
        };
        let rgba = self.state.display_rgba();
        let expected_len = w.checked_mul(h).and_then(|px| px.checked_mul(4));
        if expected_len != Some(rgba.len()) {
            self.record_texture_error(
                cw,
                ch,
                max_texture_side,
                format!("Canvas {cw}x{ch} RGBA buffer length mismatch"),
            );
            return false;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba);
        match &mut self.texture {
            Some(handle) => handle.set(image, egui::TextureOptions::NEAREST),
            None => {
                self.texture =
                    Some(ctx.load_texture("crust_canvas", image, egui::TextureOptions::NEAREST));
            }
        }
        if let Some(prev_err) = self.texture_error.take()
            && self.state.status_message == prev_err
        {
            "Ready".clone_into(&mut self.state.status_message);
        }
        self.state.texture_dirty = false;
        true
    }

    fn forward_text_clipboard_events(&mut self, ctx: &egui::Context) {
        let (want_copy, want_cut, want_paste) = ctx.input(|i| {
            let ctrl = i.modifiers.command;
            let has_copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            let has_cut = i.events.iter().any(|e| matches!(e, egui::Event::Cut));
            let has_paste = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
            (
                ctrl && i.key_pressed(egui::Key::C) && !has_copy,
                ctrl && i.key_pressed(egui::Key::X) && !has_cut,
                ctrl && i.key_pressed(egui::Key::V) && !has_paste,
            )
        });
        if want_copy {
            ctx.input_mut(|i| i.events.push(egui::Event::Copy));
        }
        if want_cut {
            ctx.input_mut(|i| i.events.push(egui::Event::Cut));
        }
        if want_paste
            && let Some(text) = self.state.read_clipboard_text()
            && !text.is_empty()
        {
            let normalized = text.replace("\r\n", "\n");
            ctx.input_mut(|i| i.events.push(egui::Event::Paste(normalized)));
        }
    }

    /// Whether a non-repeat `key` press whose own modifier snapshot satisfies
    /// `accept` arrived this frame.
    fn key_down_event(
        i: &egui::InputState,
        key: egui::Key,
        accept: impl Fn(&egui::Modifiers) -> bool,
    ) -> bool {
        i.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key {
                    key: event_key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if *event_key == key && accept(modifiers)
            )
        })
    }

    /// Whether `Enter` was freshly pressed (not an auto-repeat of a held key), so
    /// the press that confirmed one overlay cannot also confirm the next.
    fn fresh_enter_pressed(i: &egui::InputState) -> bool {
        Self::key_down_event(i, egui::Key::Enter, |_| true)
    }

    fn ctrl_key_pressed(i: &egui::InputState, key: egui::Key) -> bool {
        (i.modifiers.command && i.key_pressed(key)) || Self::key_down_event(i, key, |m| m.command)
    }

    /// Whether `key` was pressed with `Ctrl`/`Cmd` held, `Shift` exactly as
    /// `shift`, and no `Alt`, judged by the modifiers recorded on the key event
    /// itself so a modifier released in the same frame cannot change which chord
    /// is recognized.
    fn exact_chord_pressed(i: &egui::InputState, key: egui::Key, shift: bool) -> bool {
        Self::key_down_event(i, key, |m| m.command && m.shift == shift && !m.alt)
    }

    /// Returns the command of the earliest key press of this frame whose table
    /// chord matches the modifiers recorded on that press and that `accept`
    /// allows, so presses batched into one frame resolve in the order they were
    /// typed and a modifier pressed later cannot turn an earlier key into a chord.
    fn pressed_chord(
        i: &egui::InputState,
        accept: impl Fn(ShortcutCommand) -> bool,
    ) -> Option<ShortcutCommand> {
        i.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => chord_command(modifiers.command, modifiers.shift, *key)
                .filter(|&command| accept(command)),
            _ => None,
        })
    }

    fn shortcut_from_input(
        &self,
        i: &egui::InputState,
        text_focus: bool,
        text_edit_focused: bool,
    ) -> Option<ShortcutCommand> {
        if Self::key_down_event(i, egui::Key::Escape, |_| true) {
            return Some(ShortcutCommand::CancelOrCloseModal);
        }
        if self.state.modal != ActiveModal::None {
            return None;
        }
        let ctrl = i.modifiers.command;
        if !text_edit_focused
            && let Some(command) = global_chord_command(|key| Self::ctrl_key_pressed(i, key))
        {
            return Some(command);
        }
        if !text_edit_focused
            && (Self::exact_chord_pressed(i, egui::Key::K, false)
                || Self::exact_chord_pressed(i, egui::Key::P, true))
        {
            return Some(ShortcutCommand::OpenOmniBar);
        }
        if text_focus {
            // Only the Save chords reach the canvas while its text draft is edited.
            let save = |command| matches!(command, ShortcutCommand::Save | ShortcutCommand::SaveAs);
            return self
                .state
                .text_entry
                .is_some()
                .then(|| Self::pressed_chord(i, save))
                .flatten();
        }
        if let Some(clip_cmd) = i.events.iter().find_map(|event| match event {
            egui::Event::Cut => Some(ShortcutCommand::Cut),
            egui::Event::Copy => Some(ShortcutCommand::Copy),
            egui::Event::Paste(_) | egui::Event::PasteImage(_) => Some(ShortcutCommand::Paste),
            _ => None,
        }) {
            return Some(clip_cmd);
        }
        if let Some(command) = Self::pressed_chord(i, |_| true) {
            return Some(command);
        }
        if ctrl {
            None
        } else if Self::fresh_enter_pressed(i) {
            // A held Enter that ran an Omni Bar command must not also commit.
            Some(ShortcutCommand::ConfirmSelection)
        } else if i.key_pressed(egui::Key::OpenBracket) {
            Some(ShortcutCommand::DecreaseBrushSize)
        } else if i.key_pressed(egui::Key::CloseBracket) {
            Some(ShortcutCommand::IncreaseBrushSize)
        } else {
            None
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let text_focus = ctx.egui_wants_keyboard_input();
        let text_edit_focused = ctx.text_edit_focused();

        if text_focus {
            self.forward_text_clipboard_events(ctx);
        }

        let cmd = ctx.input(|i| self.shortcut_from_input(i, text_focus, text_edit_focused));

        if let Some(command) = cmd {
            self.dispatch_shortcut(command);
        }
    }

    /// Runs `command` through the platform dispatch path shared by keyboard
    /// shortcuts and the Omni Bar (browser save and paste bridges on `wasm32`).
    fn dispatch_shortcut(&mut self, command: ShortcutCommand) {
        #[cfg(not(target_arch = "wasm32"))]
        self.state.handle_shortcut(command);
        #[cfg(target_arch = "wasm32")]
        if self.state.modal == ActiveModal::None {
            match command {
                ShortcutCommand::Save => self.trigger_save(),
                ShortcutCommand::SaveAs => self.trigger_save_as(),
                ShortcutCommand::Paste => {
                    if !self.web_clipboard.take_shortcut_paste_handled() {
                        self.state.handle_shortcut(command);
                    }
                }
                _ => self.state.handle_shortcut(command),
            }
        } else {
            self.state.handle_shortcut(command);
        }
    }

    pub(super) fn trigger_save(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.state.save();
        #[cfg(target_arch = "wasm32")]
        self.state.queue_web_save(
            WebIoBridge::has_fs_access(),
            WebIoBridge::has_retained_handle(),
        );
    }

    #[cfg(target_arch = "wasm32")]
    fn trigger_save_as(&mut self) {
        self.state.queue_web_save_as(WebIoBridge::has_fs_access());
    }

    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            clippy::needless_pass_by_ref_mut,
            reason = "desktop handler mutates state directly; wasm32 queues async read via channel"
        )
    )]
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        if self.state.modal != ActiveModal::None {
            return;
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().cloned());
        let Some(file) = dropped else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let name = file.path().file_name().map_or_else(
                || file.path().display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            match file.bytes() {
                Ok(bytes) => self.state.request_open_dropped_png(name, bytes),
                Err(err) => self.state.status_message = err,
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.web_io.open_dropped(file, ctx);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn pump_web_io(&mut self, ctx: &egui::Context) {
        for event in self.web_io.drain_events() {
            match event {
                WebIoEvent::Opened { name, bytes } => {
                    let _ = self.state.open_png_bytes(&name, &bytes);
                }
                WebIoEvent::Placed {
                    doc_gen,
                    seq,
                    bytes,
                } => {
                    self.state
                        .place_png_bytes_for_generation(doc_gen, seq, &bytes);
                }
                WebIoEvent::PlaceFailed {
                    doc_gen,
                    seq,
                    message,
                } => {
                    self.state.fail_external_place_op(doc_gen, seq, message);
                }
                WebIoEvent::PlaceCancelled { doc_gen, seq } => {
                    self.state.cancel_external_place_op(doc_gen, seq);
                }
                WebIoEvent::DroppedOpened { name, bytes } => {
                    self.state.request_open_dropped_png(name, bytes);
                }
                WebIoEvent::OpenFailed(msg) => {
                    self.state.status_message = msg;
                }
                WebIoEvent::Saved { name } => {
                    self.state.finish_external_save(&name, Ok(()));
                }
                WebIoEvent::SaveFailed(msg) => {
                    self.state.finish_external_save("", Err(msg));
                }
                WebIoEvent::Cancelled => {
                    self.state.cancel_external_file_op();
                }
            }
        }
        while let Some(intent) = self.state.take_web_intent() {
            self.web_io.dispatch(intent, ctx);
        }
        self.web_io.sync_dirty_guard(self.state.canvas.is_dirty());
    }

    #[cfg(target_arch = "wasm32")]
    fn pump_web_clipboard(&mut self, ctx: &egui::Context) {
        let image_paste_enabled =
            self.state.modal == ActiveModal::None && self.state.text_entry.is_none();
        self.web_clipboard.sync(
            ctx,
            image_paste_enabled,
            self.state.document_generation,
            self.state.prefers_local_web_clipboard(),
        );
        for event in self.web_clipboard.drain_events() {
            match event {
                WebClipboardEvent::PasteBytes {
                    seq,
                    doc_gen,
                    bytes,
                } => {
                    if image_paste_enabled {
                        let _ = self
                            .state
                            .finish_web_clipboard_paste_bytes(seq, doc_gen, &bytes);
                    }
                }
                WebClipboardEvent::PasteEmpty { seq, doc_gen } => {
                    if image_paste_enabled {
                        self.state.finish_web_clipboard_paste_empty(seq, doc_gen);
                    }
                }
                WebClipboardEvent::PasteRejected { seq, doc_gen, msg } => {
                    if image_paste_enabled {
                        self.state
                            .finish_web_clipboard_paste_rejected(seq, doc_gen, &msg);
                    }
                }
                WebClipboardEvent::PasteUnavailable { seq, doc_gen, msg } => {
                    if image_paste_enabled {
                        self.state
                            .finish_web_clipboard_paste_error(seq, doc_gen, &msg);
                    }
                }
                WebClipboardEvent::CopyOk { seq } => {
                    self.state.finish_web_clipboard_copy_ok(seq);
                }
                WebClipboardEvent::CopyError { seq, msg } => {
                    self.state.finish_web_clipboard_copy_error(seq, &msg);
                }
            }
        }
        while let Some(intent) = self.state.take_web_clipboard_intent() {
            self.web_clipboard.dispatch(intent, ctx);
        }
    }

    fn menu_button(ui: &mut egui::Ui, label: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
        let popup_key = ui.scope_id().with(("crust_menu_popup_id", label));
        let is_open = ui
            .data(|d| d.get_temp::<egui::Id>(popup_key))
            .is_some_and(|popup_id| egui::Popup::is_id_open(ui.ctx(), popup_id));
        let mut button = egui::Button::new(label);
        if is_open {
            button = button.fill(theme::SURFACE_HOVER).stroke(egui::Stroke::new(
                theme::HAIRLINE_WIDTH,
                theme::ACCENT_LAVENDER,
            ));
        }
        let (resp, _) = egui::containers::menu::MenuButton::from_button(button)
            .config(egui::containers::menu::MenuConfig::new().style(theme::crust_menu_style))
            .ui(ui, add_contents);
        let popup_id = egui::Popup::default_response_id(&resp);
        ui.data_mut(|d| d.insert_temp(popup_key, popup_id));
    }

    /// Adds the menu item of `command`, named from the command table, and runs
    /// the command through the path shared with its shortcut and the Omni Bar.
    fn menu_command(&mut self, ui: &mut egui::Ui, command: OmniCommand, enabled: bool) {
        if ui
            .add_enabled(enabled, egui::Button::new(menu_text(command)))
            .clicked()
        {
            self.run_omni_command(command);
            ui.close();
        }
    }

    fn menu_shortcut(&mut self, ui: &mut egui::Ui, command: ShortcutCommand, enabled: bool) {
        self.menu_command(ui, OmniCommand::Shortcut(command), enabled);
    }

    fn ui_file_menu(&mut self, ui: &mut egui::Ui) {
        Self::menu_button(ui, "File", |ui| {
            self.menu_shortcut(ui, ShortcutCommand::New, true);
            self.menu_shortcut(ui, ShortcutCommand::Open, true);
            self.menu_command(ui, OmniCommand::PlaceImage, true);
            self.menu_shortcut(ui, ShortcutCommand::Save, true);
            self.menu_shortcut(ui, ShortcutCommand::SaveAs, true);
            #[cfg(not(target_arch = "wasm32"))]
            {
                ui.separator();
                if ui.button("Quit").clicked() {
                    self.state.request_quit();
                    ui.close();
                }
            }
        });
    }

    fn ui_edit_menu(&mut self, ui: &mut egui::Ui) {
        Self::menu_button(ui, "Edit", |ui| {
            let can_undo = self.state.history.can_undo();
            self.menu_shortcut(ui, ShortcutCommand::Undo, can_undo);
            let can_redo = self.state.history.can_redo();
            self.menu_shortcut(ui, ShortcutCommand::Redo, can_redo);
            ui.separator();
            let has_selection = self.state.selection.is_some();
            self.menu_shortcut(ui, ShortcutCommand::Cut, has_selection);
            self.menu_shortcut(ui, ShortcutCommand::Copy, true);
            self.menu_shortcut(ui, ShortcutCommand::Paste, true);
            self.menu_shortcut(ui, ShortcutCommand::DeleteSelection, has_selection);
            if ui
                .add_enabled(has_selection, egui::Button::new("Crop to Selection"))
                .clicked()
            {
                self.state.crop_to_selection();
                ui.close();
            }
            ui.separator();
            self.menu_command(ui, OmniCommand::ClearCanvas, true);
            self.menu_command(ui, OmniCommand::ResizeCanvas, true);
            ui.separator();
            self.menu_shortcut(ui, ShortcutCommand::OpenSettings, true);
        });
    }

    fn ui_image_menu(&mut self, ui: &mut egui::Ui) {
        Self::menu_button(ui, "Image", |ui| {
            let resize = |entry: &&CommandEntry| entry.command == OmniCommand::ResizeCanvas;
            let transforms =
                |entry: &&CommandEntry| matches!(entry.command, OmniCommand::Transform(_));
            for entry in COMMANDS
                .iter()
                .filter(transforms)
                .chain(COMMANDS.iter().filter(resize))
            {
                if ui.button(entry.label).clicked() {
                    self.run_omni_command(entry.command);
                    ui.close();
                }
                // One group each for rotations, flips and color operations.
                if matches!(
                    entry.command,
                    OmniCommand::Transform(
                        ImageTransform::Rotate180
                            | ImageTransform::FlipVertical
                            | ImageTransform::InvertColors
                    )
                ) {
                    ui.separator();
                }
            }
        });
    }

    fn ui_view_menu(&mut self, ui: &mut egui::Ui) {
        Self::menu_button(ui, "View", |ui| {
            for command in [
                ShortcutCommand::ZoomIn,
                ShortcutCommand::ZoomOut,
                ShortcutCommand::ResetZoom,
            ] {
                self.menu_shortcut(ui, command, true);
            }
            ui.separator();
            let mut show_grid = self.state.show_pixel_grid;
            let grid = OmniCommand::Shortcut(ShortcutCommand::TogglePixelGrid);
            if ui.checkbox(&mut show_grid, menu_text(grid)).changed() {
                self.state.toggle_pixel_grid();
                ui.close();
            }
            let mut show_timeline = self.state.show_history_timeline;
            let timeline = menu_text(OmniCommand::ToggleHistoryTimeline);
            if ui.checkbox(&mut show_timeline, timeline).changed() {
                self.state.toggle_history_timeline();
                ui.close();
            }
            ui.separator();
            if ui.button("Command Palette... (Ctrl+K)").clicked() {
                self.state.open_omni_bar();
                ui.close();
            }
        });
    }

    fn ui_menu_bar(&mut self, ui: &mut egui::Ui) {
        self.render_top_bar(ui);
    }

    fn ui_tool_panel(&mut self, ui: &mut egui::Ui) {
        self.render_left_sidebar(ui);
    }

    fn ui_status_bar(&mut self, ui: &mut egui::Ui) {
        self.render_status_bar(ui);
    }

    fn checker_texture(&mut self, ctx: &egui::Context) -> &egui::TextureHandle {
        self.checker_texture.get_or_insert_with(|| {
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [2, 2],
                &[
                    0x20, 0x25, 0x38, 0xff, 0x29, 0x2f, 0x44, 0xff, 0x29, 0x2f, 0x44, 0xff, 0x20,
                    0x25, 0x38, 0xff,
                ],
            );
            ctx.load_texture("crust_checker", img, egui::TextureOptions::NEAREST_REPEAT)
        })
    }

    /// Paints one axis-aligned outline edge clipped to `visible` before generating dashes.
    fn paint_outline_edge(
        painter: &egui::Painter,
        start: egui::Pos2,
        end: egui::Pos2,
        visible: egui::Rect,
        bg_stroke: egui::Stroke,
        fg_stroke: egui::Stroke,
    ) {
        let horizontal = (start.y - end.y).abs() <= f32::EPSILON;
        let (coord, perp_min, perp_max, clip_min, clip_max, span_min, span_max) = if horizontal {
            (
                start.y,
                visible.min.y,
                visible.max.y,
                visible.min.x,
                visible.max.x,
                start.x,
                end.x,
            )
        } else {
            (
                start.x,
                visible.min.x,
                visible.max.x,
                visible.min.y,
                visible.max.y,
                start.y,
                end.y,
            )
        };
        if coord < perp_min || coord > perp_max {
            return;
        }
        let a = span_min.max(clip_min);
        let b = span_max.min(clip_max);
        if a >= b {
            return;
        }
        let dash_start = if a > span_min {
            a - (a - span_min).rem_euclid(8.0)
        } else {
            a
        };
        let make = |t| {
            if horizontal {
                egui::pos2(t, coord)
            } else {
                egui::pos2(coord, t)
            }
        };
        painter.line_segment([make(a), make(b)], bg_stroke);
        painter.add(egui::Shape::dashed_line(
            &[make(dash_start), make(b)],
            fg_stroke,
            4.0,
            4.0,
        ));
    }

    /// Paints a dashed outline around the selection or the text placement box.
    fn paint_selection_outline(&self, painter: &egui::Painter, rect: egui::Rect) {
        let Some((sx, sy, sw, sh)) = self
            .state
            .text_entry_outline_rect()
            .or_else(|| self.state.selection_outline_rect())
        else {
            return;
        };
        let clip = painter.clip_rect().intersect(rect);
        if clip.width() <= 0.0 || clip.height() <= 0.0 {
            return;
        }
        let visible = clip.expand(theme::HAIRLINE_WIDTH);
        #[expect(
            clippy::cast_precision_loss,
            reason = "canvas coordinates and selection sizes fit within f32 precision"
        )]
        let (min_x, min_y, max_x, max_y) = (
            (sx as f32).mul_add(self.state.zoom, rect.min.x),
            (sy as f32).mul_add(self.state.zoom, rect.min.y),
            ((sx + i64::from(sw)) as f32).mul_add(self.state.zoom, rect.min.x),
            ((sy + i64::from(sh)) as f32).mul_add(self.state.zoom, rect.min.y),
        );
        let bg = egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::TEXT);
        let fg = egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::VIEWPORT);
        let tl = egui::pos2(min_x, min_y);
        let tr = egui::pos2(max_x, min_y);
        let br = egui::pos2(max_x, max_y);
        let bl = egui::pos2(min_x, max_y);
        for (start, end) in [(tl, tr), (tr, br), (bl, br), (tl, bl)] {
            Self::paint_outline_edge(painter, start, end, visible, bg, fg);
        }
    }

    /// Returns whether `Shift` was held on the pointer-release event that stopped the drag.
    fn drag_stop_shift(response: &egui::Response, fallback: bool) -> bool {
        let stopped_button = [egui::PointerButton::Primary, egui::PointerButton::Secondary]
            .into_iter()
            .find(|&button| response.drag_stopped_by(button));
        let Some(button) = stopped_button else {
            return fallback;
        };
        response.ctx.input(|i| {
            i.events
                .iter()
                .rev()
                .find_map(|event| match event {
                    egui::Event::PointerButton {
                        button: event_button,
                        pressed: false,
                        modifiers,
                        ..
                    } if *event_button == button => Some(modifiers.shift),
                    _ => None,
                })
                .unwrap_or(fallback)
        })
    }

    fn handle_viewport_pointer(&mut self, response: &egui::Response, rect: egui::Rect) {
        if self.state.modal != ActiveModal::None || self.state.resize_drag.is_some() {
            return;
        }
        let shift = response.ctx.input(|i| i.modifiers.shift);
        let drag_stopped = response.drag_stopped();
        let active_shift = if drag_stopped {
            Self::drag_stop_shift(response, shift)
        } else {
            shift
        };
        if self.state.set_shape_constraint(active_shift) {
            response.ctx.request_repaint();
        }
        let point = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
            .and_then(|pos| {
                let rel = pos - rect.min;
                self.state.canvas_point_from_offset(rel.x, rel.y)
            });
        self.state.set_cursor_pos(point);

        if let Some(p) = point {
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.state.begin_stroke(p, PointerButton::Primary);
            } else if response.clicked_by(egui::PointerButton::Primary) {
                if self.state.tool == Tool::Select {
                    if !self.state.selection_contains(p) {
                        self.state.commit_floating_selection();
                    }
                } else {
                    self.state.begin_stroke(p, PointerButton::Primary);
                    self.state.end_stroke();
                }
            } else if response.drag_started_by(egui::PointerButton::Secondary) {
                self.state.begin_stroke(p, PointerButton::Secondary);
            } else if response.clicked_by(egui::PointerButton::Secondary) {
                self.state.begin_stroke(p, PointerButton::Secondary);
                self.state.end_stroke();
            } else if response.dragged() {
                self.state.continue_stroke(p);
            }
        }
        if drag_stopped {
            self.state.end_stroke();
            let _ = self.state.set_shape_constraint(shift);
        }
    }

    fn commit_floating_on_surrounding_click(
        &mut self,
        bg_response: &egui::Response,
        canvas_rect: Option<egui::Rect>,
    ) {
        if self.state.modal == ActiveModal::None
            && self
                .state
                .selection
                .as_ref()
                .is_some_and(|s| s.floating.is_some())
            && self.state.drag.is_none()
            && bg_response.clicked_by(egui::PointerButton::Primary)
            && let Some(rect) = canvas_rect
            && let Some(pos) = bg_response.interact_pointer_pos()
            && !rect.contains(pos)
            && !resize_handles::hits_any_handle(rect, pos)
        {
            self.state.commit_floating_selection();
        }
    }

    fn ui_viewport(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(theme::viewport_panel_frame())
            .show(ui, |ui| {
                let viewport_rect = ui.max_rect();
                let bg_response = ui.interact(
                    viewport_rect,
                    ui.scope_id().with("crust_viewport_bg"),
                    egui::Sense::click(),
                );
                let mut canvas_rect = None;
                egui::ScrollArea::both().show(ui, |ui| {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "canvas dimensions are <= 16_384 and fit exactly in f32"
                    )]
                    let canvas_size = egui::vec2(
                        self.state.canvas.width() as f32 * self.state.zoom,
                        self.state.canvas.height() as f32 * self.state.zoom,
                    );
                    let outer_size = canvas_size
                        + egui::vec2(
                            resize_handles::SCROLL_HANDLE_MARGIN,
                            resize_handles::SCROLL_HANDLE_MARGIN,
                        );
                    let (outer_rect, _) = ui.allocate_exact_size(outer_size, egui::Sense::hover());
                    let rect = egui::Rect::from_min_size(outer_rect.min, canvas_size);
                    let response = ui.interact(
                        rect,
                        ui.scope_id().with("crust_canvas_viewport"),
                        egui::Sense::click_and_drag(),
                    );
                    self.canvas_rect = Some(rect);
                    canvas_rect = Some(rect);

                    let painter = ui.painter_at(rect);
                    let ctx = ui.ctx().clone();
                    let checker_id = self.checker_texture(&ctx).id();
                    let uv = egui::Rect::from_min_max(
                        egui::pos2(0.0, 0.0),
                        (rect.size() / 16.0).to_pos2(),
                    );
                    painter.image(checker_id, rect, uv, egui::Color32::WHITE);

                    if let Some(tex) = &self.texture {
                        painter.image(
                            tex.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    if self.state.pixel_grid_visible() {
                        pixel_grid::paint_pixel_grid(
                            &painter,
                            rect,
                            self.state.zoom,
                            self.state.canvas.width(),
                            self.state.canvas.height(),
                        );
                    }
                    ui.painter().rect_stroke(
                        rect,
                        0.0,
                        theme::hairline_stroke(),
                        egui::StrokeKind::Outside,
                    );

                    self.paint_selection_outline(&painter, rect);
                    self.paint_history_flash(&painter, rect);
                    resize_handles::draw_and_handle_resize_handles(ui, rect, &mut self.state);
                    if self.texture_error.is_none() {
                        self.handle_viewport_pointer(&response, rect);
                    }
                });
                self.commit_floating_on_surrounding_click(&bg_response, canvas_rect);
                if self.texture.is_none()
                    && let Some(err) = &self.texture_error
                {
                    let wrap_width = (viewport_rect.width() - 24.0).max(1.0);
                    let galley = ui.painter().layout(
                        err.clone(),
                        egui::FontId::proportional(14.0),
                        theme::STATUS_ERROR,
                        wrap_width,
                    );
                    let pos = egui::pos2(
                        galley.size().x.mul_add(-0.5, viewport_rect.center().x),
                        galley.size().y.mul_add(-0.5, viewport_rect.center().y),
                    );
                    let bg_rect = egui::Rect::from_min_size(pos, galley.size()).expand(8.0);
                    let vp_painter = ui.painter_at(viewport_rect);
                    vp_painter.rect_filled(bg_rect, theme::RADIUS_FRAME, theme::PANEL);
                    vp_painter.rect_stroke(
                        bg_rect,
                        theme::RADIUS_FRAME,
                        theme::hairline_stroke(),
                        egui::StrokeKind::Outside,
                    );
                    vp_painter.galley(pos, galley, theme::STATUS_ERROR);
                }
            });
    }

    fn ui_resize_canvas_modal_body(&mut self, ui: &mut egui::Ui, just_opened: bool) {
        let mut width_changed = false;
        let mut height_changed = false;
        let mut toggle_lock = None;
        if let ActiveModal::ResizeCanvas {
            width_text,
            height_text,
            mode,
            lock_aspect,
            error,
            ..
        } = &mut self.state.modal
        {
            ui.horizontal(|ui| {
                let label = ui.label("Width:");
                let field = ui.text_edit_singleline(width_text).labelled_by(label.id);
                if just_opened {
                    field.request_focus();
                }
                width_changed = field.changed();
            });
            ui.horizontal(|ui| {
                let label = ui.label("Height:");
                let field = ui.text_edit_singleline(height_text).labelled_by(label.id);
                height_changed = field.changed();
            });
            let mut locked = *lock_aspect;
            if ui.checkbox(&mut locked, "Lock aspect ratio").changed() {
                toggle_lock = Some(locked);
            }
            ui.horizontal(|ui| {
                ui.radio_value(mode, ResizeMode::Crop, "Crop / Extend");
                ui.radio_value(mode, ResizeMode::Stretch, "Stretch (nearest-neighbor)");
            });
            if let Some(msg) = error {
                ui.colored_label(theme::STATUS_ERROR, msg.as_str());
            }
        }
        if let Some(locked) = toggle_lock {
            self.state.set_resize_lock_aspect(locked);
        }
        if width_changed {
            self.state.sync_resize_width();
        } else if height_changed {
            self.state.sync_resize_height();
        }
    }

    fn ui_modal_body(&mut self, ui: &mut egui::Ui, just_opened: bool) -> bool {
        match &mut self.state.modal {
            ActiveModal::ConfirmUnsaved { action } => {
                let prompt = match action {
                    PendingAction::NewCanvas => {
                        "You have unsaved changes. Save before creating a new canvas?"
                    }
                    PendingAction::OpenPath | PendingAction::OpenDropped => {
                        "You have unsaved changes. Save before opening another file?"
                    }
                    PendingAction::Quit => "You have unsaved changes. Save before quitting?",
                };
                ui.label(prompt);
            }
            ActiveModal::NewCanvas {
                width_text,
                height_text,
                error,
            } => {
                ui.horizontal(|ui| {
                    let label = ui.label("Width:");
                    let field = ui.text_edit_singleline(width_text).labelled_by(label.id);
                    if just_opened {
                        field.request_focus();
                    }
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Height:");
                    ui.text_edit_singleline(height_text).labelled_by(label.id);
                });
                if let Some(msg) = error {
                    ui.colored_label(theme::STATUS_ERROR, msg.as_str());
                }
            }
            ActiveModal::ResizeCanvas { .. } => {
                self.ui_resize_canvas_modal_body(ui, just_opened);
            }
            ActiveModal::OpenPath { path_text, error }
            | ActiveModal::PlaceImagePath { path_text, error }
            | ActiveModal::SaveAsPath { path_text, error } => {
                #[cfg(target_arch = "wasm32")]
                let field_label = "PNG filename:";
                #[cfg(not(target_arch = "wasm32"))]
                let field_label = "PNG file path:";
                let label = ui.label(field_label);
                let field = ui.text_edit_singleline(path_text).labelled_by(label.id);
                if just_opened {
                    field.request_focus();
                }
                if let Some(msg) = error {
                    ui.colored_label(theme::STATUS_ERROR, msg.as_str());
                }
            }
            ActiveModal::About => {
                return Self::ui_about_modal_body(ui);
            }
            ActiveModal::CheckUpdates => {
                return self.ui_check_updates_modal_body(ui);
            }
            ActiveModal::Settings(_) => {
                return self.ui_settings_modal_body(ui, just_opened);
            }
            ActiveModal::None | ActiveModal::OmniBar(_) => {}
        }
        false
    }

    fn ui_modal_buttons(&self, ui: &mut egui::Ui, enter_pressed: bool) -> ModalOutcome {
        let is_confirm_unsaved = matches!(self.state.modal, ActiveModal::ConfirmUnsaved { .. });
        let is_info_modal = matches!(
            self.state.modal,
            ActiveModal::About | ActiveModal::CheckUpdates
        );
        let is_settings_modal = matches!(self.state.modal, ActiveModal::Settings(_));
        ui.horizontal_wrapped(|ui| {
            if is_info_modal {
                let close_clicked = forge_primary_button(ui, "Close").clicked();
                if close_clicked || enter_pressed {
                    ModalOutcome::Cancel
                } else {
                    ModalOutcome::None
                }
            } else if is_settings_modal {
                let save_clicked = forge_primary_button(ui, "Save").clicked();
                let reset_clicked = forge_secondary_button(ui, "Reset Defaults").clicked();
                let cancel_clicked = forge_secondary_button(ui, "Cancel").clicked();
                if cancel_clicked {
                    ModalOutcome::Cancel
                } else if reset_clicked {
                    ModalOutcome::ResetDefaults
                } else if save_clicked || enter_pressed {
                    ModalOutcome::Confirm
                } else {
                    ModalOutcome::None
                }
            } else if is_confirm_unsaved {
                let save_clicked = forge_primary_button(ui, "Save").clicked();
                let discard_clicked = forge_secondary_button(ui, "Discard").clicked();
                let cancel_clicked = forge_secondary_button(ui, "Cancel").clicked();
                if cancel_clicked {
                    ModalOutcome::Cancel
                } else if discard_clicked {
                    ModalOutcome::Discard
                } else if save_clicked || enter_pressed {
                    ModalOutcome::Confirm
                } else {
                    ModalOutcome::None
                }
            } else {
                let ok_clicked = forge_primary_button(ui, "OK").clicked();
                let cancel_clicked = forge_secondary_button(ui, "Cancel").clicked();
                if cancel_clicked {
                    ModalOutcome::Cancel
                } else if ok_clicked || enter_pressed {
                    ModalOutcome::Confirm
                } else {
                    ModalOutcome::None
                }
            }
        })
        .inner
    }

    fn apply_modal_outcome(&mut self, outcome: ModalOutcome) {
        match outcome {
            ModalOutcome::None => {}
            ModalOutcome::Cancel => match self.state.modal {
                ActiveModal::ConfirmUnsaved { .. } => self.state.confirm_unsaved_cancel(),
                _ => self.state.close_modal(),
            },
            ModalOutcome::Discard => self.state.confirm_unsaved_discard(),
            ModalOutcome::ResetDefaults => self.state.reset_settings_draft_to_defaults(),
            ModalOutcome::Confirm => match self.state.modal {
                ActiveModal::ConfirmUnsaved { .. } => {
                    #[cfg(not(target_arch = "wasm32"))]
                    self.state.confirm_unsaved_save();
                    #[cfg(target_arch = "wasm32")]
                    self.state.confirm_unsaved_save_web(
                        WebIoBridge::has_fs_access(),
                        WebIoBridge::has_retained_handle(),
                    );
                }
                ActiveModal::NewCanvas { .. } => self.state.confirm_new_canvas(),
                ActiveModal::ResizeCanvas { .. } => self.state.confirm_resize_canvas(),
                ActiveModal::OpenPath { .. } => self.state.confirm_open_path(),
                ActiveModal::PlaceImagePath { .. } => self.state.confirm_place_image_path(),
                ActiveModal::SaveAsPath { .. } => {
                    #[cfg(not(target_arch = "wasm32"))]
                    self.state.confirm_save_as_path();
                    #[cfg(target_arch = "wasm32")]
                    self.state.confirm_web_download_filename();
                }
                ActiveModal::Settings(_) => self.state.confirm_settings(),
                ActiveModal::About | ActiveModal::CheckUpdates => self.state.close_modal(),
                ActiveModal::None | ActiveModal::OmniBar(_) => {}
            },
        }
    }

    /// Closes popups (color picker, menus) before they render when a shortcut, the API
    /// bridge, or a dropped file opened a modal this frame: a popup is its own egui
    /// area, so it would stay interactive behind the modal and could act on this
    /// frame's input.
    fn close_popups_behind_new_modal(&self, ctx: &egui::Context) {
        let kind = modal_kind(&self.state.modal);
        if kind != OpenModalKind::None && kind != self.last_modal_kind {
            egui::Popup::close_all(ctx);
        }
    }

    fn ui_modals(&mut self, ctx: &egui::Context) {
        let kind = modal_kind(&self.state.modal);
        if kind == OpenModalKind::None {
            self.last_modal_kind = OpenModalKind::None;
            return;
        }
        let just_opened = self.last_modal_kind != kind;
        self.last_modal_kind = kind;
        if just_opened {
            // Covers modals opened by this frame's menu or sidebar actions.
            egui::Popup::close_all(ctx);
        }
        if kind == OpenModalKind::OmniBar {
            self.ui_omni_bar(ctx, just_opened);
            return;
        }

        let enter_pressed = !just_opened && ctx.input(Self::fresh_enter_pressed);
        let mut outcome = ModalOutcome::None;

        let title = match &self.state.modal {
            ActiveModal::None | ActiveModal::OmniBar(_) => return,
            ActiveModal::ConfirmUnsaved { .. } => "Unsaved Changes",
            ActiveModal::NewCanvas { .. } => "New Canvas",
            ActiveModal::ResizeCanvas { .. } => "Resize Canvas",
            ActiveModal::OpenPath { .. } => "Open PNG",
            ActiveModal::PlaceImagePath { .. } => "Import / Place Image",
            #[cfg(target_arch = "wasm32")]
            ActiveModal::SaveAsPath { .. } => "Download PNG",
            #[cfg(not(target_arch = "wasm32"))]
            ActiveModal::SaveAsPath { .. } => "Save PNG As",
            ActiveModal::About => "About Crust",
            ActiveModal::CheckUpdates => "Check for Updates",
            ActiveModal::Settings(_) => "Settings",
        };

        egui::Window::new(title)
            .frame(theme::modal_frame())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let body_acted = self.ui_modal_body(ui, just_opened);
                outcome = self.ui_modal_buttons(ui, enter_pressed && !body_acted);
            });

        self.apply_modal_outcome(outcome);
    }

    /// Renders the full UI tree for one frame (called by `eframe::App::ui` and headless tests).
    pub fn render_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.theme_applied {
            theme::apply_forge_theme(&ctx);
            self.theme_applied = true;
        }
        self.state
            .set_max_texture_side(ctx.input(|i| u32::try_from(i.max_texture_side).ok()));
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(ref bridge) = self.api_bridge {
            bridge.drain(&mut self.state);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if ctx.input(|i| i.viewport().close_requested()) && !self.state.should_quit {
            if self.state.canvas.is_dirty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.state.request_quit();
            } else {
                self.state.should_quit = true;
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.pump_web_io(&ctx);
            self.pump_web_clipboard(&ctx);
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.pump_update_check();
        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);
        self.close_popups_behind_new_modal(&ctx);
        self.ui_menu_bar(ui);
        self.ui_tool_panel(ui);
        self.ui_status_bar(ui);
        let canvas_refreshed = self.sync_texture(&ctx);
        self.ui_history_timeline(ui, canvas_refreshed);
        self.ui_viewport(ui);
        self.ui_text_overlay(&ctx);
        self.ui_modals(&ctx);
        #[cfg(target_arch = "wasm32")]
        {
            self.pump_web_io(&ctx);
            self.pump_web_clipboard(&ctx);
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.pump_update_check();

        let title = self.state.window_title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            #[cfg(target_arch = "wasm32")]
            crate::web::set_document_title(&title);
            self.last_title = title;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.state.should_quit {
            if let Some(mut server) = self.api_server.take() {
                server.shutdown();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for PaintApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render_ui(ui);
    }
}

#[cfg(test)]
mod tests;
