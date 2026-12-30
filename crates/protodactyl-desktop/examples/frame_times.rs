//! Times the frames of a transition: `frame_times <project> <screen> <x> <y> [scale]`.

use protodactyl_desktop::editor::play::Play;
use protodactyl_desktop::logic::geometry::pt;
use protodactyl_desktop::project::store::Store;
use protodactyl_desktop::ui::preview::draw_frame;
use protodactyl_motion::Compositor;
use std::path::Path;
use std::time::Instant;

const FRAME_MS: f64 = 1000.0 / 60.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize, fallback: f64| {
        args.get(index)
            .and_then(|text| text.parse().ok())
            .unwrap_or(fallback)
    };
    let (Some(root), Some(screen)) = (args.first(), args.get(1)) else {
        eprintln!("frame_times <project> <screen> <x> <y> [scale]");
        std::process::exit(2);
    };
    let at = pt(number(2, 0.0), number(3, 0.0));
    let scale = number(4, 2.0);
    let store = Store::open(Path::new(root)).expect("a project");
    let mut play = Play::new(screen, None, None, false);
    let mut compositor = Compositor::default();
    let mut now = 0.0;
    for run in 0..6 {
        let mut times = Vec::new();
        loop {
            let started = Instant::now();
            play.tick(now);
            play.measure(&store);
            play.show(&store, scale, now);
            let Some(frame) = play.frame(&store, now) else {
                break;
            };
            let _ = draw_frame(&mut compositor, &frame, scale);
            times.push(started.elapsed().as_secs_f64() * 1000.0);
            now += FRAME_MS;
            if !frame.active {
                break;
            }
        }
        times.sort_by(f64::total_cmp);
        let part = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
        println!(
            "{}: {} frames, {:.1} ms median, {:.1} ms 95th percentile, {:.1} ms longest",
            play.state.screen(),
            times.len(),
            part(0.5),
            part(0.95),
            part(1.0)
        );
        if run % 2 == 0 {
            play.press(&store, at, at, now);
            now += FRAME_MS;
            play.release(&store, at, at, 1.0, now);
        } else {
            play.back();
        }
    }
}
