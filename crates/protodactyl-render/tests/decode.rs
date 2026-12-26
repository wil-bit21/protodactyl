use protodactyl_render::{Image, decode_png, encode_png};

#[test]
fn png_round_trip_keeps_straight_alpha() {
    let rgba = vec![
        255, 0, 0, 128, 0, 255, 0, 255, 0, 0, 255, 0, 10, 20, 30, 1, 200, 100, 50, 77, 1, 2, 3, 254,
    ];
    let image = Image {
        width: 3,
        height: 2,
        rgba,
    };
    let decoded = decode_png(&encode_png(&image)).unwrap();
    assert_eq!(decoded, image);
}

#[test]
fn decode_rejects_garbage() {
    assert!(decode_png(b"not a png").is_err());
}
