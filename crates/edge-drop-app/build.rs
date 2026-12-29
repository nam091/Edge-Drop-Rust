use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/emoji");
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let emoji_dir = manifest_dir.join("assets").join("emoji");
    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(&emoji_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("png") {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    names.push(name.to_string());
                }
            }
        }
    }
    names.sort();
    let mut source = String::from("pub static EMOJI_PNGS: &[(&str, &[u8])] = &[\n");
    for name in &names {
        let absolute = emoji_dir.join(name);
        let path_literal = absolute.to_string_lossy().replace('\\', "/");
        source.push_str(&format!(
            "    ({:?}, include_bytes!({:?})),\n",
            name, path_literal
        ));
    }
    source.push_str("];\n");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out_dir.join("emoji_pngs.rs"), source).expect("write emoji table");
    let _ = Path::new(&emoji_dir);
}
