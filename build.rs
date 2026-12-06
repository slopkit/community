//! Embeds the release channel's pointer files (`.well-known/cram/`, written
//! by the cram release job) so the hub serves them (`src/channel.rs`).

use std::{fmt::Write as _, fs, path::Path};

fn main() {
    let root = Path::new(".well-known/cram");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut pointers = Vec::new();
    for kind in ["channels", "versions"] {
        let dir = root.join(kind);
        println!("cargo:rerun-if-changed={}", dir.display());
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let entry = entry.expect("reading .well-known/cram");
            let name = entry.file_name().into_string().expect("a UTF-8 file name");
            assert!(
                !name.is_empty()
                    && !name.starts_with('.')
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+')),
                "unexpected pointer file .well-known/cram/{kind}/{name}"
            );
            let url = fs::read_to_string(entry.path()).expect("reading a pointer file");
            let url = url.trim();
            assert!(
                url.starts_with("https://") && !url.contains(char::is_whitespace),
                ".well-known/cram/{kind}/{name} is not one https:// URL"
            );
            pointers.push((format!("{kind}/{name}"), url.to_owned()));
        }
    }
    pointers.sort();
    let mut out = String::from("&[\n");
    for (path, url) in &pointers {
        writeln!(out, "    ({path:?}, {url:?}),").unwrap();
    }
    out.push(']');
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("cram_pointers.rs");
    fs::write(dest, out).unwrap();
}
