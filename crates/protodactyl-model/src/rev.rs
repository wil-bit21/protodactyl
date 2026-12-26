use std::collections::BTreeMap;
use std::fmt::Write;

use sha2::{Digest, Sha256};

pub fn rev(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(12);
    for byte in &digest[..6] {
        write!(out, "{byte:02x}").expect("writing to a String cannot fail");
    }
    out
}

pub fn project_rev(files: &BTreeMap<String, Vec<u8>>) -> String {
    let mut joined = String::new();
    for (path, bytes) in files {
        joined.push_str(&format!("{path} {}\n", rev(bytes)));
    }
    rev(joined.as_bytes())
}
