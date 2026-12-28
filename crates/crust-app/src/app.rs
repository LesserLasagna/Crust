//! Thin `eframe::App` declarative view rendering [`PaintAppState`].

use std::sync::mpsc;

use crust_core::{Color, ImageTransform, ResizeMode};
use eframe::egui;

#[cfg(not(target_arch = "wasm32"))]
use crate::clipboard::ArboardClipboard;
use crate::clipboard::ImageClipboard;
use crate::preferences::{UiTheme, WorkspaceLayout};
use crate::state::{
    ActiveModal, CANCEL_CHORD, COMMANDS, CONFIRM_CHORD, CommandEntry, DECREASE_BRUSH_CHORD,
    INCREASE_BRUSH_CHORD, OmniCommand, PaintAppState, PendingAction, ShortcutCommand,
    chord_command, global_chord_command, menu_parts, omni_bar_menu_parts,
};
use crate::theme;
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
mod selection_handles;
mod settings;
mod text_overlay;
mod timeline;
mod tool_options;
mod viewport;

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

fn focus_btn(ui: &egui::Ui, resp: egui::Response, palette: theme::ThemePalette) -> egui::Response {
    if resp.has_focus() {
        let a11y = theme::active_a11y(ui.ctx());
        theme::paint_focus_ring(ui.painter(), resp.rect, palette, a11y);
    }
    resp
}

fn forge_primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let btn = egui::Button::new(egui::RichText::new(label).color(palette.text_inverse))
        .fill(palette.accent_coral)
        .stroke(egui::Stroke::new(
            theme::HAIRLINE_WIDTH,
            palette.accent_coral,
        ))
        .corner_radius(palette.radius_frame);
    let resp = ui.add(btn);
    focus_btn(ui, resp, palette)
}

fn forge_secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let btn = egui::Button::new(egui::RichText::new(label).color(palette.text))
        .stroke(palette.hairline_stroke())
        .corner_radius(palette.radius_frame);
    let resp = ui.add(btn);
    focus_btn(ui, resp, palette)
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
    checker_texture: Option<(UiTheme, egui::TextureHandle)>,
    /// Snapshot thumbnails of the miniature history timeline.
    timeline_thumbs: timeline::TimelineThumbs,
    last_title: String,
    last_modal_kind: OpenModalKind,
    /// Screen rectangle of the canvas image from the latest frame.
    canvas_rect: Option<egui::Rect>,
    /// Identity of the text entry the `Place Text` overlay showed last frame.
    text_overlay_entry_id: Option<u64>,
    /// Measured screen rectangle of the `Place Text` overlay window from the latest frame.
    text_overlay_rect: Option<egui::Rect>,
    /// Receiver for desktop or `wasm32` update-check worker results.
    update_rx: Option<mpsc::Receiver<UpdateCheckState>>,
    /// Whether a startup background update check should open the modal on completion.
    pending_update_notify: bool,
    /// Receiver for desktop verified self-update installation results.
    #[cfg(not(target_arch = "wasm32"))]
    self_update_rx: Option<mpsc::Receiver<Result<crate::updates::InstalledUpdate, String>>>,
    /// Latest desktop self-update installation outcome, if any.
    #[cfg(not(target_arch = "wasm32"))]
    self_update_status: Option<Result<crate::updates::InstalledUpdate, String>>,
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
        Self::from_state(PaintAppState::default())
    }
}

impl PaintApp {
    /// Builds a [`PaintApp`] directly around `state` without allocating a throwaway default canvas.
    #[must_use]
    fn from_state(state: PaintAppState) -> Self {
        let last_title = state.window_title();
        Self {
            state,
            texture: None,
            texture_error: None,
            checker_texture: None,
            timeline_thumbs: timeline::TimelineThumbs::default(),
            last_title,
            last_modal_kind: OpenModalKind::None,
            canvas_rect: None,
            text_overlay_entry_id: None,
            text_overlay_rect: None,
            update_rx: None,
            pending_update_notify: false,
            #[cfg(not(target_arch = "wasm32"))]
            self_update_rx: None,
            #[cfg(not(target_arch = "wasm32"))]
            self_update_status: None,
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

    /// Creates a new [`PaintApp`] with default state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a [`PaintApp`] from already-loaded preferences and applies its theme to `ctx`.
    fn from_loaded_preferences(
        ctx: &egui::Context,
        prefs: crate::preferences::UserPreferences,
    ) -> Self {
        theme::apply_visual_state(
            ctx,
            theme::AppliedVisualState {
                theme: prefs.theme,
                a11y: prefs.effective_accessibility(),
            },
        );
        #[cfg(not(target_arch = "wasm32"))]
        let mut app = {
            let mut state = PaintAppState::with_preferences(prefs);
            state.set_clipboard_backend(Box::new(ArboardClipboard::default()));
            #[cfg_attr(
                test,
                expect(unused_mut, reason = "api_server is populated only outside tests")
            )]
            let mut app = Self::from_state(state);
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
        let mut app = Self::from_state(PaintAppState::with_preferences(prefs));
        if app.state.preferences.auto_update {
            app.spawn_background_update_check(ctx);
        }
        app
    }

    /// Creates a new [`PaintApp`] and immediately applies the configured theme to `ctx`.
    #[must_use]
    pub fn new_with_ctx(ctx: &egui::Context) -> Self {
        Self::from_loaded_preferences(ctx, crate::preferences::load_user_preferences())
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
        let is_ctrl = |m: &egui::Modifiers| m.command && !m.alt;
        let (copy_pos, cut_pos, paste_pos) = ctx.input(|i| {
            let has_copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            let has_cut = i.events.iter().any(|e| matches!(e, egui::Event::Cut));
            let has_paste = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
            (
                (!has_copy)
                    .then(|| Self::key_down_pos(i, egui::Key::C, is_ctrl))
                    .flatten(),
                (!has_cut)
                    .then(|| Self::key_down_pos(i, egui::Key::X, is_ctrl))
                    .flatten(),
                (!has_paste)
                    .then(|| Self::key_down_pos(i, egui::Key::V, is_ctrl))
                    .flatten(),
            )
        });
        let paste_text = paste_pos
            .and_then(|_| self.state.read_clipboard_text())
            .filter(|text| !text.is_empty())
            .map(|text| text.replace("\r\n", "\n"));
        let mut inserts: Vec<(usize, egui::Event)> = Vec::new();
        if let Some(pos) = copy_pos {
            inserts.push((pos, egui::Event::Copy));
        }
        if let Some(pos) = cut_pos {
            inserts.push((pos, egui::Event::Cut));
        }
        if let (Some(pos), Some(text)) = (paste_pos, paste_text) {
            inserts.push((pos, egui::Event::Paste(text)));
        }
        // Insert from highest index downward so earlier insertions cannot shift later positions.
        inserts.sort_by_key(|a| std::cmp::Reverse(a.0));
        ctx.input_mut(|i| {
            for (pos, event) in inserts {
                i.events.insert(pos, event);
            }
        });
    }

    /// Returns the index of the first non-repeat `key` press whose own modifier
    /// snapshot satisfies `accept`.
    fn key_down_pos(
        i: &egui::InputState,
        key: egui::Key,
        accept: impl Fn(&egui::Modifiers) -> bool,
    ) -> Option<usize> {
        i.events.iter().position(|event| {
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

    /// Whether a non-repeat `key` press whose own modifier snapshot satisfies
    /// `accept` arrived this frame.
    fn key_down_event(
        i: &egui::InputState,
        key: egui::Key,
        accept: impl Fn(&egui::Modifiers) -> bool,
    ) -> bool {
        Self::key_down_pos(i, key, accept).is_some()
    }

    /// Whether `Enter` was freshly pressed (not an auto-repeat of a held key), so
    /// the press that confirmed one overlay cannot also confirm the next.
    fn fresh_enter_pressed(i: &egui::InputState) -> bool {
        Self::key_down_event(i, CONFIRM_CHORD.key, |_| true)
    }

    fn shortcut_from_input(
        &self,
        i: &egui::InputState,
        text_focus: bool,
        text_edit_focused: bool,
    ) -> Option<ShortcutCommand> {
        if Self::key_down_event(i, CANCEL_CHORD.key, |_| true) {
            return Some(ShortcutCommand::CancelOrCloseModal);
        }
        if self.state.modal != ActiveModal::None {
            return None;
        }
        if text_focus {
            let save = |command| matches!(command, ShortcutCommand::Save | ShortcutCommand::SaveAs);
            let undo_redo =
                |command| matches!(command, ShortcutCommand::Undo | ShortcutCommand::Redo);
            return i.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } if !modifiers.alt => {
                    let global = (!text_edit_focused)
                        .then(|| global_chord_command(modifiers.command, modifiers.shift, *key))
                        .flatten()
                        .filter(|&cmd| !(*repeat && cmd == ShortcutCommand::OpenOmniBar));
                    let non_text_undo_redo = (!text_edit_focused)
                        .then(|| chord_command(modifiers.command, modifiers.shift, *key))
                        .flatten()
                        .filter(|&cmd| undo_redo(cmd));
                    global.or(non_text_undo_redo).or_else(|| {
                        self.state
                            .text_entry
                            .is_some()
                            .then(|| chord_command(modifiers.command, modifiers.shift, *key))
                            .flatten()
                            .filter(|&cmd| save(cmd))
                    })
                }
                _ => None,
            });
        }
        i.events.iter().find_map(|event| match event {
            egui::Event::Cut => Some(ShortcutCommand::Cut),
            egui::Event::Copy => Some(ShortcutCommand::Copy),
            egui::Event::Paste(_) | egui::Event::PasteImage(_) => Some(ShortcutCommand::Paste),
            egui::Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } if !modifiers.alt => {
                if let Some(command) = chord_command(modifiers.command, modifiers.shift, *key)
                    .filter(|&cmd| !(*repeat && cmd == ShortcutCommand::OpenOmniBar))
                {
                    return Some(command);
                }
                if !modifiers.command {
                    if *key == CONFIRM_CHORD.key
                        && !*repeat
                        && (!modifiers.shift || self.state.text_entry.is_none())
                    {
                        // A held Enter that ran an Omni Bar command must not also commit,
                        // and Shift+Enter is reserved for multiline newlines while a text draft is open.
                        return Some(ShortcutCommand::ConfirmSelection);
                    }
                    if *key == DECREASE_BRUSH_CHORD.key {
                        return Some(ShortcutCommand::DecreaseBrushSize);
                    }
                    if *key == INCREASE_BRUSH_CHORD.key {
                        return Some(ShortcutCommand::IncreaseBrushSize);
                    }
                }
                None
            }
            _ => None,
        })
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
            let modal_was_open = self.state.modal != ActiveModal::None;
            self.dispatch_shortcut(command);
            // Discard keyboard input up through the Escape that dismissed a modal
            // so earlier events (and Escape itself) never reach uncovered widgets.
            if modal_was_open
                && command == ShortcutCommand::CancelOrCloseModal
                && self.state.modal == ActiveModal::None
            {
                ctx.input_mut(|i| {
                    if let Some(pos) = Self::key_down_pos(i, CANCEL_CHORD.key, |_| true) {
                        let mut idx = 0;
                        i.events.retain(|event| {
                            let cur = idx;
                            idx += 1;
                            if cur > pos {
                                return true;
                            }
                            !matches!(
                                event,
                                egui::Event::Key { pressed: true, .. }
                                    | egui::Event::Text(_)
                                    | egui::Event::Ime(_)
                                    | egui::Event::Copy
                                    | egui::Event::Cut
                                    | egui::Event::Paste(_)
                                    | egui::Event::PasteImage(_)
                            )
                        });
                    }
                });
                // Re-run clipboard translation for post-Escape events when the
                // dismissal uncovered an active Place Text draft.
                if !text_focus && self.state.text_entry.is_some() {
                    self.forward_text_clipboard_events(ctx);
                }
            }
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
                WebIoEvent::Saved {
                    seq,
                    doc_gen,
                    snapshot_hash,
                    name,
                } => {
                    self.state.finish_external_save_checked(
                        seq,
                        doc_gen,
                        snapshot_hash,
                        &name,
                        Ok(()),
                    );
                }
                WebIoEvent::SaveFailed {
                    seq,
                    doc_gen,
                    snapshot_hash,
                    message,
                } => {
                    self.state.finish_external_save_checked(
                        seq,
                        doc_gen,
                        snapshot_hash,
                        "",
                        Err(message),
                    );
                }
                WebIoEvent::SaveCancelled { seq } => {
                    self.state.cancel_external_save_op(seq);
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

    /// Adds the menu item of `command`, named from the command table with right-aligned
    /// shortcut hint, and runs the command through the path shared with its shortcut and Omni Bar.
    fn menu_command(&mut self, ui: &mut egui::Ui, command: OmniCommand, enabled: bool) {
        let (label, hint) = menu_parts(command);
        if chrome::menu_item_with_hint(ui, label, &hint, enabled, None).clicked() {
            self.run_omni_command(command);
            ui.close();
        }
    }

    fn menu_shortcut(&mut self, ui: &mut egui::Ui, command: ShortcutCommand, enabled: bool) {
        self.menu_command(ui, OmniCommand::Shortcut(command), enabled);
    }

    fn ui_file_menu(&mut self, ui: &mut egui::Ui) {
        chrome::quiet_menu_button(ui, "File", |ui| {
            self.menu_shortcut(ui, ShortcutCommand::New, true);
            self.menu_shortcut(ui, ShortcutCommand::Open, true);
            self.menu_command(ui, OmniCommand::PlaceImage, true);
            self.menu_shortcut(ui, ShortcutCommand::Save, true);
            self.menu_shortcut(ui, ShortcutCommand::SaveAs, true);
            #[cfg(not(target_arch = "wasm32"))]
            {
                ui.separator();
                if chrome::menu_item_with_hint(ui, "Quit", "", true, None).clicked() {
                    self.state.request_quit();
                    ui.close();
                }
            }
        });
    }

    fn ui_edit_menu(&mut self, ui: &mut egui::Ui) {
        chrome::quiet_menu_button(ui, "Edit", |ui| {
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
            if chrome::menu_item_with_hint(ui, "Crop to Selection", "", has_selection, None)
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
        chrome::quiet_menu_button(ui, "Image", |ui| {
            let resize = |entry: &&CommandEntry| entry.command == OmniCommand::ResizeCanvas;
            let transforms =
                |entry: &&CommandEntry| matches!(entry.command, OmniCommand::Transform(_));
            for entry in COMMANDS
                .iter()
                .filter(transforms)
                .chain(COMMANDS.iter().filter(resize))
            {
                if chrome::menu_item_with_hint(ui, entry.label, "", true, None).clicked() {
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
        chrome::quiet_menu_button(ui, "View", |ui| {
            for command in [
                ShortcutCommand::ZoomIn,
                ShortcutCommand::ZoomOut,
                ShortcutCommand::ResetZoom,
            ] {
                self.menu_shortcut(ui, command, true);
            }
            ui.separator();
            let (grid_label, grid_hint) =
                menu_parts(OmniCommand::Shortcut(ShortcutCommand::TogglePixelGrid));
            if chrome::menu_item_with_hint(
                ui,
                grid_label,
                &grid_hint,
                true,
                Some(self.state.show_pixel_grid),
            )
            .clicked()
            {
                self.state.toggle_pixel_grid();
                ui.close();
            }
            let (tl_label, tl_hint) = menu_parts(OmniCommand::ToggleHistoryTimeline);
            if chrome::menu_item_with_hint(
                ui,
                tl_label,
                &tl_hint,
                true,
                Some(self.state.show_history_timeline),
            )
            .clicked()
            {
                self.state.toggle_history_timeline();
                ui.close();
            }
            ui.separator();
            let (omni_label, omni_hint) = omni_bar_menu_parts();
            if chrome::menu_item_with_hint(ui, omni_label, &omni_hint, true, None).clicked() {
                self.state.open_omni_bar();
                ui.close();
            }
        });
    }

    fn ui_menu_bar(&mut self, ui: &mut egui::Ui) {
        self.render_top_bar(ui);
    }

    fn ui_tool_panel(&mut self, ui: &mut egui::Ui, active_layout: WorkspaceLayout) {
        match active_layout {
            WorkspaceLayout::ContextualSidebar => self.render_left_sidebar(ui),
            WorkspaceLayout::SlimRailTopStrip => {
                self.render_top_options_strip(ui);
                self.render_slim_tool_rail(ui);
            }
        }
    }

    fn ui_status_bar(&mut self, ui: &mut egui::Ui) {
        self.render_status_bar(ui);
    }

    fn load_checker_texture(
        ctx: &egui::Context,
        active: UiTheme,
    ) -> (UiTheme, egui::TextureHandle) {
        let p = theme::palette_for(active);
        let a = p.ground;
        let b = p.panel;
        let img = egui::ColorImage::from_rgba_unmultiplied(
            [2, 2],
            &[
                a.r(),
                a.g(),
                a.b(),
                0xff,
                b.r(),
                b.g(),
                b.b(),
                0xff,
                b.r(),
                b.g(),
                b.b(),
                0xff,
                a.r(),
                a.g(),
                a.b(),
                0xff,
            ],
        );
        let handle = ctx.load_texture("crust_checker", img, egui::TextureOptions::NEAREST_REPEAT);
        (active, handle)
    }

    pub(super) fn checker_texture(&mut self, ctx: &egui::Context) -> &egui::TextureHandle {
        let active = theme::active_theme(ctx);
        if matches!(&self.checker_texture, Some((t, _)) if *t != active) {
            self.checker_texture = None;
        }
        &self
            .checker_texture
            .get_or_insert_with(|| Self::load_checker_texture(ctx, active))
            .1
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
        let palette = theme::active_palette(painter.ctx());
        let bg = egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.text);
        let fg = egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.viewport);
        let tl = egui::pos2(min_x, min_y);
        let tr = egui::pos2(max_x, min_y);
        let br = egui::pos2(max_x, max_y);
        let bl = egui::pos2(min_x, max_y);
        for (start, end) in [(tl, tr), (tr, br), (bl, br), (tl, bl)] {
            Self::paint_outline_edge(painter, start, end, visible, bg, fg);
        }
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
                let palette = theme::active_palette(ui.ctx());
                ui.colored_label(palette.status_error, msg.as_str());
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
                    PendingAction::RestartForUpdate => {
                        "You have unsaved changes. Save before restarting to apply the update?"
                    }
                    PendingAction::ReloadForUpdate => {
                        "You have unsaved changes. Save before reloading to apply the update?"
                    }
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
                    let palette = theme::active_palette(ui.ctx());
                    ui.colored_label(palette.status_error, msg.as_str());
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
                    let palette = theme::active_palette(ui.ctx());
                    ui.colored_label(palette.status_error, msg.as_str());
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

        let palette = theme::active_palette(ctx);
        let mut brackets_visible = false;
        let window = egui::Window::new(title)
            .frame(palette.modal_frame())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                brackets_visible = !ui.is_sizing_pass() && ui.is_visible();
                let body_acted = self.ui_modal_body(ui, just_opened);
                outcome = self.ui_modal_buttons(ui, enter_pressed && !body_acted);
            });
        if let Some(inner) = &window {
            theme::paint_window_brackets(ctx, &inner.response, brackets_visible, palette);
        }

        self.apply_modal_outcome(outcome);
    }

    /// Renders the full UI tree for one frame (called by `eframe::App::ui` and headless tests).
    pub fn render_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let wanted = match &self.state.modal {
            ActiveModal::Settings(draft) => theme::AppliedVisualState {
                theme: draft.theme,
                a11y: draft.effective_accessibility(),
            },
            _ => theme::AppliedVisualState {
                theme: self.state.preferences.theme,
                a11y: self.state.preferences.effective_accessibility(),
            },
        };
        if theme::applied_visual_state(&ctx) != Some(wanted) {
            theme::apply_visual_state(&ctx, wanted);
            *ui.style_mut() = (*ctx.global_style()).clone();
            ctx.request_repaint();
        }
        self.state
            .set_max_texture_side(ctx.input(|i| u32::try_from(i.max_texture_side).ok()));
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(ref bridge) = self.api_bridge {
            bridge.drain(&mut self.state);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if ctx.input(|i| i.viewport().close_requested())
            && self.state.exit_action == crate::state::ExitAction::None
        {
            if self.state.canvas.is_dirty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.state.request_quit();
            } else {
                self.state.exit_action = crate::state::ExitAction::Quit;
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.pump_web_io(&ctx);
            self.pump_web_clipboard(&ctx);
        }
        self.pump_update_check();
        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);
        self.close_popups_behind_new_modal(&ctx);
        self.ui_menu_bar(ui);
        let active_layout = match &self.state.modal {
            ActiveModal::Settings(draft) => draft.workspace_layout,
            _ => self.state.preferences.workspace_layout,
        };
        self.ui_tool_panel(ui, active_layout);
        self.ui_status_bar(ui);
        let canvas_refreshed = self.sync_texture(&ctx);
        self.ui_history_timeline(ui, canvas_refreshed);
        self.ui_viewport(ui);
        self.ui_text_overlay(&ctx);
        self.ui_modals(&ctx);
        let next_layout = match &self.state.modal {
            ActiveModal::Settings(draft) => draft.workspace_layout,
            _ => self.state.preferences.workspace_layout,
        };
        if next_layout != active_layout {
            ctx.request_repaint();
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.pump_web_io(&ctx);
            self.pump_web_clipboard(&ctx);
        }
        self.pump_update_check();

        let title = self.state.window_title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            #[cfg(target_arch = "wasm32")]
            crate::web::set_document_title(&title);
            self.last_title = title;
        }
        #[cfg(target_arch = "wasm32")]
        if self.state.should_reload_web {
            self.state.should_reload_web = false;
            self.web_io.sync_dirty_guard(false);
            crate::web::reload_page();
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.handle_exit_action(&ctx);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn handle_exit_action(&mut self, ctx: &egui::Context) {
        match self.state.exit_action.clone() {
            crate::state::ExitAction::None => {}
            crate::state::ExitAction::Quit => {
                if let Some(mut server) = self.api_server.take() {
                    server.shutdown();
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            crate::state::ExitAction::Restart(exe_path) => {
                let had_api_server = self.api_server.is_some();
                if let Some(mut server) = self.api_server.take() {
                    server.shutdown();
                }
                match crate::updates::relaunch_executable(&exe_path) {
                    Ok(()) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(err) => {
                        #[cfg(not(test))]
                        if had_api_server {
                            let wake_ctx = ctx.clone();
                            let waker = std::sync::Arc::new(move || wake_ctx.request_repaint());
                            if let Ok((server, bridge)) =
                                crate::api::ApiServerHandle::start_default(Some(waker))
                            {
                                self.api_server = Some(server);
                                self.api_bridge = Some(bridge);
                            }
                        }
                        #[cfg(test)]
                        let _ = had_api_server;
                        self.state.exit_action = crate::state::ExitAction::None;
                        self.state.status_message = format!("Restart failed: {err}");
                    }
                }
            }
        }
    }
}

impl eframe::App for PaintApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render_ui(ui);
    }
}

#[cfg(test)]
#[path = "app/tests/accessibility.rs"]
mod accessibility_tests;
#[cfg(test)]
mod tests;
