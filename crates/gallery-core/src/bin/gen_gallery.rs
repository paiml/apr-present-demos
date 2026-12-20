use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let registry = PathBuf::from(
        args.next()
            .unwrap_or_else(|| "registry/widgets.toml".into()),
    );
    let out_dir = PathBuf::from(args.next().unwrap_or_else(|| "dist".into()));
    let count = gallery_core::run_cli(&registry, &out_dir).expect("gallery generation failed");
    println!(
        "generated {count} widget thumbnails into {}",
        out_dir.display()
    );
}
