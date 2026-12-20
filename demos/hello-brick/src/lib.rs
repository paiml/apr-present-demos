//! Brick-tier (`<= 64 KiB` gz) WASM widget stage powered by `aprender-present-core` + `widget-scene`.
//! Emits real `DrawCommand` JSON into WASM linear memory for zero-stub Canvas2D execution.

use presentar_core::dirty_layout::DirtySubtreeTracker;
use presentar_core::{Canvas, Color, RecordingCanvas, Rect};
use std::cell::RefCell;
use widget_scene::{build_widget_commands, encode_commands_json, WidgetState, WIDGET_SLUGS};

thread_local! {
    static CMD_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Record a single deterministic brick frame and return the number of draw commands.
#[must_use]
pub fn record_brick_frame(width: f32, height: f32) -> usize {
    let mut tracker = DirtySubtreeTracker::new(2);
    tracker.mark_dirty(0);
    let mut canvas = RecordingCanvas::new();
    let _dirty = tracker.is_dirty(0);
    canvas.fill_rect(Rect::new(0.0, 0.0, width, height), Color::BLACK);
    canvas.fill_rect(
        Rect::new(8.0, 8.0, (width - 16.0).max(0.0), (height - 16.0).max(0.0)),
        Color::WHITE,
    );
    tracker.clear_all();
    canvas.take_commands().len()
}

/// Exported WASM entrypoint returning draw command count for a basic brick frame.
#[no_mangle]
pub extern "C" fn render_frame(width: f32, height: f32) -> u32 {
    record_brick_frame(width, height) as u32
}

/// Render any registered widget by `slug_id` (`0..40`) into the WASM command buffer and return byte length.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn render_widget(
    slug_id: u32,
    width: f32,
    height: f32,
    clicks: u32,
    toggled: u32,
    value: f32,
    hover_x: f32,
    hover_y: f32,
) -> u32 {
    let slug = WIDGET_SLUGS
        .get(slug_id as usize)
        .copied()
        .unwrap_or(WIDGET_SLUGS[0]);
    let st = WidgetState {
        clicks,
        toggled: toggled != 0,
        value,
        hover_x,
        hover_y,
    };
    let cmds = build_widget_commands(slug, width, height, st);
    let json = encode_commands_json(&cmds);
    let bytes = json.into_bytes();
    let len = bytes.len() as u32;
    CMD_BUF.with(|b| *b.borrow_mut() = bytes);
    len
}

/// Pointer to the latest JSON `DrawCommand` buffer in WASM linear memory.
#[no_mangle]
pub extern "C" fn cmd_buf_ptr() -> *const u8 {
    CMD_BUF.with(|b| b.borrow().as_ptr())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brick_frame_and_widget_wasm_exports_emit_real_commands() {
        assert_eq!(record_brick_frame(320.0, 240.0), 2);
        assert_eq!(render_frame(320.0, 240.0), 2);
        let len = render_widget(0, 600.0, 240.0, 2, 1, 0.5, 0.5, 0.5);
        assert!(len > 20);
        let ptr = cmd_buf_ptr();
        assert!(!ptr.is_null());
    }
}
