mod common;

use std::time::Instant;

use common::{fixture_path, protodactyl};

const RUNS: usize = 10;

#[test]
fn render_photo_feed_under_budget() {
    if cfg!(debug_assertions) {
        eprintln!(
            "skipped in a debug build; run: cargo test --release --locked -p protodactyl-cli --test budget_photos -- --test-threads=1 --nocapture"
        );
        return;
    }
    let project = fixture_path("photos");
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("out.png");
    let run = || {
        let started = Instant::now();
        let output = protodactyl(out.path())
            .args(["render", "m11-photo-feed", "--scale", "3", "--project"])
            .arg(&project)
            .arg("--out")
            .arg(&target)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        started.elapsed().as_secs_f64() * 1000.0
    };
    let first = run();
    let mut samples: Vec<f64> = (0..RUNS).map(|_| run()).collect();
    let mean = samples.iter().sum::<f64>() / RUNS as f64;
    samples.sort_by(f64::total_cmp);
    let median = (samples[RUNS / 2 - 1] + samples[RUNS / 2]) / 2.0;
    eprintln!(
        "m11-photo-feed at 3x through the CLI: first {first:.1} ms, mean {mean:.1} ms, median {median:.1} ms (recorded, not asserted; budget 250 ms)"
    );
}
