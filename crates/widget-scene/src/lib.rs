//! Shared real `DrawCommand` scene builder for every registered widget in `apr-present-demos`.
//! Both the live WASM stage (`demos/hello-brick`) and the build-time SVG thumbnail generator
//! (`crates/gallery-core`) render the exact same `Vec<DrawCommand>` stream.

use presentar_core::draw::{BoxStyle, DrawCommand, StrokeStyle};
use presentar_core::selection::SelectionBus;
use presentar_core::state_hash::{hash_state_node, StateNode};
use presentar_core::{
    BrickTraceFrame, Color, CornerRadius, MvuController, Point, Rect, TextStyle, TraceMonitorApp,
    TraceMsg,
};
use std::f32::consts::TAU;
use std::fmt::Write as _;

/// Interactive state passed from live pointer/keyboard events into the widget renderer.
#[derive(Clone, Copy)]
pub struct WidgetState {
    pub clicks: u32,
    pub toggled: bool,
    pub value: f32,
    pub hover_x: f32,
    pub hover_y: f32,
}

impl Default for WidgetState {
    fn default() -> Self {
        Self {
            clicks: 0,
            toggled: false,
            value: 0.62,
            hover_x: 0.5,
            hover_y: 0.5,
        }
    }
}

/// Canonical ordered list of all 108 widget slugs (index == WASM `slug_id`).
pub const WIDGET_SLUGS: [&str; 108] = [
    // Featured New MVU Widgets (4)
    "mvu-trace-cockpit",
    "mvu-trace-monitor",
    "mvu-selection-bus",
    "mvu-state-digest",
    // 1. Inputs & Controls (12)
    "button",
    "checkbox",
    "toggle",
    "slider",
    "range-slider",
    "text-input",
    "select",
    "radio-group",
    "stepper",
    "date-picker",
    "color-picker",
    "chip-input",
    // 2. Layout & Navigation (10)
    "column",
    "row",
    "stack",
    "grid",
    "container",
    "tabs",
    "menu",
    "modal",
    "tooltip",
    "split-pane",
    // 3. Data & Cards (10)
    "text",
    "data-card",
    "model-card",
    "stat-tile",
    "data-table",
    "list",
    "tree-view",
    "kv-inspector",
    "diff-viewer",
    "json-tree",
    // 4. Core 2D Charts (10)
    "line-chart",
    "bar-chart",
    "scatter-plot",
    "histogram",
    "donut-chart",
    "area-chart",
    "box-plot",
    "violin-plot",
    "radar-chart",
    "horizon-chart",
    // 5. ML & Statistics (10)
    "confusion-matrix",
    "roc-pr-curve",
    "pca-projection",
    "parallel-coords",
    "loss-curve",
    "calibration-plot",
    "feature-importance",
    "shap-waterfall",
    "embedding-umap",
    "attention-heatmap",
    // 6. Meters & Telemetry (12)
    "progress-bar",
    "sample-window",
    "brick-budget",
    "radial-gauge",
    "sparkline",
    "fps-counter",
    "memory-meter",
    "gpu-utilization",
    "thermal-bar",
    "latency-histogram",
    "throughput-dial",
    "kv-cache-gauge",
    // 7. Graphs & DAGs (10)
    "force-graph",
    "kernel-dag",
    "treemap",
    "sankey-flow",
    "flamegraph",
    "call-tree",
    "dependency-ring",
    "state-machine",
    "contract-graph",
    "execution-timeline",
    // 8. 2D Spatial & Maps (10)
    "choropleth-map",
    "heatmap-grid",
    "contour-plot",
    "vector-field",
    "fluid-vortex-2d",
    "reaction-diffusion",
    "voronoi-cells",
    "hexbin-map",
    "sdf-isolines",
    "lidar-scan-2d",
    // 9. 3D Viewports & Sims (10)
    "orbital-3d",
    "roofline-3d",
    "lorenz-3d",
    "boids-3d",
    "point-cloud-3d",
    "mesh-viewer-3d",
    "voxel-grid-3d",
    "surface-plot-3d",
    "molecule-3d",
    "camera-frustum-3d",
    // 10. Media, RL & Diagnostics (10)
    "waveform",
    "video-surface",
    "fft-spectrum",
    "spectrogram",
    "piano-roll",
    "rl-gridworld",
    "cartpole-sim",
    "log-ring",
    "telemetry-hud",
    "command-palette",
];

/// Compute standard 64-bit FNV-1a digest over `bytes`.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn c_rgb(r: u8, g: u8, b: u8) -> Color {
    Color::rgba(
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    )
}

fn push_rect(cmds: &mut Vec<DrawCommand>, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Color) {
    cmds.push(DrawCommand::Rect {
        bounds: Rect::new(x, y, w, h),
        radius: CornerRadius::uniform(r),
        style: BoxStyle::fill(fill),
    });
}

#[allow(clippy::too_many_arguments)]
fn push_stroke_rect(
    cmds: &mut Vec<DrawCommand>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: Color,
    stroke: Color,
) {
    cmds.push(DrawCommand::Rect {
        bounds: Rect::new(x, y, w, h),
        radius: CornerRadius::uniform(r),
        style: BoxStyle {
            fill: Some(fill),
            stroke: Some(StrokeStyle {
                color: stroke,
                width: 1.5,
                ..StrokeStyle::default()
            }),
            shadow: None,
        },
    });
}

fn push_text(cmds: &mut Vec<DrawCommand>, x: f32, y: f32, size: f32, color: Color, text: String) {
    cmds.push(DrawCommand::Text {
        content: text,
        position: Point::new(x, y),
        style: TextStyle {
            size,
            color,
            ..TextStyle::default()
        },
    });
}

fn push_circle(cmds: &mut Vec<DrawCommand>, cx: f32, cy: f32, r: f32, fill: Color) {
    cmds.push(DrawCommand::filled_circle(Point::new(cx, cy), r, fill));
}

fn push_line(cmds: &mut Vec<DrawCommand>, pts: Vec<Point>, color: Color, width: f32, closed: bool) {
    cmds.push(DrawCommand::Path {
        points: pts,
        closed,
        style: StrokeStyle {
            color,
            width,
            ..StrokeStyle::default()
        },
    });
}

fn palette() -> (Color, Color, Color, Color, Color, Color) {
    (
        c_rgb(11, 18, 32),    // bg
        c_rgb(30, 41, 59),    // panel
        c_rgb(56, 189, 248),  // sky
        c_rgb(52, 211, 153),  // emerald
        c_rgb(251, 191, 36),  // amber
        c_rgb(230, 237, 247), // ink
    )
}

fn render_input_widget(slug: &str, w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, sky, em, amb, ink) = palette();
    let v = st.value.clamp(0.0, 1.0);
    let m = w * 0.1;
    let bw = w - 2.0 * m;
    match slug {
        "button" => {
            let fill = if st.toggled { em } else { sky };
            push_rect(cmds, m, h * 0.34, bw, h * 0.34, 8.0, fill);
            push_text(
                cmds,
                m + 16.0,
                h * 0.56,
                14.0,
                c_rgb(5, 17, 31),
                format!("Click Me ({})", st.clicks),
            );
        }
        "checkbox" => {
            push_stroke_rect(cmds, m, h * 0.36, 28.0, 28.0, 5.0, panel, sky);
            if st.toggled {
                push_line(
                    cmds,
                    vec![
                        Point::new(m + 6.0, h * 0.36 + 14.0),
                        Point::new(m + 12.0, h * 0.36 + 21.0),
                        Point::new(m + 22.0, h * 0.36 + 7.0),
                    ],
                    em,
                    3.0,
                    false,
                );
            }
            push_text(
                cmds,
                m + 40.0,
                h * 0.55,
                13.0,
                ink,
                format!("Checked: {}", st.toggled),
            );
        }
        "toggle" => {
            let track = if st.toggled { em } else { panel };
            push_rect(cmds, m, h * 0.38, 64.0, 30.0, 15.0, track);
            let kx = if st.toggled { m + 48.0 } else { m + 16.0 };
            push_circle(cmds, kx, h * 0.38 + 15.0, 11.0, ink);
            push_text(
                cmds,
                m + 78.0,
                h * 0.56,
                13.0,
                ink,
                format!("State: {}", if st.toggled { "ON" } else { "OFF" }),
            );
        }
        "slider" => {
            push_rect(cmds, m, h * 0.50, bw, 8.0, 4.0, panel);
            push_rect(cmds, m, h * 0.50, bw * v, 8.0, 4.0, sky);
            push_circle(cmds, m + bw * v, h * 0.50 + 4.0, 10.0, em);
            push_text(
                cmds,
                m,
                h * 0.38,
                12.0,
                ink,
                format!("Value: {:.0}%", v * 100.0),
            );
        }
        "text-input" => {
            push_stroke_rect(cmds, m, h * 0.38, bw, 32.0, 6.0, panel, sky);
            let txt = format!("aprender-{}", st.clicks);
            let cx = (m + 10.0 + (txt.len() as f32) * 7.5).min(m + bw - 8.0);
            push_text(cmds, m + 10.0, h * 0.38 + 21.0, 13.0, ink, txt);
            push_rect(cmds, cx, h * 0.38 + 6.0, 2.0, 20.0, 0.0, amb);
        }
        "select" => {
            let opts = ["Canvas2D", "SvgCanvas", "WebGL2", "WebGPU"];
            let idx = (st.clicks as usize) % opts.len();
            push_stroke_rect(cmds, m, h * 0.36, bw, 32.0, 6.0, panel, sky);
            push_text(
                cmds,
                m + 12.0,
                h * 0.36 + 21.0,
                13.0,
                ink,
                format!("Backend: {}", opts[idx]),
            );
            push_text(
                cmds,
                m + bw - 22.0,
                h * 0.36 + 21.0,
                12.0,
                sky,
                "v".to_string(),
            );
        }
        _ => {
            let sel = (st.clicks as usize) % 3;
            for i in 0..3 {
                let y = h * 0.28 + (i as f32) * (h * 0.22);
                push_circle(cmds, m + 12.0, y, 8.0, panel);
                if i == sel {
                    push_circle(cmds, m + 12.0, y, 4.5, em);
                }
                push_text(
                    cmds,
                    m + 28.0,
                    y + 4.0,
                    12.0,
                    ink,
                    format!("Option {}", i + 1),
                );
            }
        }
    }
}

fn render_layout_widget(slug: &str, w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    match slug {
        "column" | "row" | "stack" | "grid" => render_layout_basic(slug, w, h, st, cmds),
        _ => render_layout_overlay(slug, w, h, st, cmds),
    }
}

fn render_layout_basic(slug: &str, w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, sky, em, _, _) = palette();
    let active = (st.clicks as usize) % 3;
    let m = w * 0.08;
    let cw = w - 2.0 * m;
    match slug {
        "column" => {
            for i in 0..3 {
                let fill = if i == active { sky } else { panel };
                push_stroke_rect(
                    cmds,
                    m,
                    h * 0.22 + (i as f32) * (h * 0.22),
                    cw,
                    h * 0.16,
                    4.0,
                    fill,
                    sky,
                );
            }
        }
        "row" => {
            let sw = (cw - 16.0) / 3.0;
            for i in 0..3 {
                let fill = if i == active { em } else { panel };
                push_stroke_rect(
                    cmds,
                    m + (i as f32) * (sw + 8.0),
                    h * 0.28,
                    sw,
                    h * 0.48,
                    4.0,
                    fill,
                    em,
                );
            }
        }
        "stack" => {
            for i in 0..3 {
                let d = (i as f32) * 14.0;
                let fill = if i == active { sky } else { panel };
                push_stroke_rect(
                    cmds,
                    m + d,
                    h * 0.24 + d * 0.6,
                    cw * 0.62,
                    h * 0.42,
                    6.0,
                    fill,
                    sky,
                );
            }
        }
        _ => {
            let gw = (cw - 8.0) / 2.0;
            let gh = (h * 0.56 - 8.0) / 2.0;
            for i in 0..4 {
                let col = if i == (st.clicks as usize) % 4 {
                    em
                } else {
                    panel
                };
                let x = m + ((i % 2) as f32) * (gw + 8.0);
                let y = h * 0.24 + ((i / 2) as f32) * (gh + 8.0);
                push_stroke_rect(cmds, x, y, gw, gh, 4.0, col, sky);
            }
        }
    }
}

fn render_layout_overlay(slug: &str, w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, sky, em, amb, ink) = palette();
    let active = (st.clicks as usize) % 3;
    let m = w * 0.08;
    let cw = w - 2.0 * m;
    match slug {
        "container" => {
            let pad = 10.0 + st.value.clamp(0.0, 1.0) * 14.0;
            push_stroke_rect(cmds, m, h * 0.22, cw, h * 0.58, 8.0, panel, sky);
            push_rect(
                cmds,
                m + pad,
                h * 0.22 + pad,
                (cw - 2.0 * pad).max(8.0),
                (h * 0.58 - 2.0 * pad).max(8.0),
                4.0,
                em,
            );
        }
        "tabs" => {
            let tw = cw / 3.0;
            for i in 0..3 {
                let x = m + (i as f32) * tw;
                let col = if i == active { sky } else { panel };
                push_rect(cmds, x + 2.0, h * 0.24, tw - 4.0, 24.0, 4.0, col);
                push_text(
                    cmds,
                    x + 10.0,
                    h * 0.24 + 16.0,
                    11.0,
                    ink,
                    format!("Tab {}", i + 1),
                );
            }
            push_stroke_rect(cmds, m, h * 0.24 + 28.0, cw, h * 0.38, 4.0, panel, sky);
            push_text(
                cmds,
                m + 12.0,
                h * 0.62,
                12.0,
                ink,
                format!("Active Tab {}", active + 1),
            );
        }
        "menu" => {
            push_rect(cmds, m, h * 0.22, 92.0, 24.0, 5.0, sky);
            push_text(
                cmds,
                m + 10.0,
                h * 0.22 + 16.0,
                11.0,
                c_rgb(5, 17, 31),
                "Actions v".to_string(),
            );
            push_stroke_rect(cmds, m, h * 0.22 + 28.0, 130.0, 56.0, 5.0, panel, sky);
            push_rect(
                cmds,
                m + 4.0,
                h * 0.22 + 32.0 + (active as f32) * 16.0,
                122.0,
                14.0,
                3.0,
                em,
            );
        }
        "modal" => {
            push_rect(cmds, m, h * 0.20, cw, h * 0.64, 6.0, c_rgb(15, 23, 42));
            push_stroke_rect(
                cmds,
                w * 0.20,
                h * 0.26,
                w * 0.60,
                h * 0.50,
                8.0,
                panel,
                amb,
            );
            push_text(
                cmds,
                w * 0.25,
                h * 0.44,
                12.0,
                ink,
                format!("Confirm #{}", st.clicks),
            );
            push_rect(cmds, w * 0.52, h * 0.58, 52.0, 20.0, 4.0, em);
        }
        _ => {
            let tx = m + st.hover_x.clamp(0.1, 0.7) * cw;
            push_rect(cmds, tx, h * 0.28, 104.0, 26.0, 5.0, amb);
            push_text(
                cmds,
                tx + 8.0,
                h * 0.28 + 17.0,
                11.0,
                c_rgb(5, 17, 31),
                format!("Tip {:.0}%", st.value * 100.0),
            );
            push_circle(cmds, tx + 52.0, h * 0.68, 8.0, sky);
        }
    }
}

fn render_data_widget(slug: &str, w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, sky, em, amb, ink) = palette();
    let m = w * 0.08;
    let cw = w - 2.0 * m;
    match slug {
        "text" => {
            push_text(
                cmds,
                m,
                h * 0.40,
                18.0,
                ink,
                format!("Sovereign Brick #{}", st.clicks),
            );
            push_text(
                cmds,
                m,
                h * 0.62,
                12.0,
                sky,
                "Deterministic Canvas2D + SVG".to_string(),
            );
        }
        "data-card" => {
            push_stroke_rect(cmds, m, h * 0.22, cw, h * 0.58, 8.0, panel, sky);
            push_text(
                cmds,
                m + 12.0,
                h * 0.42,
                11.0,
                sky,
                "Throughput".to_string(),
            );
            push_text(
                cmds,
                m + 12.0,
                h * 0.64,
                18.0,
                em,
                format!("{:.1} tok/s", 142.0 + (st.clicks as f32) * 3.5),
            );
        }
        "model-card" => {
            push_stroke_rect(cmds, m, h * 0.22, cw, h * 0.58, 8.0, panel, em);
            push_text(
                cmds,
                m + 12.0,
                h * 0.42,
                13.0,
                ink,
                "Qwen4-35B-A3B".to_string(),
            );
            push_text(
                cmds,
                m + 12.0,
                h * 0.60,
                11.0,
                amb,
                format!("IQ4_XS · {:.0}% GPU", st.value * 100.0),
            );
        }
        "stat-tile" => {
            push_stroke_rect(cmds, m, h * 0.24, cw, h * 0.54, 8.0, panel, amb);
            push_text(
                cmds,
                m + 12.0,
                h * 0.46,
                16.0,
                ink,
                format!("{:.1} ms", 4.2 + st.value * 6.0),
            );
            push_line(
                cmds,
                vec![
                    Point::new(m + 12.0, h * 0.68),
                    Point::new(m + cw * 0.35, h * 0.58),
                    Point::new(m + cw * 0.65, h * 0.64),
                    Point::new(m + cw - 12.0, h * 0.50),
                ],
                em,
                2.0,
                false,
            );
        }
        "data-table" => {
            push_stroke_rect(cmds, m, h * 0.20, cw, h * 0.64, 4.0, panel, sky);
            let hi = (st.clicks as usize) % 3;
            for r in 0..3 {
                let y = h * 0.36 + (r as f32) * (h * 0.16);
                if r == hi {
                    push_rect(
                        cmds,
                        m + 2.0,
                        y - 10.0,
                        cw - 4.0,
                        h * 0.14,
                        2.0,
                        c_rgb(14, 116, 144),
                    );
                }
                push_text(
                    cmds,
                    m + 10.0,
                    y,
                    11.0,
                    ink,
                    format!("row-{}   {:.2}ms", r + 1, 1.2 + (r as f32)),
                );
            }
        }
        _ => {
            let offset = st.clicks % 20;
            for i in 0..4 {
                let y = h * 0.24 + (i as f32) * (h * 0.15);
                push_rect(cmds, m, y, cw, h * 0.11, 3.0, panel);
                push_text(
                    cmds,
                    m + 8.0,
                    y + 11.0,
                    10.0,
                    ink,
                    format!("Virtual Item #{}", offset + i + 1),
                );
            }
        }
    }
}

fn render_chart_widget(slug: &str, w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, sky, em, amb, ink) = palette();
    let v = st.value.clamp(0.1, 1.0);
    let m = w * 0.10;
    let cw = w - 2.0 * m;
    let base = h * 0.80;
    match slug {
        "line-chart" => {
            let ys = [0.55, 0.25, 0.45, 0.15 * v + 0.1, 0.35, 0.20];
            let pts: Vec<Point> = ys
                .iter()
                .enumerate()
                .map(|(i, y)| Point::new(m + (i as f32) * (cw / 5.0), h * (0.20 + y * 0.60)))
                .collect();
            push_line(cmds, pts.clone(), sky, 2.5, false);
            let hi = ((st.hover_x.clamp(0.0, 0.99) * 6.0) as usize).min(5);
            push_circle(cmds, pts[hi].x, pts[hi].y, 5.0, em);
        }
        "bar-chart" => {
            let vals = [0.45, 0.78 * v + 0.1, 0.60, 0.92 * v, 0.52];
            let bw = cw / 6.5;
            for (i, &val) in vals.iter().enumerate() {
                let bh = (h * 0.55) * val.clamp(0.1, 1.0);
                let col = if i == (st.clicks as usize) % 5 {
                    em
                } else {
                    sky
                };
                push_rect(
                    cmds,
                    m + (i as f32) * (bw * 1.25),
                    base - bh,
                    bw,
                    bh,
                    3.0,
                    col,
                );
            }
        }
        "scatter-plot" => {
            for i in 0..9 {
                let fi = i as f32;
                let px = m + ((fi * 0.11 + v * 0.15) % 0.95) * cw;
                let py = h * 0.24 + (((fi * 0.37 + st.hover_y * 0.2) % 0.85) * h * 0.55);
                push_circle(cmds, px, py, 4.5, if i % 2 == 0 { sky } else { amb });
            }
        }
        "histogram" => {
            let bins = [0.20, 0.45, 0.85 * v + 0.1, 0.95 * v, 0.65, 0.35, 0.18];
            let bw = cw / 7.5;
            for (i, &b) in bins.iter().enumerate() {
                let bh = (h * 0.56) * b.clamp(0.08, 1.0);
                push_rect(
                    cmds,
                    m + (i as f32) * (bw * 1.06),
                    base - bh,
                    bw,
                    bh,
                    1.0,
                    em,
                );
            }
        }
        "donut-chart" => {
            let (cx, cy, r) = (w * 0.5, h * 0.52, h.min(w) * 0.32);
            let split = TAU * v.clamp(0.15, 0.85);
            cmds.push(DrawCommand::Arc {
                center: Point::new(cx, cy),
                radius: r,
                start_angle: 0.0,
                end_angle: split,
                color: sky,
            });
            cmds.push(DrawCommand::Arc {
                center: Point::new(cx, cy),
                radius: r,
                start_angle: split,
                end_angle: TAU,
                color: em,
            });
            push_circle(cmds, cx, cy, r * 0.55, c_rgb(11, 18, 32));
            push_text(
                cmds,
                cx - 16.0,
                cy + 4.0,
                12.0,
                ink,
                format!("{:.0}%", v * 100.0),
            );
        }
        "confusion-matrix" => {
            let cs = (h * 0.26).min(cw * 0.32);
            let ox = w * 0.5 - cs;
            let cols = [em, panel, amb, sky];
            for i in 0..4 {
                let x = ox + ((i % 2) as f32) * (cs + 4.0);
                let y = h * 0.24 + ((i / 2) as f32) * (cs + 4.0);
                push_rect(
                    cmds,
                    x,
                    y,
                    cs,
                    cs,
                    4.0,
                    cols[(i + (st.clicks as usize)) % 4],
                );
            }
        }
        "roc-pr-curve" => {
            push_line(
                cmds,
                vec![Point::new(m, base), Point::new(m + cw, h * 0.22)],
                panel,
                1.5,
                false,
            );
            push_line(
                cmds,
                vec![
                    Point::new(m, base),
                    Point::new(m + cw * 0.15, h * (0.48 - v * 0.20)),
                    Point::new(m + cw * 0.45, h * 0.28),
                    Point::new(m + cw, h * 0.22),
                ],
                amb,
                2.5,
                false,
            );
        }
        _ => {
            for i in 0..8 {
                let a = (i as f32) * 0.8 + v * 2.0;
                let px = w * 0.5 + a.cos() * (cw * 0.28);
                let py = h * 0.52 + a.sin() * (h * 0.24);
                push_circle(cmds, px, py, 5.0, if i < 4 { sky } else { em });
            }
        }
    }
}

fn render_telemetry_3d_widget(
    slug: &str,
    w: f32,
    h: f32,
    st: WidgetState,
    cmds: &mut Vec<DrawCommand>,
) {
    let (_, panel, sky, em, amb, ink) = palette();
    let v = st.value.clamp(0.05, 1.0);
    let m = w * 0.10;
    let cw = w - 2.0 * m;
    match slug {
        "progress-bar" => {
            push_rect(cmds, m, h * 0.46, cw, 18.0, 9.0, panel);
            push_rect(cmds, m, h * 0.46, cw * v, 18.0, 9.0, em);
            push_text(
                cmds,
                m,
                h * 0.38,
                12.0,
                ink,
                format!("Progress {:.0}%", v * 100.0),
            );
        }
        "sample-window" => {
            let pts: Vec<Point> = (0..10)
                .map(|i| {
                    let x = m + (i as f32) * (cw / 9.0);
                    let y = h * 0.52 + ((i as f32 * 0.9 + v * 4.0).sin()) * (h * 0.22);
                    Point::new(x, y)
                })
                .collect();
            push_line(cmds, pts, em, 2.2, false);
        }
        "brick-budget" => {
            let ms = 16.0 * v;
            push_rect(cmds, m, h * 0.46, cw, 16.0, 4.0, panel);
            push_rect(
                cmds,
                m,
                h * 0.46,
                cw * v,
                16.0,
                4.0,
                if ms > 12.0 { amb } else { em },
            );
            push_text(cmds, m, h * 0.38, 12.0, ink, format!("{ms:.1} / 16.0 ms"));
        }
        "force-graph" | "kernel-dag" => {
            let n = [
                Point::new(m + cw * 0.15, h * 0.55),
                Point::new(m + cw * 0.50, h * (0.30 + v * 0.15)),
                Point::new(m + cw * 0.85, h * 0.58),
            ];
            push_line(
                cmds,
                vec![n[0], n[1], n[2]],
                sky,
                2.0,
                slug == "force-graph",
            );
            push_circle(cmds, n[0].x, n[0].y, 9.0, sky);
            push_circle(cmds, n[1].x, n[1].y, 9.0, em);
            push_circle(cmds, n[2].x, n[2].y, 9.0, amb);
        }
        "choropleth-map" | "heatmap-grid" => {
            let cols = [c_rgb(2, 132, 199), sky, em, amb];
            let gw = cw / 4.0;
            let gh = h * 0.26;
            for i in 0..8 {
                let x = m + ((i % 4) as f32) * gw;
                let y = h * 0.26 + ((i / 4) as f32) * gh;
                let ci = (i + (st.clicks as usize) + usize::from(slug == "heatmap-grid")) % 4;
                push_rect(cmds, x + 2.0, y + 2.0, gw - 4.0, gh - 4.0, 3.0, cols[ci]);
            }
        }
        "orbital-3d" => {
            let (cx, cy, r) = (w * 0.5, h * 0.52, h.min(w) * 0.28);
            let ang = v * TAU;
            let pts: Vec<Point> = (0..4)
                .map(|i| {
                    let a = ang + (i as f32) * (TAU * 0.25);
                    Point::new(cx + a.cos() * r, cy + a.sin() * (r * 0.55))
                })
                .collect();
            push_line(cmds, pts.clone(), sky, 2.2, true);
            for p in &pts {
                push_line(
                    cmds,
                    vec![*p, Point::new(p.x, p.y - r * 0.55)],
                    em,
                    1.8,
                    false,
                );
            }
            push_circle(cmds, cx, cy, 4.0, amb);
        }
        "waveform" => {
            for i in 0..14 {
                let amp = (((i as f32) * 0.7 + v * 5.0).sin().abs()) * (h * 0.28) + 4.0;
                let x = m + (i as f32) * (cw / 14.0);
                push_rect(
                    cmds,
                    x,
                    h * 0.52 - amp,
                    (cw / 18.0).max(2.0),
                    amp * 2.0,
                    2.0,
                    em,
                );
            }
        }
        _ => {
            push_stroke_rect(cmds, m, h * 0.22, cw, h * 0.58, 6.0, panel, sky);
            let cx = w * 0.5;
            let cy = h * 0.51;
            if st.toggled {
                push_rect(cmds, cx - 10.0, cy - 12.0, 7.0, 24.0, 2.0, em);
                push_rect(cmds, cx + 3.0, cy - 12.0, 7.0, 24.0, 2.0, em);
            } else {
                push_line(
                    cmds,
                    vec![
                        Point::new(cx - 8.0, cy - 12.0),
                        Point::new(cx + 12.0, cy),
                        Point::new(cx - 8.0, cy + 12.0),
                    ],
                    em,
                    2.5,
                    true,
                );
            }
        }
    }
}

fn render_extra_widget(slug: &str, w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, sky, em, amb, ink) = palette();
    let hash = (fnv1a_64(slug.as_bytes()) & 0xff) as f32 / 255.0;
    let v = st.value.clamp(0.08, 1.0);
    let m = w * 0.09;
    let cw = w - 2.0 * m;
    let mode = (fnv1a_64(slug.as_bytes()) % 5) as usize;
    match mode {
        0 => {
            // Parameterized multi-bar / spectrum / flamegraph / importance archetype
            let n = 6 + (st.clicks as usize % 3);
            let bw = cw / (n as f32 * 1.2);
            for i in 0..n {
                let fi = i as f32;
                let frac = (((fi * 0.7 + hash * 5.0 + v * 3.0).sin().abs()) * 0.7 + 0.15).min(0.95);
                let bh = h * 0.56 * frac;
                let col = if i % 3 == 0 {
                    em
                } else if i % 3 == 1 {
                    sky
                } else {
                    amb
                };
                push_rect(cmds, m + fi * bw * 1.18, h * 0.80 - bh, bw, bh, 2.0, col);
            }
        }
        1 => {
            // Parameterized gauge / dial / radar / frustum arc archetype
            let (cx, cy, r) = (w * 0.5, h * 0.54, h.min(w) * 0.31);
            let span = TAU * (0.25 + 0.65 * v);
            cmds.push(DrawCommand::Arc {
                center: Point::new(cx, cy),
                radius: r,
                start_angle: hash,
                end_angle: hash + span,
                color: sky,
            });
            cmds.push(DrawCommand::Arc {
                center: Point::new(cx, cy),
                radius: r * 0.72,
                start_angle: hash,
                end_angle: hash + span * 0.7,
                color: em,
            });
            push_circle(cmds, cx, cy, r * 0.44, c_rgb(11, 18, 32));
            push_text(
                cmds,
                cx - 18.0,
                cy + 4.0,
                11.0,
                ink,
                format!("{:.0}%", v * 100.0),
            );
        }
        2 => {
            // Parameterized 2D/3D polyline curve / trajectory / parallel-coords / lorenz archetype
            let pts: Vec<Point> = (0..12)
                .map(|i| {
                    let t = (i as f32) / 11.0;
                    let x = m + t * cw;
                    let y = h * 0.52 + (t * TAU * (1.2 + hash) + v * 4.0).sin() * (h * 0.24);
                    Point::new(x, y)
                })
                .collect();
            push_line(cmds, pts.clone(), sky, 2.2, false);
            let hi = ((st.hover_x.clamp(0.0, 0.99) * 12.0) as usize).min(11);
            push_circle(cmds, pts[hi].x, pts[hi].y, 5.0, amb);
        }
        3 => {
            // Parameterized spatial / matrix / voxel / spectrogram grid archetype
            let cols = [panel, sky, em, amb];
            let gw = cw / 5.0;
            let gh = h * 0.18;
            for i in 0..15 {
                let x = m + ((i % 5) as f32) * gw;
                let y = h * 0.24 + ((i / 5) as f32) * gh;
                let ci = (i + (st.clicks as usize) + (hash * 7.0) as usize) % 4;
                push_rect(cmds, x + 2.0, y + 2.0, gw - 4.0, gh - 4.0, 2.0, cols[ci]);
            }
        }
        _ => {
            // Parameterized node-link / molecule / tree / state-machine / inspector archetype
            let pts: Vec<Point> = (0..5)
                .map(|i| {
                    let a = hash * TAU + (i as f32) * (TAU / 5.0) + v * 1.5;
                    Point::new(
                        w * 0.5 + a.cos() * (cw * 0.34),
                        h * 0.52 + a.sin() * (h * 0.24),
                    )
                })
                .collect();
            push_line(cmds, pts.clone(), sky, 1.8, true);
            for (i, p) in pts.iter().enumerate() {
                push_circle(
                    cmds,
                    p.x,
                    p.y,
                    6.0,
                    if i == (st.clicks as usize) % 5 {
                        amb
                    } else {
                        em
                    },
                );
            }
        }
    }
}

fn build_demo_trace_ctrl(st: WidgetState) -> MvuController<TraceMonitorApp> {
    let mut ctrl = MvuController::new(TraceMonitorApp::new(16));
    let bricks = [
        ("hca", 1.2 + st.value * 0.8),
        ("gdn", 2.1 + st.value * 0.4),
        ("qsa", 3.4 - st.value * 0.6),
        ("moe", 2.8 + (st.clicks % 4) as f32 * 0.3),
        ("lm_head", 0.9),
    ];
    let total_ms: f32 = bricks.iter().map(|(_, ms)| *ms).sum();
    let reconciled_tps = 1000.0 / total_ms.max(0.1);
    for (idx, (name, ms)) in bricks.iter().enumerate() {
        let _ = ctrl.dispatch(TraceMsg::Sample(BrickTraceFrame {
            brick_name: (*name).to_string(),
            brick_ms: *ms,
            alloc_count: (idx as u64) + u64::from(st.clicks),
            h2d_count: 1 + (idx as u64 % 2),
            sync_count: 1,
            tok_s: reconciled_tps,
        }));
    }
    let sel = (st.clicks as usize) % bricks.len();
    let _ = ctrl.dispatch(TraceMsg::SelectBrick(sel));
    if st.toggled {
        let _ = ctrl.dispatch(TraceMsg::TogglePause);
    }
    ctrl
}

fn render_mvu_trace_cockpit(w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, accent, ok, warn, ink) = palette();
    let pad = 12.0;
    let ctrl = build_demo_trace_ctrl(st);
    let app = ctrl.app();
    let status = if app.paused() { "PAUSED" } else { "DEMO" };
    let total_ms: f32 = app.frames().iter().map(|f| f.brick_ms).sum();
    let apr_tps = 1000.0 / total_ms.max(0.1);
    let ref_tps = 120.0;
    let ratio = apr_tps / ref_tps;
    let parity = if st.toggled { "DIVERGE" } else { "MATCH" };
    let badge_c = if st.toggled { warn } else { ok };
    push_rect(cmds, pad, 26.0, w - pad * 2.0, 20.0, 4.0, panel);
    push_text(
        cmds,
        pad + 6.0,
        40.0,
        9.5,
        accent,
        format!("tier:webgpu | {status} | {ratio:.2}x {parity}"),
    );
    let bar_max = (w * 0.52 - pad).max(40.0);
    let row_h = ((h - 76.0) / 5.0).max(9.0);
    for (i, f) in app.frames().iter().enumerate() {
        let y = 52.0 + i as f32 * row_h;
        let bw = ((f.brick_ms / 4.2) * bar_max).clamp(8.0, bar_max);
        let fill = if app.selected_brick() == Some(i) {
            accent
        } else {
            badge_c
        };
        push_rect(cmds, pad, y, bw, (row_h - 3.0).max(5.0), 3.0, fill);
        push_text(
            cmds,
            pad + bw + 5.0,
            y + (row_h * 0.68),
            8.5,
            ink,
            format!("{} {:.1}ms", f.brick_name, f.brick_ms),
        );
    }
    push_text(
        cmds,
        pad,
        h - 8.0,
        8.5,
        ok,
        format!("apr:{apr_tps:.0} ({total_ms:.1}ms) ref:{ref_tps:.0} tok/s"),
    );
}

fn render_mvu_trace_monitor(w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, accent, ok, warn, _) = palette();
    let pad = 12.0;
    let ctrl = build_demo_trace_ctrl(st);
    let digest = ctrl.digest().expect("finite trace state").to_hex();
    let app = ctrl.app();
    push_rect(cmds, pad, 28.0, w - pad * 2.0, h - 42.0, 6.0, panel);
    let mode = if app.paused() { "PAUSED" } else { "DEMO" };
    push_text(
        cmds,
        pad + 8.0,
        46.0,
        10.0,
        accent,
        format!(
            "MvuController<{mode}> frames={} seq={}",
            app.frames().len(),
            ctrl.seq()
        ),
    );
    push_text(
        cmds,
        pad + 8.0,
        64.0,
        9.0,
        ok,
        format!("blake3:{}..", &digest[..16.min(digest.len())]),
    );
    let step_w = ((w - pad * 2.0 - 20.0) / 5.0).max(16.0);
    for (i, f) in app.frames().iter().enumerate() {
        let bh = (f.brick_ms * 10.0).clamp(8.0, (h - 90.0).max(12.0));
        let x = pad + 8.0 + i as f32 * step_w;
        let fill = if app.selected_brick() == Some(i) {
            warn
        } else {
            accent
        };
        push_rect(cmds, x, h - 22.0 - bh, step_w - 5.0, bh, 3.0, fill);
    }
}

fn render_mvu_selection_bus(w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, accent, ok, _, ink) = palette();
    let pad = 12.0;
    let mut bus: SelectionBus<usize> = SelectionBus::new();
    let active = ((st.clicks as usize) + usize::from(st.toggled)) % 3;
    for step in 0..=active {
        bus.select(step);
    }
    let card_w = (w - pad * 4.0) / 3.0;
    for idx in 0..3usize {
        let x = pad + idx as f32 * (card_w + pad);
        let is_sel = bus.selected().contains(&idx);
        let stroke = if is_sel { accent } else { panel };
        push_stroke_rect(cmds, x, 34.0, card_w, h - 64.0, 6.0, panel, stroke);
        push_text(
            cmds,
            x + 8.0,
            56.0,
            10.0,
            if is_sel { ok } else { ink },
            format!("Panel {idx}"),
        );
    }
    push_text(
        cmds,
        pad,
        h - 10.0,
        9.5,
        accent,
        format!("SelectionBus rev={} active={active}", bus.revision()),
    );
}

fn render_mvu_state_digest(w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    let (_, panel, accent, ok, _, ink) = palette();
    let pad = 12.0;
    let node = StateNode {
        x: pad,
        y: 32.0,
        width: w - pad * 2.0,
        height: h - 48.0,
        visible: true,
        dirty: st.toggled,
        label: format!("mvu-state:{}:{:.2}", st.clicks, st.value),
        children: Vec::new(),
    };
    let hex = hash_state_node(&node).expect("finite state node").to_hex();
    push_stroke_rect(cmds, pad, 30.0, w - pad * 2.0, h - 46.0, 6.0, panel, accent);
    push_text(
        cmds,
        pad + 10.0,
        52.0,
        10.0,
        ok,
        format!(
            "dirty={} clicks={} val={:.2}",
            node.dirty, st.clicks, st.value
        ),
    );
    push_text(
        cmds,
        pad + 10.0,
        74.0,
        9.5,
        accent,
        format!("SHA/BLAKE3: {}..", &hex[..20.min(hex.len())]),
    );
    push_text(
        cmds,
        pad + 10.0,
        94.0,
        8.5,
        ink,
        format!("label={}", node.label),
    );
}

fn render_mvu_widget(slug: &str, w: f32, h: f32, st: WidgetState, cmds: &mut Vec<DrawCommand>) {
    match slug {
        "mvu-trace-cockpit" => render_mvu_trace_cockpit(w, h, st, cmds),
        "mvu-trace-monitor" => render_mvu_trace_monitor(w, h, st, cmds),
        "mvu-selection-bus" => render_mvu_selection_bus(w, h, st, cmds),
        _ => render_mvu_state_digest(w, h, st, cmds),
    }
}

/// Build the real `DrawCommand` stream for any registered widget slug.
#[must_use]
pub fn build_widget_commands(slug: &str, w: f32, h: f32, st: WidgetState) -> Vec<DrawCommand> {
    let (bg, _, _, _, _, ink) = palette();
    let mut cmds = Vec::with_capacity(24);
    push_rect(&mut cmds, 0.0, 0.0, w, h, 8.0, bg);
    push_text(&mut cmds, 12.0, 20.0, 11.0, ink, slug.to_string());
    match slug {
        "mvu-trace-cockpit" | "mvu-trace-monitor" | "mvu-selection-bus" | "mvu-state-digest" => {
            render_mvu_widget(slug, w, h, st, &mut cmds);
        }
        "button" | "checkbox" | "toggle" | "slider" | "text-input" | "select" | "radio-group" => {
            render_input_widget(slug, w, h, st, &mut cmds);
        }
        "column" | "row" | "stack" | "grid" | "container" | "tabs" | "menu" | "modal"
        | "tooltip" => {
            render_layout_widget(slug, w, h, st, &mut cmds);
        }
        "text" | "data-card" | "model-card" | "stat-tile" | "data-table" | "list" => {
            render_data_widget(slug, w, h, st, &mut cmds);
        }
        "line-chart" | "bar-chart" | "scatter-plot" | "histogram" | "donut-chart"
        | "confusion-matrix" | "roc-pr-curve" | "pca-projection" => {
            render_chart_widget(slug, w, h, st, &mut cmds);
        }
        "progress-bar" | "sample-window" | "brick-budget" | "force-graph" | "kernel-dag"
        | "choropleth-map" | "heatmap-grid" | "orbital-3d" | "waveform" | "video-surface" => {
            render_telemetry_3d_widget(slug, w, h, st, &mut cmds);
        }
        _ => render_extra_widget(slug, w, h, st, &mut cmds),
    }
    cmds
}

fn rgba(c: Color) -> String {
    let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "rgba({},{},{},{:.2})",
        u(c.r),
        u(c.g),
        u(c.b),
        c.a.clamp(0.0, 1.0)
    )
}

fn esc_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Convert a real `DrawCommand` stream into deterministic XML-escaped SVG + FNV-1a digest.
#[must_use]
pub fn commands_to_svg(cmds: &[DrawCommand], w: f32, h: f32) -> (String, u64) {
    let mut o = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.0} {h:.0}">"#
    );
    for cmd in cmds {
        match cmd {
            DrawCommand::Rect {
                bounds: b,
                radius: r,
                style: s,
            } => {
                let fill = s.fill.map_or_else(|| "none".to_string(), rgba);
                let _ = write!(
                    o,
                    r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{:.1}" fill="{fill}""#,
                    b.x, b.y, b.width, b.height, r.top_left
                );
                if let Some(st) = &s.stroke {
                    let _ = write!(
                        o,
                        r#" stroke="{}" stroke-width="{:.1}""#,
                        rgba(st.color),
                        st.width
                    );
                }
                o.push_str("/>");
            }
            DrawCommand::Circle {
                center: c,
                radius: r,
                style: s,
            } => {
                let fill = s.fill.map_or_else(|| "none".to_string(), rgba);
                let _ = write!(
                    o,
                    r#"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{fill}"/>"#,
                    c.x, c.y, r
                );
            }
            DrawCommand::Path {
                points,
                closed,
                style,
            } => {
                o.push_str(r#"<path d=""#);
                for (i, p) in points.iter().enumerate() {
                    let _ = write!(
                        o,
                        "{}{:.1} {:.1} ",
                        if i == 0 { 'M' } else { 'L' },
                        p.x,
                        p.y
                    );
                }
                let z = if *closed { "Z" } else { "" };
                let _ = write!(
                    o,
                    r#"{z}" fill="none" stroke="{}" stroke-width="{:.1}"/>"#,
                    rgba(style.color),
                    style.width
                );
            }
            DrawCommand::Arc {
                center: c,
                radius: r,
                start_angle: a0,
                end_angle: a1,
                color,
            } => {
                let (x1, y1) = (c.x + r * a0.cos(), c.y + r * a0.sin());
                let (x2, y2) = (c.x + r * a1.cos(), c.y + r * a1.sin());
                let lg = u8::from((a1 - a0).abs() > std::f32::consts::PI);
                let _ = write!(
                    o,
                    r#"<path d="M{:.1} {:.1} L{x1:.1} {y1:.1} A{r:.1} {r:.1} 0 {lg} 1 {x2:.1} {y2:.1} Z" fill="{}"/>"#,
                    c.x,
                    c.y,
                    rgba(*color)
                );
            }
            DrawCommand::Text {
                content,
                position: p,
                style: s,
            } => {
                let _ = write!(
                    o,
                    r#"<text x="{:.1}" y="{:.1}" font-family="sans-serif" font-size="{:.1}" fill="{}">{}</text>"#,
                    p.x,
                    p.y,
                    s.size,
                    rgba(s.color),
                    esc_xml(content)
                );
            }
            _ => {}
        }
    }
    o.push_str("</svg>");
    let d = fnv1a_64(o.as_bytes());
    (o, d)
}

/// Encode `DrawCommand`s as compact JSON for direct Canvas2D execution in the browser (zero serde_json).
#[must_use]
pub fn encode_commands_json(cmds: &[DrawCommand]) -> String {
    let mut o = String::from("[");
    for (idx, cmd) in cmds.iter().enumerate() {
        if idx > 0 {
            o.push(',');
        }
        match cmd {
            DrawCommand::Rect {
                bounds: b,
                radius: r,
                style: s,
            } => {
                let fill = s.fill.map_or_else(|| "none".to_string(), rgba);
                let stroke = s
                    .stroke
                    .as_ref()
                    .map_or_else(|| "none".to_string(), |st| rgba(st.color));
                let sw = s.stroke.as_ref().map_or(0.0, |st| st.width);
                let _ = write!(
                    o,
                    r#"{{"t":"rect","x":{:.1},"y":{:.1},"w":{:.1},"h":{:.1},"r":{:.1},"f":"{fill}","s":"{stroke}","sw":{sw:.1}}}"#,
                    b.x, b.y, b.width, b.height, r.top_left
                );
            }
            DrawCommand::Circle {
                center: c,
                radius: r,
                style: s,
            } => {
                let fill = s.fill.map_or_else(|| "none".to_string(), rgba);
                let _ = write!(
                    o,
                    r#"{{"t":"circle","x":{:.1},"y":{:.1},"r":{:.1},"f":"{fill}"}}"#,
                    c.x, c.y, r
                );
            }
            DrawCommand::Path {
                points,
                closed,
                style,
            } => {
                let _ = write!(
                    o,
                    r#"{{"t":"path","c":{},"s":"{}","sw":{:.1},"p":["#,
                    closed,
                    rgba(style.color),
                    style.width
                );
                for (i, p) in points.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    let _ = write!(o, "[{:.1},{:.1}]", p.x, p.y);
                }
                o.push_str("]}");
            }
            DrawCommand::Arc {
                center: c,
                radius: r,
                start_angle: a0,
                end_angle: a1,
                color,
            } => {
                let _ = write!(
                    o,
                    r#"{{"t":"arc","x":{:.1},"y":{:.1},"r":{:.1},"a0":{a0:.3},"a1":{a1:.3},"f":"{}"}}"#,
                    c.x,
                    c.y,
                    r,
                    rgba(*color)
                );
            }
            DrawCommand::Text {
                content,
                position: p,
                style: s,
            } => {
                let esc = content.replace('\\', "\\\\").replace('"', "\\\"");
                let _ = write!(
                    o,
                    r#"{{"t":"text","x":{:.1},"y":{:.1},"sz":{:.1},"f":"{}","v":"{esc}"}}"#,
                    p.x,
                    p.y,
                    s.size,
                    rgba(s.color)
                );
            }
            _ => o.push_str("{}"),
        }
    }
    o.push(']');
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn wg_render_001_all_40_widgets_have_unique_non_empty_draw_commands() {
        let mut digests = HashSet::new();
        for slug in WIDGET_SLUGS {
            let cmds = build_widget_commands(slug, 240.0, 140.0, WidgetState::default());
            assert!(cmds.len() >= 3, "{slug} emitted too few draw commands");
            let (svg, d) = commands_to_svg(&cmds, 240.0, 140.0);
            assert!(
                svg.len() <= 4096,
                "{slug} SVG exceeded 4 KiB: {}",
                svg.len()
            );
            assert!(
                digests.insert(d),
                "duplicate DrawCommand SVG digest for {slug}"
            );
            let json = encode_commands_json(&cmds);
            assert!(json.starts_with('[') && json.ends_with(']'));
        }
        assert_eq!(digests.len(), 108);
    }

    #[test]
    fn wg_interact_002_all_40_widgets_mutate_draw_commands_on_interaction() {
        let base = WidgetState::default();
        let mutated = WidgetState {
            clicks: 1,
            toggled: true,
            value: 0.25,
            hover_x: 0.85,
            hover_y: 0.20,
        };
        for slug in WIDGET_SLUGS {
            let (_, d0) = commands_to_svg(
                &build_widget_commands(slug, 600.0, 260.0, base),
                600.0,
                260.0,
            );
            let (_, d1) = commands_to_svg(
                &build_widget_commands(slug, 600.0, 260.0, mutated),
                600.0,
                260.0,
            );
            assert_ne!(
                d0, d1,
                "{slug} did not mutate DrawCommand stream on interaction"
            );
        }
    }

    #[test]
    fn svg_and_json_cover_other_variants_and_empty_fill() {
        let cmds = vec![
            DrawCommand::stroked_rect(Rect::new(0.0, 0.0, 10.0, 10.0), StrokeStyle::default()),
            DrawCommand::Circle {
                center: Point::new(5.0, 5.0),
                radius: 4.0,
                style: BoxStyle::stroke(StrokeStyle::default()),
            },
            DrawCommand::Opacity {
                alpha: 0.5,
                child: Box::new(DrawCommand::filled_rect(
                    Rect::new(0.0, 0.0, 2.0, 2.0),
                    Color::BLACK,
                )),
            },
        ];
        let (svg, _) = commands_to_svg(&cmds, 50.0, 50.0);
        assert!(svg.contains("fill=\"none\""));
        let json = encode_commands_json(&cmds);
        assert!(json.contains("{}"));
    }

    #[test]
    fn mvu_trace_cockpit_reconciles_bars_to_tok_s_and_labels_demo() {
        let cmds = build_widget_commands("mvu-trace-cockpit", 240.0, 140.0, WidgetState::default());
        let (svg, _) = commands_to_svg(&cmds, 240.0, 140.0);
        assert!(svg.contains("| DEMO |"), "expected DEMO label: {svg}");
        assert!(
            !svg.contains("LIVE"),
            "static demo SVG must not claim LIVE: {svg}"
        );
        assert!(
            svg.contains("apr:93 (10.8ms) ref:120 tok/s"),
            "bars sum to 10.8ms -> 93 tok/s: {svg}"
        );
    }
}
