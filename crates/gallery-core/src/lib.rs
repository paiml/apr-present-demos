//! Core pagination, filtering, validation, and deterministic `240x140` SVG thumbnail
//! generator for the `paiml/apr-present-demos` 100+ Widget Gallery.

use presentar_core::{Canvas, Color, RecordingCanvas, Rect};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Default thumbnails displayed per gallery page.
pub const PER_PAGE: usize = 12;
/// Maximum allowed bytes per deterministic `240x140` SVG thumbnail.
pub const MAX_THUMB_BYTES: usize = 4096;

/// Allowed 10-category taxonomy enforced by `contracts/widget-gallery-100-v1.yaml`.
pub const VALID_CATEGORIES: [&str; 10] = [
    "inputs",
    "layout",
    "data",
    "charts",
    "ml",
    "meters",
    "graphs",
    "spatial",
    "viewport3d",
    "media",
];

/// Widget metadata entry declared in `registry/widgets.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetSpec {
    pub slug: String,
    pub title: String,
    pub category: String,
    pub tier: String,
    pub kind: String,
    pub description: String,
}

#[derive(Deserialize)]
struct RegistryFile {
    widget: Vec<WidgetSpec>,
}

/// Paginated slice of gallery entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<'a, T> {
    pub items: &'a [T],
    pub page: usize,
    pub per_page: usize,
    pub total_items: usize,
    pub total_pages: usize,
    pub has_prev: bool,
    pub has_next: bool,
}

/// Manifest entry written to `dist/manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub slug: String,
    pub title: String,
    pub category: String,
    pub tier: String,
    pub kind: String,
    pub description: String,
    pub thumb: String,
    pub fnv1a: String,
    pub bytes: usize,
}

fn validate_widget(w: &WidgetSpec, seen: &mut HashSet<String>) -> Result<(), String> {
    if w.slug.is_empty() || w.title.is_empty() || w.description.is_empty() {
        return Err(format!("empty required field in widget '{}'", w.slug));
    }
    if !seen.insert(w.slug.clone()) {
        return Err(format!("duplicate widget slug '{}'", w.slug));
    }
    if !VALID_CATEGORIES.contains(&w.category.as_str()) {
        return Err(format!(
            "invalid category '{}' for '{}'",
            w.category, w.slug
        ));
    }
    if w.tier != "brick" && w.tier != "3d" {
        return Err(format!("invalid tier '{}' for '{}'", w.tier, w.slug));
    }
    Ok(())
}

/// Parse and strictly validate `registry/widgets.toml`.
pub fn parse_registry(toml_src: &str) -> Result<Vec<WidgetSpec>, String> {
    let parsed: RegistryFile =
        toml::from_str(toml_src).map_err(|e| format!("invalid toml: {e}"))?;
    let mut seen = HashSet::new();
    for w in &parsed.widget {
        validate_widget(w, &mut seen)?;
    }
    Ok(parsed.widget)
}

/// Filter widgets by optional category and case-insensitive search query.
#[must_use]
pub fn filter_widgets<'a>(
    items: &'a [WidgetSpec],
    category: Option<&str>,
    query: &str,
) -> Vec<&'a WidgetSpec> {
    let q = query.trim().to_ascii_lowercase();
    items
        .iter()
        .filter(|w| {
            let cat_ok = category.is_none_or(|c| c.is_empty() || c == "all" || w.category == c);
            let q_ok = q.is_empty()
                || w.slug.to_ascii_lowercase().contains(&q)
                || w.title.to_ascii_lowercase().contains(&q)
                || w.description.to_ascii_lowercase().contains(&q);
            cat_ok && q_ok
        })
        .collect()
}

/// Paginate `items` with clamped 1-based page indexing (`total_pages >= 1`).
#[must_use]
pub fn paginate<T>(items: &[T], page: usize, per_page: usize) -> Page<'_, T> {
    let pp = per_page.max(1);
    let total_items = items.len();
    let total_pages = total_items.div_ceil(pp).max(1);
    let cur = page.clamp(1, total_pages);
    let start = (cur - 1) * pp;
    let end = (start + pp).min(total_items);
    Page {
        items: &items[start..end],
        page: cur,
        per_page: pp,
        total_items,
        total_pages,
        has_prev: cur > 1,
        has_next: cur < total_pages,
    }
}

/// Compute standard 64-bit FNV-1a digest over `bytes`.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

const GLYPHS: &[(&str, &str)] = &[
    (
        "control",
        r##"<rect x="28" y="48" width="112" height="32" rx="6" fill="#0ea5e9"/><circle cx="176" cy="64" r="14" fill="#34d399"/>"##,
    ),
    (
        "layout",
        r##"<rect x="24" y="34" width="88" height="62" rx="4" fill="#1e293b" stroke="#38bdf8"/><rect x="122" y="34" width="94" height="28" rx="4" fill="#1e293b" stroke="#38bdf8"/><rect x="122" y="68" width="94" height="28" rx="4" fill="#1e293b" stroke="#34d399"/>"##,
    ),
    (
        "card",
        r##"<rect x="24" y="34" width="192" height="66" rx="6" fill="#1e293b" stroke="#334155"/><rect x="36" y="48" width="70" height="10" rx="3" fill="#38bdf8"/><rect x="36" y="66" width="140" height="8" rx="3" fill="#64748b"/>"##,
    ),
    (
        "chart",
        r##"<path d="M24 96 L64 62 L104 78 L148 40 L204 54" fill="none" stroke="#38bdf8" stroke-width="3"/><circle cx="148" cy="40" r="4" fill="#34d399"/>"##,
    ),
    (
        "ml",
        r##"<rect x="36" y="36" width="38" height="28" fill="#0ea5e9"/><rect x="78" y="36" width="38" height="28" fill="#1e293b"/><rect x="36" y="68" width="38" height="28" fill="#1e293b"/><rect x="78" y="68" width="38" height="28" fill="#34d399"/><path d="M132 96 Q152 44 206 38" fill="none" stroke="#fbbf24" stroke-width="2.5"/>"##,
    ),
    (
        "meter",
        r##"<rect x="24" y="56" width="192" height="18" rx="9" fill="#1e293b"/><rect x="24" y="56" width="136" height="18" rx="9" fill="#34d399"/>"##,
    ),
    (
        "graph",
        r##"<line x1="48" y1="68" x2="120" y2="42" stroke="#64748b" stroke-width="2"/><line x1="120" y1="42" x2="188" y2="74" stroke="#64748b" stroke-width="2"/><circle cx="48" cy="68" r="10" fill="#38bdf8"/><circle cx="120" cy="42" r="10" fill="#34d399"/><circle cx="188" cy="74" r="10" fill="#fbbf24"/>"##,
    ),
    (
        "spatial",
        r##"<rect x="28" y="36" width="56" height="28" fill="#0284c7"/><rect x="88" y="36" width="56" height="28" fill="#0ea5e9"/><rect x="148" y="36" width="56" height="28" fill="#38bdf8"/><rect x="28" y="68" width="56" height="28" fill="#0369a1"/><rect x="88" y="68" width="56" height="28" fill="#34d399"/><rect x="148" y="68" width="56" height="28" fill="#0284c7"/>"##,
    ),
    (
        "viewport3d",
        r##"<polygon points="120,28 182,56 120,84 58,56" fill="#0ea5e9" fill-opacity="0.35" stroke="#38bdf8"/><polygon points="58,56 120,84 120,108 58,80" fill="#0284c7" fill-opacity="0.55" stroke="#38bdf8"/><polygon points="182,56 120,84 120,108 182,80" fill="#34d399" fill-opacity="0.45" stroke="#34d399"/>"##,
    ),
];

const DEFAULT_GLYPH: &str = r##"<path d="M24 68 L44 52 L64 84 L84 40 L104 92 L124 46 L144 82 L164 56 L184 74 L208 64" fill="none" stroke="#34d399" stroke-width="2.5"/>"##;

fn kind_glyph(kind: &str) -> &'static str {
    GLYPHS
        .iter()
        .find_map(|&(k, v)| (k == kind).then_some(v))
        .unwrap_or(DEFAULT_GLYPH)
}

/// Render a deterministic `240x140` XML-escaped SVG thumbnail and 64-bit FNV-1a digest.
#[must_use]
pub fn render_thumbnail_svg(spec: &WidgetSpec) -> (String, u64) {
    let mut canvas = RecordingCanvas::new();
    canvas.fill_rect(Rect::new(0.0, 0.0, 240.0, 140.0), Color::BLACK);
    canvas.fill_rect(Rect::new(6.0, 6.0, 228.0, 128.0), Color::WHITE);
    debug_assert_eq!(canvas.take_commands().len(), 2);

    let title = xml_escape(&spec.title);
    let badge = xml_escape(&spec.category);
    let glyph = kind_glyph(&spec.kind);
    let mut svg = String::with_capacity(512);
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="140" viewBox="0 0 240 140">"##
    );
    svg.push_str(r##"<rect width="240" height="140" rx="8" fill="#0b1220"/>"##);
    svg.push_str(glyph);
    let _ = write!(
        svg,
        r##"<text x="14" y="22" fill="#e6edf7" font-family="sans-serif" font-size="12" font-weight="600">{title}</text>"##
    );
    let _ = write!(
        svg,
        r##"<text x="14" y="128" fill="#8fa1bd" font-family="monospace" font-size="10">{badge}</text></svg>"##
    );
    let digest = fnv1a_64(svg.as_bytes());
    (svg, digest)
}

/// Generate all deterministic SVG thumbnails and `manifest.json` into `out_dir`.
pub fn generate_gallery(registry_toml: &str, out_dir: &Path) -> Result<usize, String> {
    let widgets = parse_registry(registry_toml)?;
    let thumbs_dir = out_dir.join("thumbs");
    fs::create_dir_all(&thumbs_dir).map_err(|e| format!("mkdir failed: {e}"))?;
    let mut manifest = Vec::with_capacity(widgets.len());
    for w in &widgets {
        let (svg, digest) = render_thumbnail_svg(w);
        let bytes = svg.len();
        let rel = format!("thumbs/{}.svg", w.slug);
        fs::write(out_dir.join(&rel), &svg).map_err(|e| format!("write thumb failed: {e}"))?;
        manifest.push(ManifestEntry {
            slug: w.slug.clone(),
            title: w.title.clone(),
            category: w.category.clone(),
            tier: w.tier.clone(),
            kind: w.kind.clone(),
            description: w.description.clone(),
            thumb: rel,
            fnv1a: format!("{digest:016x}"),
            bytes,
        });
    }
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| format!("json failed: {e}"))?;
    fs::write(out_dir.join("manifest.json"), json)
        .map_err(|e| format!("write manifest failed: {e}"))?;
    Ok(manifest.len())
}

/// CLI entrypoint used by `gen_gallery` binary.
pub fn run_cli(registry_path: &Path, out_dir: &Path) -> Result<usize, String> {
    let src =
        fs::read_to_string(registry_path).map_err(|e| format!("read registry failed: {e}"))?;
    generate_gallery(&src, out_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_REGISTRY: &str = include_str!("../../../registry/widgets.toml");

    #[test]
    fn real_registry_has_40_valid_widgets_with_deterministic_thumbnails() {
        let widgets = parse_registry(REAL_REGISTRY).expect("valid Phase A registry");
        assert!(widgets.len() >= 40, "Phase A requires >= 40 widgets");
        for w in &widgets {
            let (svg1, d1) = render_thumbnail_svg(w);
            let (svg2, d2) = render_thumbnail_svg(w);
            assert_eq!(svg1, svg2);
            assert_eq!(d1, d2);
            assert!(svg1.len() <= MAX_THUMB_BYTES, "{} exceeded 4 KiB", w.slug);
            assert!(svg1.starts_with("<svg ") && svg1.ends_with("</svg>"));
        }
    }

    #[test]
    fn registry_validation_rejects_bad_inputs() {
        assert!(parse_registry("not valid toml [[[").is_err());
        assert!(parse_registry(
            r#"[[widget]]
slug = ""
title = "T"
category = "inputs"
tier = "brick"
kind = "control"
description = "D"
"#
        )
        .is_err());
        assert!(parse_registry(
            r#"[[widget]]
slug = "dup"
title = "A"
category = "inputs"
tier = "brick"
kind = "control"
description = "D"
[[widget]]
slug = "dup"
title = "B"
category = "inputs"
tier = "brick"
kind = "control"
description = "D"
"#
        )
        .is_err());
        assert!(parse_registry(
            r#"[[widget]]
slug = "bad-cat"
title = "A"
category = "unknown"
tier = "brick"
kind = "control"
description = "D"
"#
        )
        .is_err());
        assert!(parse_registry(
            r#"[[widget]]
slug = "bad-tier"
title = "A"
category = "inputs"
tier = "wgpu"
kind = "control"
description = "D"
"#
        )
        .is_err());
    }

    #[test]
    fn pagination_and_filtering_cover_all_boundaries() {
        let widgets = parse_registry(REAL_REGISTRY).unwrap();
        let p1 = paginate(&widgets, 1, PER_PAGE);
        assert_eq!(p1.items.len(), 12);
        assert_eq!(p1.total_pages, 4);
        assert!(!p1.has_prev && p1.has_next);

        let p_over = paginate(&widgets, 99, PER_PAGE);
        assert_eq!(p_over.page, 4);
        assert!(p_over.has_prev && !p_over.has_next);

        let empty: Vec<WidgetSpec> = Vec::new();
        let pe = paginate(&empty, 0, 0);
        assert_eq!(pe.total_pages, 1);
        assert_eq!(pe.page, 1);
        assert!(pe.items.is_empty());

        let charts = filter_widgets(&widgets, Some("charts"), "");
        assert_eq!(charts.len(), 5);
        let search = filter_widgets(&widgets, Some("all"), "orbital");
        assert_eq!(search.len(), 1);
        assert_eq!(search[0].slug, "orbital-3d");
    }

    #[test]
    fn fnv1a_and_xml_escape_are_exact() {
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
        assert_eq!(
            xml_escape(r#"<a & "b" 'c'>"#),
            "&lt;a &amp; &quot;b&quot; &apos;c&apos;&gt;"
        );
    }

    #[test]
    fn generate_gallery_and_cli_write_manifest_and_thumbs() {
        let base = std::env::var("TMPDIR").unwrap_or_else(|_| ".".to_string());
        let out = Path::new(&base).join("apr-present-gallery-unit-test");
        let _ = fs::remove_dir_all(&out);
        let reg_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/widgets.toml");
        let count = run_cli(&reg_path, &out).expect("cli succeeds");
        assert!(count >= 40);
        assert!(out.join("manifest.json").is_file());
        assert!(out.join("thumbs/button.svg").is_file());
        assert!(run_cli(Path::new("/nonexistent/widgets.toml"), &out).is_err());
        let _ = fs::remove_dir_all(&out);
    }
}
