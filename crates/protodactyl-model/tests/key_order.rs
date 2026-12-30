use protodactyl_model::{Node, Override, Tokens, from_json_bytes, to_canonical_bytes};

fn written(value: &impl serde::Serialize) -> String {
    String::from_utf8(to_canonical_bytes(value)).unwrap()
}

fn assert_order(text: &str, keys: &[&str]) {
    let at: Vec<usize> = keys
        .iter()
        .map(|key| text.find(&format!("\"{key}\"")).expect(key))
        .collect();
    assert!(at.is_sorted(), "{keys:?} in {text}");
}

#[test]
fn free_form_values_are_written_with_sorted_keys_in_every_build() {
    let node = r#"{"id":"a","type":"instance","component":"c","props":{"p":{"zone":1,"back":{"yard":1,"cart":2}}}}"#;
    let node: Node = from_json_bytes(node.as_bytes(), "node").unwrap();
    assert_order(&written(&node), &["back", "cart", "yard", "zone"]);

    let over = r#"{"target":"a","set":{"size":{"w":10,"h":20}}}"#;
    let over: Override = from_json_bytes(over.as_bytes(), "override").unwrap();
    assert_order(&written(&over), &["h", "w"]);
}

#[test]
fn tokens_are_written_with_sorted_keys_in_every_build() {
    let text = r##"{"$modes":["light"],"space":{"md":{"$value":16,"$type":"dimension","$description":"gap"}},"color":{"a":{"$type":"color","$value":"#FFFFFF"}}}"##;
    let tokens = Tokens::from_json(&serde_json::from_str(text).unwrap()).unwrap();
    let text = written(&tokens.to_json());
    assert_order(&text, &["$modes", "color", "space"]);
    assert_order(
        &text[text.find("space").unwrap()..],
        &["$description", "$type", "$value"],
    );
}
