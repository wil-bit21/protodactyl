use std::collections::BTreeSet;
use std::sync::Arc;

use protodactyl_layout::layout_screen;
use protodactyl_model::{
    Assets, Direction, Project, ScreenRef, Transition, TransitionType, resolve_screen,
};
use protodactyl_motion::{Change, Compositor, Player, Scene, Target};
use protodactyl_render::{Image, RenderOptions, encode_png, render_image};
use protodactyl_text::FontSet;
use tiny_skia::Pixmap;

struct NoAssets;

impl Assets for NoAssets {
    fn read(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }
}

const HOME: &str = r##"{"schema":"protodactyl/1","id":"home","name":"Home","root":{"id":"root","type":"frame",
"layout":{"mode":"column","gap":12,"padding":16},"safeArea":["top"],"size":{"w":"fill","h":"fill"},"fill":"#FAFAFA","children":[
{"id":"title","type":"text","text":"Home","style":{"fontFamily":"Inter","fontSize":28,"fontWeight":600,"lineHeight":34}},
{"id":"pill","type":"rect","size":{"w":120,"h":44},"fill":"#2563EB","radius":22},
{"id":"card","type":"frame","size":{"w":"fill","h":120},"fill":"#FFFFFF","radius":16,"opacity":0.9,"effects":[{"type":"drop-shadow","x":0,"y":4,"blur":12,"spread":0,"color":"#00000033"}],
 "layout":{"mode":"row","gap":8,"padding":12},"children":[{"id":"dot","type":"ellipse","size":{"w":24,"h":24},"fill":"#E11D48","motion":{"loop":{"type":"spin"}}}]},
{"id":"list","type":"frame","size":{"w":"fill","h":300},"layout":{"mode":"column","gap":8},"scroll":{"axis":"y"},"motion":{"enter":{"type":"slide-up","stagger":40}},"children":[
{"id":"a","type":"rect","size":{"w":"fill","h":140},"fill":"#DDDDDD","radius":8},
{"id":"b","type":"rect","size":{"w":"fill","h":140},"fill":"#BBBBBB","radius":8},
{"id":"c","type":"rect","size":{"w":"fill","h":140},"fill":"#999999","radius":8}]}]},
"states":{"on":{"overrides":[{"target":"pill","set":{"size.w":200,"fill":"#16A34A"}},{"target":"title","set":{"text":"Done"}},{"target":"card","set":{"visible":false}}]}}}"##;
const DETAIL: &str = r##"{"schema":"protodactyl/1","id":"detail","name":"Detail","root":{"id":"root","type":"frame",
"layout":{"mode":"column","gap":12,"padding":24},"safeArea":["top"],"size":{"w":"fill","h":"fill"},"fill":"#111827","children":[
{"id":"pill","type":"rect","size":{"w":240,"h":90},"fill":"#F59E0B","radius":12}]}}"##;

fn project() -> Project {
    let manifest = r#"{"schema":"protodactyl/1","name":"T","defaultDevice":"iphone-15","targets":["flutter"],"fonts":[]}"#;
    let files = [
        ("protodactyl.json", manifest),
        ("screens/home.json", HOME),
        ("screens/detail.json", DETAIL),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
    .collect();
    Project::from_files(files, std::path::PathBuf::new()).unwrap()
}

struct Rig {
    project: Project,
    fonts: FontSet,
}

impl Rig {
    fn new() -> Rig {
        let project = project();
        let fonts = FontSet::from_project(&project.manifest, &NoAssets).unwrap();
        Rig { project, fonts }
    }

    fn scene(&mut self, reference: &str, touch: &[&str]) -> Arc<Scene> {
        let reference = ScreenRef::parse(reference).unwrap();
        let resolved = resolve_screen(&self.project, &reference, None, None).unwrap();
        let layout = layout_screen(&resolved, &mut self.fonts).unwrap();
        let touch: BTreeSet<String> = touch.iter().map(|id| (*id).to_string()).collect();
        Arc::new(
            Scene::build(
                resolved,
                layout,
                1.0,
                touch,
                true,
                &mut self.fonts,
                &NoAssets,
            )
            .unwrap(),
        )
    }

    fn still(&mut self, reference: &str) -> Vec<u8> {
        let reference = ScreenRef::parse(reference).unwrap();
        let resolved = resolve_screen(&self.project, &reference, None, None).unwrap();
        let layout = layout_screen(&resolved, &mut self.fonts).unwrap();
        let options = RenderOptions {
            frame: true,
            system_ui: true,
            ..RenderOptions::default()
        };
        render_image(&resolved, &layout, &mut self.fonts, &NoAssets, &options)
            .unwrap()
            .rgba
    }
}

fn base(scene: &Arc<Scene>) -> Target {
    Target {
        base: scene.clone(),
        overlays: Vec::new(),
    }
}

fn bytes(pixmap: &Pixmap) -> Vec<u8> {
    let straight = pixmap.pixels().iter().map(|pixel| pixel.demultiply());
    straight
        .flat_map(|c| [c.red(), c.green(), c.blue(), c.alpha()])
        .collect()
}

fn differing(a: &[u8], b: &[u8], allow: u8) -> usize {
    assert_eq!(a.len(), b.len());
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > allow))
        .count()
}

fn step(kind: TransitionType) -> Change {
    Change {
        transition: Some(Transition {
            r#type: kind,
            duration: 300,
            easing: None,
            direction: None,
        }),
        back: false,
        origin: Some("pill".to_string()),
    }
}

const ALL: [TransitionType; 11] = [
    TransitionType::Instant,
    TransitionType::Push,
    TransitionType::Slide,
    TransitionType::Dissolve,
    TransitionType::Modal,
    TransitionType::Zoom,
    TransitionType::SharedAxis,
    TransitionType::FadeThrough,
    TransitionType::Expand,
    TransitionType::Smart,
    TransitionType::Push,
];

#[test]
fn a_settled_screen_matches_the_still_render() {
    let mut rig = Rig::new();
    for name in ["home", "home@on", "detail"] {
        let scene = rig.scene(name, &["pill", "card"]);
        let mut player = Player::new(base(&scene), 0.0);
        let mut compositor = Compositor::default();
        let frame = player.frame(9000.0);
        let played = bytes(compositor.draw(&frame, 1.0).unwrap());
        let still = rig.still(name);
        let wrong = differing(&played, &still, 3);
        if let Some(folder) = std::env::var_os("MOTION_OUT") {
            for (kind, rgba) in [("played", &played), ("still", &still)] {
                let canvas = compositor.draw(&frame, 1.0).unwrap();
                let image = Image {
                    width: canvas.width(),
                    height: canvas.height(),
                    rgba: rgba.clone(),
                };
                let path = std::path::Path::new(&folder).join(format!("{name}-{kind}.png"));
                std::fs::write(path, encode_png(&image)).unwrap();
            }
        }
        assert!(wrong <= 24, "{name}: {wrong} pixels differ");
    }
}

#[test]
fn every_transition_moves_and_ends_on_the_new_screen() {
    let mut rig = Rig::new();
    let (home, detail) = (rig.scene("home", &["pill"]), rig.scene("detail", &[]));
    let (first, last) = (rig.still("home"), rig.still("detail"));
    for kind in ALL {
        let mut player = Player::new(base(&home), 0.0);
        let mut compositor = Compositor::default();
        player.frame(9000.0);
        player
            .go(
                base(&detail),
                &step(kind),
                9000.0,
                &mut rig.fonts,
                &NoAssets,
            )
            .unwrap();
        let middle = bytes(compositor.draw(&player.frame(9110.0), 1.0).unwrap());
        if kind != TransitionType::Instant {
            assert!(
                differing(&middle, &first, 3) > 2000,
                "{kind:?} did not start"
            );
            assert!(
                differing(&middle, &last, 3) > 2000,
                "{kind:?} jumped to the end"
            );
        }
        let end = player.frame(9400.0);
        assert!(!end.active, "{kind:?} is still running");
        let ended = bytes(compositor.draw(&end, 1.0).unwrap());
        assert!(
            differing(&ended, &last, 3) <= 24,
            "{kind:?} ended elsewhere"
        );

        let back = Change {
            back: true,
            ..Change::default()
        };
        player
            .go(base(&home), &back, 9400.0, &mut rig.fonts, &NoAssets)
            .unwrap();
        player.frame(9500.0);
        let home_again = bytes(compositor.draw(&player.frame(18400.0), 1.0).unwrap());
        assert!(differing(&home_again, &first, 3) <= 1200, "{kind:?} back");
    }
}

#[test]
fn a_transition_starts_where_the_old_screen_was() {
    let mut rig = Rig::new();
    let (home, detail) = (rig.scene("detail", &[]), rig.scene("home@on", &[]));
    let first = rig.still("detail");
    for kind in ALL
        .into_iter()
        .filter(|kind| *kind != TransitionType::Instant)
    {
        let mut player = Player::new(base(&home), 0.0);
        player.frame(0.0);
        player
            .go(base(&detail), &step(kind), 10.0, &mut rig.fonts, &NoAssets)
            .unwrap();
        let mut compositor = Compositor::default();
        let start = bytes(compositor.draw(&player.frame(10.0), 1.0).unwrap());
        let wrong = differing(&start, &first, 3);
        assert!(
            wrong <= 400,
            "{kind:?}: {wrong} pixels jump on the first frame"
        );
    }
}

#[test]
fn a_state_change_morphs_the_layer_that_changed() {
    let mut rig = Rig::new();
    let (off, on) = (rig.scene("home", &[]), rig.scene("home@on", &[]));
    let mut player = Player::new(base(&off), 0.0);
    player.frame(9000.0);
    player
        .go(
            base(&on),
            &Change::default(),
            9000.0,
            &mut rig.fonts,
            &NoAssets,
        )
        .unwrap();
    let frame = serde_json::to_value(player.frame(9060.0)).unwrap();
    let text = frame.to_string();
    let mut widths = Vec::new();
    fn walk(value: &serde_json::Value, widths: &mut Vec<f64>) {
        if value["op"] == "fill"
            && value["fill"]["b"]
                .as_f64()
                .is_some_and(|b| b > 80.0 && b < 235.0)
        {
            widths.extend(value["rect"][2].as_f64());
        }
        for child in value["ops"].as_array().into_iter().flatten() {
            walk(child, widths);
        }
    }
    walk(&frame, &mut widths);
    assert!(
        widths.iter().any(|w| *w > 125.0 && *w < 195.0),
        "{widths:?} {text}"
    );
}

#[test]
fn scrolling_moves_the_list_and_stops_at_its_end() {
    let mut rig = Rig::new();
    let home = rig.scene("home", &["c"]);
    let mut player = Player::new(base(&home), 0.0);
    player.frame(9000.0);
    assert!(player.hit_rect("home", "c").is_some());
    let before = player.hit_rect("home", "c").unwrap();
    let at = (before[0] + 10.0, before[1] + 2.0);
    assert!(player.wheel(at, (0.0, 60.0), 9000.0));
    let after = player.hit_rect("home", "c").unwrap();
    assert!((before[1] - after[1] - 60.0).abs() < 0.01);
    assert!(player.wheel(at, (0.0, 5000.0), 9010.0));
    assert!(!player.wheel(at, (0.0, 10.0), 9020.0));
    let end = player.hit_rect("home", "c").unwrap();
    assert!((end[3] - 140.0).abs() < 0.01, "{end:?}");
    assert!(player.grab(at, (0.0, -5.0)));
    player.drag((0.0, -5.0), 9030.0);
    player.let_go((0.0, -1.0), 9040.0);
    assert!(player.frame(9060.0).active);
    player.frame(14000.0);
    let rest = player.hit_rect("home", "a").unwrap();
    assert!((rest[3] - 140.0).abs() < 0.01, "{rest:?}");
}

#[test]
fn a_press_shows_and_fades() {
    let mut rig = Rig::new();
    let scene = rig.scene("detail", &["pill"]);
    let still = rig.still("detail");
    let mut player = Player::new(base(&scene), 0.0);
    let mut compositor = Compositor::default();
    player.press("detail", "pill", (60.0, 120.0), 100.0);
    let down = bytes(compositor.draw(&player.frame(300.0), 1.0).unwrap());
    assert!(differing(&down, &still, 3) > 4000);
    player.release(310.0);
    let rest = player.frame(900.0);
    assert!(!rest.active);
    assert!(differing(&bytes(compositor.draw(&rest, 1.0).unwrap()), &still, 3) <= 24);
}

#[test]
fn reduced_motion_only_fades() {
    let mut rig = Rig::new();
    let (home, detail) = (rig.scene("home", &[]), rig.scene("detail", &[]));
    let mut player = Player::new(base(&home), 0.0);
    player.reduced = true;
    assert!(!player.frame(0.0).active);
    player
        .go(
            base(&detail),
            &step(TransitionType::Push),
            10.0,
            &mut rig.fonts,
            &NoAssets,
        )
        .unwrap();
    assert!(player.frame(20.0).active);
    assert!(!player.frame(140.0).active);
}

#[test]
fn direction_turns_a_push_around() {
    let mut rig = Rig::new();
    let (home, detail) = (rig.scene("home", &[]), rig.scene("detail", &[]));
    let offsets: Vec<f64> = [Direction::Left, Direction::Right]
        .into_iter()
        .map(|direction| {
            let mut player = Player::new(base(&home), 0.0);
            let mut change = step(TransitionType::Push);
            change.transition.as_mut().unwrap().direction = Some(direction);
            player
                .go(base(&detail), &change, 0.0, &mut rig.fonts, &NoAssets)
                .unwrap();
            let frame = serde_json::to_value(player.frame(20.0)).unwrap();
            frame["ops"][0]["ops"][1]["matrix"][4].as_f64().unwrap()
        })
        .collect();
    assert!(offsets[0] > 0.0 && offsets[1] < 0.0, "{offsets:?}");
}

#[test]
fn drawing_in_bands_gives_the_same_picture() {
    let mut rig = Rig::new();
    let (home, detail) = (rig.scene("home", &["pill"]), rig.scene("detail", &[]));
    for kind in ALL {
        let mut player = Player::new(base(&home), 0.0);
        let mut compositor = Compositor::default();
        player.frame(9000.0);
        player
            .go(
                base(&detail),
                &step(kind),
                9000.0,
                &mut rig.fonts,
                &NoAssets,
            )
            .unwrap();
        let frame = player.frame(9110.0);
        let whole = compositor.draw(&frame, 1.0).unwrap();
        let (size, whole) = ((whole.width(), whole.height()), whole.data().to_vec());
        for threads in [1, 3, 8] {
            let (width, height, bands) = compositor.draw_on(&frame, 1.0, threads, |_| {}).unwrap();
            assert_eq!((width, height), size);
            // A curve cut by the edge of a band has slightly other soft pixels.
            let wrong = differing(&bands, &whole, 12);
            assert_eq!(wrong, 0, "{kind:?} on {threads} threads");
        }
    }
}
