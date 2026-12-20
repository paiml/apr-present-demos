//! Core pagination, filtering, validation, and real `DrawCommand -> SVG` thumbnail
//! generator for the `paiml/apr-present-demos` 100+ Widget Gallery.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use widget_scene::{build_widget_commands, commands_to_svg, WidgetState};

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
#[derive(Debug, PartialEq, Eq, Deserialize)]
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
#[derive(Debug, PartialEq, Eq)]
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
#[derive(Serialize)]
pub struct ManifestEntry {
    pub id: usize,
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

/// Render a deterministic `240x140` SVG thumbnail directly from the widget's real `DrawCommand`s.
#[must_use]
pub fn render_thumbnail_svg(spec: &WidgetSpec) -> (String, u64) {
    let cmds = build_widget_commands(&spec.slug, 240.0, 140.0, WidgetState::default());
    commands_to_svg(&cmds, 240.0, 140.0)
}

/// Generate all deterministic SVG thumbnails and `manifest.json` into `out_dir`.
pub fn generate_gallery(registry_toml: &str, out_dir: &Path) -> Result<usize, String> {
    let widgets = parse_registry(registry_toml)?;
    let thumbs_dir = out_dir.join("thumbs");
    if let Err(e) = fs::create_dir_all(&thumbs_dir) {
        return Err(e.to_string());
    }
    let mut manifest = Vec::with_capacity(widgets.len());
    for (id, w) in widgets.iter().enumerate() {
        let (svg, digest) = render_thumbnail_svg(w);
        let bytes = svg.len();
        let rel = format!("thumbs/{}.svg", w.slug);
        fs::write(out_dir.join(&rel), &svg).expect("thumbs dir is writable");
        manifest.push(ManifestEntry {
            id,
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
    let json = serde_json::to_string_pretty(&manifest).expect("manifest serializes");
    fs::write(out_dir.join("manifest.json"), json).expect("out dir is writable");
    fs::write(out_dir.join("board.nt"), render_board_ntriples(&manifest))
        .expect("out dir is writable");
    Ok(manifest.len())
}

/// Emit deterministic RDF N-Triples (`board.nt`) for SHACL/provenance inspection.
#[must_use]
pub fn render_board_ntriples(entries: &[ManifestEntry]) -> String {
    let mut nt = String::with_capacity(entries.len() * 256);
    for e in entries {
        let s = format!("<urn:apr-present:widget:{}>", e.slug);
        nt.push_str(&format!(
            "{s} <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <urn:apr-present:Widget> .\n"
        ));
        nt.push_str(&format!(
            "{s} <urn:apr-present:category> \"{}\" .\n",
            e.category
        ));
        nt.push_str(&format!("{s} <urn:apr-present:tier> \"{}\" .\n", e.tier));
        nt.push_str(&format!("{s} <urn:apr-present:fnv1a> \"{}\" .\n", e.fnv1a));
        nt.push_str(&format!("{s} <urn:apr-present:thumb> \"{}\" .\n", e.thumb));
    }
    nt
}

/// CLI entrypoint used by `gen_gallery` binary.
pub fn run_cli(registry_path: &Path, out_dir: &Path) -> Result<usize, String> {
    let src = fs::read_to_string(registry_path).map_err(|e| e.to_string())?;
    generate_gallery(&src, out_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use widget_scene::fnv1a_64;

    const REAL_REGISTRY: &str = include_str!("../../../registry/widgets.toml");

    #[test]
    fn real_registry_has_104_unique_drawcommand_thumbnails() {
        let widgets = parse_registry(REAL_REGISTRY).expect("valid 104-widget registry");
        assert!(
            widgets.len() >= 100,
            "strict contract requires >= 100 widgets"
        );
        let mut digests = HashSet::new();
        for w in &widgets {
            let (svg1, d1) = render_thumbnail_svg(w);
            let (svg2, d2) = render_thumbnail_svg(w);
            assert_eq!(svg1, svg2);
            assert_eq!(d1, d2);
            assert_eq!(d1, fnv1a_64(svg1.as_bytes()));
            assert!(svg1.len() <= MAX_THUMB_BYTES, "{} exceeded 4 KiB", w.slug);
            assert!(
                digests.insert(d1),
                "WG-RENDER-001 duplicate thumb for {}",
                w.slug
            );
        }
        assert_eq!(digests.len(), widgets.len());
    }

    #[test]
    fn registry_validation_rejects_bad_inputs() {
        assert!(parse_registry("not valid toml [[[").is_err());
        assert!(parse_registry(
            "[[widget]]\nslug=\"\"\ntitle=\"T\"\ncategory=\"inputs\"\ntier=\"brick\"\nkind=\"control\"\ndescription=\"D\"\n"
        )
        .is_err());
        assert!(parse_registry(
            "[[widget]]\nslug=\"dup\"\ntitle=\"A\"\ncategory=\"inputs\"\ntier=\"brick\"\nkind=\"control\"\ndescription=\"D\"\n\
             [[widget]]\nslug=\"dup\"\ntitle=\"B\"\ncategory=\"inputs\"\ntier=\"brick\"\nkind=\"control\"\ndescription=\"D\"\n"
        )
        .is_err());
        assert!(parse_registry(
            "[[widget]]\nslug=\"x\"\ntitle=\"A\"\ncategory=\"bad\"\ntier=\"brick\"\nkind=\"control\"\ndescription=\"D\"\n"
        )
        .is_err());
        assert!(parse_registry(
            "[[widget]]\nslug=\"x\"\ntitle=\"A\"\ncategory=\"inputs\"\ntier=\"wgpu\"\nkind=\"control\"\ndescription=\"D\"\n"
        )
        .is_err());
    }

    #[test]
    fn pagination_and_filtering_cover_all_boundaries() {
        let widgets = parse_registry(REAL_REGISTRY).unwrap();
        let p1 = paginate(&widgets, 1, PER_PAGE);
        assert_eq!(p1.items.len(), 12);
        assert_eq!(p1.total_pages, 9);
        assert!(!p1.has_prev && p1.has_next);

        let p_over = paginate(&widgets, 99, PER_PAGE);
        assert_eq!(p_over.page, 9);
        assert!(p_over.has_prev && !p_over.has_next);

        let empty: Vec<WidgetSpec> = Vec::new();
        let pe = paginate(&empty, 0, 0);
        assert_eq!(pe.total_pages, 1);
        assert_eq!(pe.page, 1);
        assert!(pe.items.is_empty());

        assert_eq!(filter_widgets(&widgets, Some("charts"), "").len(), 10);
        let search = filter_widgets(&widgets, Some("all"), "orbital-3d");
        assert_eq!(search.len(), 1);
        assert_eq!(search[0].slug, "orbital-3d");
    }

    #[test]
    fn generate_gallery_and_cli_write_manifest_and_thumbs() {
        let base = std::env::var("TMPDIR").unwrap_or_else(|_| ".".to_string());
        let out = Path::new(&base).join("apr-present-gallery-unit-test");
        let _ = fs::remove_dir_all(&out);
        let reg_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/widgets.toml");
        let count = run_cli(&reg_path, &out).expect("cli succeeds");
        assert!(count >= 100);
        assert!(out.join("manifest.json").is_file());
        let nt = fs::read_to_string(out.join("board.nt")).expect("board.nt written");
        assert!(nt.lines().count() >= count * 5);
        assert!(nt.contains("<urn:apr-present:widget:button>"));
        assert!(out.join("thumbs/button.svg").is_file());
        assert!(run_cli(Path::new("/nonexistent/widgets.toml"), &out).is_err());
        assert!(generate_gallery(REAL_REGISTRY, &out.join("manifest.json")).is_err());
        let _ = fs::remove_dir_all(&out);
    }
}
