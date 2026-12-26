mod common;

use std::time::Instant;

use common::{copy_dir, fixture_path, protodactyl};

const BUDGET_MS: f64 = 250.0;
const RUNS: usize = 10;
const COMPARE_BUDGET_MS: f64 = 1500.0;

fn mean_render_ms(screen: &str) -> f64 {
    let project = fixture_path("render");
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("out.png");
    let run = || {
        let started = Instant::now();
        let output = protodactyl(out.path())
            .args(["render", screen, "--scale", "3", "--project"])
            .arg(&project)
            .arg("--out")
            .arg(&target)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{screen}");
        started.elapsed().as_secs_f64() * 1000.0
    };
    run();
    let total: f64 = (0..RUNS).map(|_| run()).sum();
    total / RUNS as f64
}

#[test]
fn render_means_stay_under_budget_at_density_three_in_release_builds() {
    if cfg!(debug_assertions) {
        eprintln!("skipped: run with cargo test --release -p protodactyl-cli --test budget");
        return;
    }
    for screen in ["login", "effects-cases", "cards-shadow"] {
        let mean = mean_render_ms(screen);
        eprintln!("{screen}: mean {mean:.1} ms");
        assert!(mean < BUDGET_MS, "{screen} mean {mean:.1} ms");
    }
}

#[test]
fn render_m10_perf_under_budget() {
    if cfg!(debug_assertions) {
        eprintln!("skipped: run with cargo test --release -p protodactyl-cli --test budget");
        return;
    }
    let mean = mean_render_ms("m10-perf");
    eprintln!("m10-perf: mean {mean:.1} ms");
    assert!(mean < BUDGET_MS, "m10-perf mean {mean:.1} ms");
}

fn mean_compare_ms() -> (Vec<f64>, f64) {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let project = tempfile::tempdir().unwrap();
    copy_dir(&manifest.join("../../examples/web"), project.path());
    let capture = project.path().join("capture");
    copy_dir(&manifest.join("tests/fixtures/budget/web-login"), &capture);
    let run = || {
        let started = Instant::now();
        let output = protodactyl(project.path())
            .args([
                "compare",
                "login",
                "--target",
                "web",
                "--capture",
                "capture",
            ])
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
    run();
    let samples: Vec<f64> = (0..RUNS).map(|_| run()).collect();
    let mean = samples.iter().sum::<f64>() / RUNS as f64;
    (samples, mean)
}

#[test]
fn compare_mean_stays_under_budget_in_release_builds() {
    if cfg!(debug_assertions) {
        eprintln!("skipped: run with cargo test --release -p protodactyl-cli --test budget");
        return;
    }
    let (samples, mean) = mean_compare_ms();
    let mut sorted = samples.clone();
    sorted.sort_by(f64::total_cmp);
    let median = (sorted[RUNS / 2 - 1] + sorted[RUNS / 2]) / 2.0;
    eprintln!("compare login: runs {samples:.1?} mean {mean:.1} ms median {median:.1} ms");
    assert!(mean < COMPARE_BUDGET_MS, "compare mean {mean:.1} ms");
}
