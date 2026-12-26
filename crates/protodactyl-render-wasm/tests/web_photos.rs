#![cfg(target_arch = "wasm32")]

use protodactyl_render::photo;
use protodactyl_render_wasm::Session;
use wasm_bindgen_test::*;

const MANIFEST: &str = include_str!("../../../fixtures/photos/design/protodactyl.json");
const TOKENS: &str = include_str!("../../../fixtures/photos/design/tokens.json");
const DECODED: &str = include_str!("../../protodactyl-photos/data/decoded.tsv");
const FOOD: &[u8] = include_bytes!("../../protodactyl-photos/data/photos/food-01.webp");
const NATURE: &[u8] = include_bytes!("../../protodactyl-photos/data/photos/nature-04.webp");

fn sha256_hex(data: &[u8]) -> String {
    let primes: Vec<u32> = (2u32..)
        .filter(|n| (2..*n).all(|d| n % d != 0))
        .take(64)
        .collect();
    let fraction = |root: f64| ((root - root.floor()) * 4294967296.0) as u32;
    let k: Vec<u32> = primes
        .iter()
        .map(|p| fraction(f64::from(*p).cbrt()))
        .collect();
    let mut h: [u32; 8] = std::array::from_fn(|i| fraction(f64::from(primes[i]).sqrt()));
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let choice = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(choice)
                .wrapping_add(k[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let majority = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            v = [
                t1.wrapping_add(s0.wrapping_add(majority)),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}

fn pinned(id: &str) -> &'static str {
    DECODED
        .lines()
        .find_map(|line| line.strip_prefix(id)?.strip_prefix('\t'))
        .unwrap()
        .trim()
}

#[wasm_bindgen_test]
fn photo_decode_matches_pinned_hash() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    for (id, bytes) in [("food-01", FOOD), ("nature-04", NATURE)] {
        let decoded = photo::decode(bytes).unwrap();
        assert_eq!(sha256_hex(&decoded.rgba), pinned(id), "{id}");
    }
}

#[wasm_bindgen_test]
fn session_reports_an_unresolved_photo_request() {
    let screen = r#"{"schema":"protodactyl/1","id":"one","name":"One","root":{"id":"root","type":"frame","size":{"w":"fill","h":"fill"},"children":[{"id":"shot","type":"image","src":"photo:food-999","size":{"w":80,"h":60}}]}}"#;
    let files = format!(
        r#"{{"protodactyl.json":{MANIFEST},"tokens.json":{TOKENS},"screens/one.json":{screen}}}"#
    );
    let mut session = Session::new(&files).unwrap();
    session.render("one", None, None, None, 1.0, false).unwrap();
    let warnings = session.warnings();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].starts_with("UNKNOWN_PHOTO at one/shot: "));
}
