//! Image transformation dispatch (`Rotate`, `Flip`, `Invert`) on [`PaintAppState`].

use crust_core::ImageTransform;

use super::PaintAppState;

/// Human-readable status verb/phrase for each [`ImageTransform`].
const fn transform_label(transform: ImageTransform) -> &'static str {
    match transform {
        ImageTransform::Rotate90Cw => "Rotated 90° CW",
        ImageTransform::Rotate90Ccw => "Rotated 90° CCW",
        ImageTransform::Rotate180 => "Rotated 180°",
        ImageTransform::FlipHorizontal => "Flipped horizontally",
        ImageTransform::FlipVertical => "Flipped vertically",
        ImageTransform::InvertColors => "Inverted colors",
    }
}

impl PaintAppState {
    /// Applies `transform` to the active selection (lifting a stationary selection into a
    /// floating selection on first transform) or, when no selection is active, pushes a
    /// history snapshot and transforms the entire canvas.
    pub(crate) fn apply_transform(&mut self, transform: ImageTransform) {
        self.cancel_stroke();
        let label = transform_label(transform);

        if self.selection.is_some() {
            self.lift_selection_if_stationary();
            let Some(floating) = self.selection.as_mut().and_then(|s| s.floating.as_mut()) else {
                return;
            };
            floating.patch.apply_transform(transform);
            if floating.action != super::clipboard::PASTE_ACTION
                && floating.action != super::clipboard::PLACE_ACTION
            {
                floating.action = label;
            }
            self.update_floating_selection_bounds();
            self.texture_dirty = true;
            self.status_message = format!("{label} (selection)");
            return;
        }

        self.history.push_labeled(&self.canvas, label);
        self.canvas.apply_transform(transform);
        self.texture_dirty = true;
        self.status_message = match transform {
            ImageTransform::Rotate90Cw | ImageTransform::Rotate90Ccw => {
                format!("{label} ({}x{})", self.canvas.width(), self.canvas.height())
            }
            ImageTransform::Rotate180
            | ImageTransform::FlipHorizontal
            | ImageTransform::FlipVertical
            | ImageTransform::InvertColors => label.to_owned(),
        };
    }

    /// Applies `transform` to the active selection, returning `Err(())` if no selection exists.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn apply_selection_transform(
        &mut self,
        transform: ImageTransform,
    ) -> Result<(), ()> {
        if self.selection.is_none() {
            return Err(());
        }
        self.apply_transform(transform);
        Ok(())
    }

    /// Commits pending text/selection overlays and applies `transform` to the entire canvas.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn apply_canvas_transform(&mut self, transform: ImageTransform) {
        self.confirm_text_entry();
        self.commit_floating_selection();
        self.selection = None;
        self.apply_transform(transform);
    }
}
