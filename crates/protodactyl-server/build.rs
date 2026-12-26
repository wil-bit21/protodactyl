use std::path::PathBuf;

const OPT_OUT: &str = "PROTODACTYL_ALLOW_MISSING_EDITOR";
const OLD_PLACEHOLDER: &str = "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>Protodactyl</title></head>\n<body><p>The editor bundle has not been built yet.</p></body>\n</html>\n";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../editor/dist");
    println!("cargo:rerun-if-env-changed={OPT_OUT}");
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let dist = PathBuf::from(manifest).join("../../editor/dist");
    let index = dist.join("index.html");
    if std::fs::read_to_string(&index).is_ok_and(|text| text == OLD_PLACEHOLDER) {
        std::fs::remove_file(&index).expect("remove the old placeholder page");
    }
    let built = index.is_file();
    let release = std::env::var("PROFILE").is_ok_and(|profile| profile == "release");
    let opted_out = std::env::var(OPT_OUT).is_ok_and(|value| !value.is_empty() && value != "0");
    if release && !built && !opted_out {
        panic!(
            "the editor has not been built, so a release binary would serve a blank page.\n\
             Build it first: run `npm ci` and then `npm run build` in the editor folder (see Development in the README).\n\
             To build without the editor anyway, set {OPT_OUT}=1."
        );
    }
    if !dist.exists() {
        std::fs::create_dir_all(&dist).expect("create editor/dist");
    }
}
