//! Prints the licences of bat's syntax definitions (from `two-face`) as an
//! HTML fragment, for the app's acknowledgements (`scripts/notices.sh`).

use std::fmt::Write;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn main() {
    let listing = two_face::acknowledgement::listing();
    let mut html = String::from("<h2>Syntax definitions (bat)</h2>\n");
    for license in listing.for_syntaxes() {
        let path = license.rel_path.display().to_string();
        let _ = write!(
            html,
            "<section>\n<h3>{}</h3>\n<pre>{}</pre>\n</section>\n",
            escape(&path),
            escape(license.text.trim_end()),
        );
    }
    print!("{html}");
}
