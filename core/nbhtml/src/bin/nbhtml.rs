//! Dev harness: `cargo run -p nbhtml -- notebook.ipynb > out.html` (or any
//! other file Peek shows).
//! Links the repo's `assets/` folder so KaTeX works when opened in a browser.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(input), None) = (args.next(), args.next()) else {
        eprintln!("usage: nbhtml <file>");
        return ExitCode::from(2);
    };

    let bytes = match std::fs::read(&input) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("nbhtml: {input}: {e}");
            return ExitCode::FAILURE;
        }
    };

    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apple/PeekKit/Sources/PeekKit/Web");
    let opts = nbhtml::Options {
        asset_base: assets.canonicalize().ok().map(|p| file_url(&p)),
        title: None,
        remote_images: true,
        image_base: None,
        notify: false,
    };

    let name = Path::new(&input).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match nbhtml::render_file(&name, &bytes, &opts) {
        Ok(rendered) => {
            print!("{}", rendered.html);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("nbhtml: {input}: {e}");
            ExitCode::from(3)
        }
    }
}

fn file_url(dir: &Path) -> String {
    let path = dir.to_string_lossy().replace('%', "%25").replace(' ', "%20");
    format!("file://{path}/")
}
