use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=data/photos.rs.in");
    if env::var_os("CARGO_FEATURE_BYTES").is_none() {
        return;
    }
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let arms = fs::read_to_string(manifest.join("data").join("photos.rs.in")).unwrap();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("photos_lookup.rs");
    let body = format!(
        "fn lookup(id: &str) -> Option<&'static [u8]> {{\n    match id {{\n{arms}\n        _ => None,\n    }}\n}}\n"
    );
    fs::write(out, body).unwrap();
}
