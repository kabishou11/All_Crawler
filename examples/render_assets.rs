//! Rasterize the committed SVG marks to PNG.
//!
//! ```sh
//! cargo run --example render_assets
//! ```
//!
//! Renders `assets/logo.svg` to `logo.png` (512x512) and `logo-128.png`
//! (128x128), and `assets/social-preview.svg` to `social-preview.png`
//! (1280x640). Committed PNGs are canonical; this exists so the marks can be
//! regenerated after SVG edits without any Python tooling.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, Options};

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let mut failed = false;
    for (source, width, height, target) in [
        ("logo.svg", 512u32, 512u32, "logo.png"),
        ("logo.svg", 128, 128, "logo-128.png"),
        ("social-preview.svg", 1280, 640, "social-preview.png"),
    ] {
        if let Err(err) = render_svg(&assets.join(source), width, height, &assets.join(target)) {
            eprintln!("error: {err}");
            failed = true;
        }
    }
    if failed {
        std::process::exit(1);
    }
    println!("rendered assets/logo.png, assets/logo-128.png, assets/social-preview.png");
}

fn render_svg(svg_path: &Path, width: u32, height: u32, png_path: &Path) -> Result<(), String> {
    let svg = fs::read_to_string(svg_path)
        .map_err(|err| format!("could not read {}: {err}", svg_path.display()))?;
    let mut fontdb = usvg::fontdb::Database::new();
    fontdb.load_system_fonts();
    let options = Options {
        fontdb: Arc::new(fontdb),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&svg, &options)
        .map_err(|err| format!("could not parse {}: {err:?}", svg_path.display()))?;
    let size = tree.size();
    let mut pixmap = Pixmap::new(width, height)
        .ok_or_else(|| format!("could not allocate a {width}x{height} pixmap"))?;
    let scale_x = f64::from(width) / f64::from(size.width());
    let scale_y = f64::from(height) / f64::from(size.height());
    {
        let mut region = pixmap.as_mut();
        resvg::render(
            &tree,
            Transform::from_scale(scale_x as f32, scale_y as f32),
            &mut region,
        );
    }
    let png = pixmap
        .encode_png()
        .map_err(|err| format!("could not encode {}: {err}", png_path.display()))?;
    fs::write(png_path, png)
        .map_err(|err| format!("could not write {}: {err}", png_path.display()))?;
    Ok(())
}
