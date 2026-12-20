//! Minimal Brick-tier (`<= 64 KiB` gz) demo proving `aprender-present-core` compiles
//! cleanly to `wasm32-unknown-unknown` with zero `wgpu`/`naga` bloat.

use presentar_core::dirty_layout::DirtySubtreeTracker;
use presentar_core::{Canvas, Color, RecordingCanvas, Rect};

/// Record a single deterministic brick frame and return the number of draw commands.
#[must_use]
pub fn record_brick_frame(width: f32, height: f32) -> usize {
    let mut tracker = DirtySubtreeTracker::new(2);
    tracker.mark_dirty(0);

    let mut canvas = RecordingCanvas::new();
    if tracker.is_dirty(0) {
        canvas.fill_rect(Rect::new(0.0, 0.0, width, height), Color::BLACK);
        canvas.fill_rect(
            Rect::new(8.0, 8.0, (width - 16.0).max(0.0), (height - 16.0).max(0.0)),
            Color::WHITE,
        );
    }
    tracker.clear_all();
    canvas.take_commands().len()
}

/// Exported WASM entrypoint for smoke-testing the Brick-tier artifact.
#[no_mangle]
pub extern "C" fn render_frame(width: f32, height: f32) -> u32 {
    record_brick_frame(width, height) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brick_frame_emits_two_draw_commands() {
        assert_eq!(record_brick_frame(320.0, 240.0), 2);
        assert_eq!(render_frame(320.0, 240.0), 2);
    }
}
