# Pixel fixtures

`design/` is a small login screen (pixel-8, density 2.625, 1082x2402) with two text nodes, a `card`, a `block` and a 2x2 `dot`.

The PNGs are generated, not hand drawn. Regenerate them with:

    BLESS=1 cargo test -p protodactyl-compare --locked --test pixel bless_fixtures

The helper renders the mockup with the M1 renderer (`mockup.png`) and derives every capture from it by a synthetic perturbation:

- `capture-noise.png`, `capture-noise-wide.png`: the text boxes are bilinearly resampled by 0.5 and 1.0 logical px, standing in for a different rasterizer.
- `capture-moved.png`: the `block` is moved 6 logical px to the right.
- `capture-decoration.png`: the `card` is repainted `#E11D48`.
- `capture-text-defect.png`: the near-white background of the `title` box is tinted `#FBBF24`.

Without `BLESS=1` the helper does nothing. `fixtures_match_a_fresh_render` fails when `mockup.png` no longer equals a fresh render, which is the signal to bless again and review the PNG diffs by eye.

Capture JSON is built inside the test from the layout boxes, so there is no capture file here.
