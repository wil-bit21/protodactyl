use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use protodactyl_layout::layout_screen;
use protodactyl_model::{
    Action, DiskAssets, ErrorCode, FlowLink, NodeAddress, Project, ProtodactylError, Result,
    ScreenRef, Transition, Trigger, resolve_screen,
};
use protodactyl_motion::{Change, Compositor, Frame, Player, PreviewState, Scene, Target};
use protodactyl_render::{BEZEL, Image, encode_png};
use protodactyl_text::FontSet;
use serde_json::json;

use crate::cli::PlayArgs;
use crate::commands::common::{internal, load};
use crate::commands::sheet::{GAP, WIDEST, join};
use crate::output::{emit_err, emit_ok};

const STEP: f64 = 1000.0 / 60.0;
const SETTLED: f64 = 60_000.0;
const TOUCH: f64 = 90.0;
const LONGEST: f64 = 4000.0;
const LOOPED: f64 = 1600.0;
const LOOPED_AFTER_TAP: f64 = 600.0;

struct Crew<'a> {
    project: &'a Project,
    args: &'a PlayArgs,
    scale: f64,
    fonts: FontSet,
    assets: DiskAssets,
}

impl Crew<'_> {
    fn scene(&mut self, screen: &str, state: Option<&str>, framed: bool) -> Result<Arc<Scene>> {
        let mut reference = ScreenRef::parse(screen)?;
        if let Some(state) = state {
            reference = ScreenRef::parse(&format!("{}@{state}", reference.screen))?;
        }
        let resolved = resolve_screen(
            self.project,
            &reference,
            self.args.mode.as_deref(),
            self.args.device.as_deref(),
        )?;
        let layout = layout_screen(&resolved, &mut self.fonts)?;
        let touch: BTreeSet<String> = self
            .project
            .flows
            .links
            .iter()
            .filter(|link| link.on != Trigger::AfterDelay && link.from.screen == reference.screen)
            .map(|link| path_of(&link.from))
            .collect();
        Scene::build(
            resolved,
            layout,
            self.scale,
            touch,
            framed,
            &mut self.fonts,
            &self.assets,
        )
        .map(Arc::new)
    }

    fn target(&mut self, state: &PreviewState) -> Result<Target> {
        let base = self.scene(state.screen(), state.state_of(state.screen()), true)?;
        let mut overlays = Vec::new();
        for (screen, position) in &state.overlays {
            let scene = self.scene(screen, state.state_of(screen), false)?;
            overlays.push((scene, *position));
        }
        Ok(Target { base, overlays })
    }
}

fn path_of(address: &NodeAddress) -> String {
    let path: Vec<String> = address.path.iter().map(ToString::to_string).collect();
    path.join("/")
}

struct Tap {
    screen: String,
    node: String,
    change: Change,
    after: Target,
}

struct Take {
    before: Target,
    tap: Option<Tap>,
}

impl Take {
    fn player(&self) -> (Player, f64) {
        let mut player = Player::new(self.before.clone(), 0.0);
        if self.tap.is_none() {
            return (player, 0.0);
        }
        player.frame(SETTLED);
        (player, SETTLED)
    }

    fn run(
        &self,
        crew: &mut Crew<'_>,
        times: &mut dyn Iterator<Item = f64>,
        see: &mut dyn FnMut(f64, Frame) -> Result<bool>,
    ) -> Result<()> {
        let (mut player, start) = self.player();
        let mut waiting = self.tap.as_ref();
        if let Some(tap) = waiting {
            let at = player
                .hit_rect(&tap.screen, &tap.node)
                .map_or((0.0, 0.0), |[x, y, w, h]| (x + w / 2.0, y + h / 2.0));
            player.press(&tap.screen, &tap.node, at, start);
        }
        for time in times {
            if let Some(tap) = waiting.take_if(|_| time >= TOUCH) {
                let now = start + TOUCH;
                player.frame(now);
                player.release(now);
                player.go(
                    tap.after.clone(),
                    &tap.change,
                    now,
                    &mut crew.fonts,
                    &crew.assets,
                )?;
            }
            if !see(time, player.frame(start + time))? {
                break;
            }
        }
        Ok(())
    }
}

fn no_link(address: &NodeAddress, project: &Project) -> ProtodactylError {
    let taps: Vec<String> = project
        .flows
        .links
        .iter()
        .filter(|link| link.from.screen == address.screen && link.on != Trigger::AfterDelay)
        .map(|link| link.from.to_string())
        .collect();
    let mut error = ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!("nothing happens on a tap of {address}: it has no flow link"),
    );
    error.hint = Some(if taps.is_empty() {
        format!(
            "add one with protodactyl flow link {address} --on tap --action navigate --to <screen>, or play the screen itself: protodactyl play {}",
            address.screen
        )
    } else {
        format!("links on this screen: {}", taps.join(", "))
    });
    error
}

fn way_in<'a>(project: &'a Project, screen: &str) -> Option<&'a FlowLink> {
    project
        .flows
        .links
        .iter()
        .find(|link| link.action == Action::Navigate && link.to.as_deref() == Some(screen))
}

fn take(crew: &mut Crew<'_>, target: &str) -> Result<(Take, Option<Transition>)> {
    let project = crew.project;
    if !target.contains('/') {
        let reference = ScreenRef::parse(target)?;
        let mut state = PreviewState::new(reference.screen.as_str());
        if let Some(name) = &reference.state {
            state
                .states
                .insert(reference.screen.to_string(), name.to_string());
        }
        let before = crew.target(&state)?;
        return Ok((Take { before, tap: None }, None));
    }
    let address = NodeAddress::parse(target)?;
    let link = project
        .flows
        .links
        .iter()
        .find(|link| link.from == address && link.on != Trigger::AfterDelay)
        .ok_or_else(|| no_link(&address, project))?;
    let screen = address.screen.to_string();
    let back = link.action == Action::Back;
    let entry = way_in(project, &screen).filter(|_| back);
    let mut state = PreviewState::new(&screen);
    if let Some(entry) = entry {
        state = PreviewState::new(entry.from.screen.as_str());
        state.history.push(screen.clone());
    }
    let before = crew.target(&state)?;
    state.follow(link, &|id| project.screens.contains_key(id));
    if let Some(message) = state.message {
        return Err(ProtodactylError::new(ErrorCode::InvalidValue, message));
    }
    let transition = link
        .transition
        .clone()
        .or_else(|| entry.and_then(|entry| entry.transition.clone()));
    let node = path_of(&address);
    let after = crew.target(&state)?;
    let tap = Tap {
        screen,
        node: node.clone(),
        change: Change {
            transition: transition.clone(),
            back,
            origin: Some(match entry {
                Some(entry) => path_of(&entry.from),
                None => node,
            }),
        },
        after,
    };
    Ok((
        Take {
            before,
            tap: Some(tap),
        },
        transition,
    ))
}

fn span(crew: &mut Crew<'_>, take: &Take, transition: Option<&Transition>) -> Result<f64> {
    let mut end = None;
    let mut steps = (0..).map(|step| f64::from(step) * STEP);
    take.run(crew, &mut steps, &mut |time, frame| {
        if !frame.active && (take.tap.is_none() || time > TOUCH) {
            end = Some(time);
        }
        Ok(end.is_none() && time < LONGEST)
    })?;
    Ok(match (end, &take.tap) {
        (Some(end), _) => end,
        (None, None) => LOOPED,
        (None, Some(_)) => {
            TOUCH + transition.map_or(LOOPED_AFTER_TAP, |step| f64::from(step.duration) * 1.2)
        }
    })
}

fn film(crew: &mut Crew<'_>, take: &Take, times: &[f64]) -> Result<Vec<Image>> {
    let mut compositor = Compositor::default();
    let mut images = Vec::with_capacity(times.len());
    let scale = crew.scale;
    take.run(crew, &mut times.iter().copied(), &mut |_, frame| {
        let picture = compositor
            .draw(&frame, scale)
            .ok_or_else(|| internal("cannot draw this frame"))?;
        let straight = picture.pixels().iter().map(|pixel| pixel.demultiply());
        images.push(Image {
            width: picture.width(),
            height: picture.height(),
            rgba: straight
                .flat_map(|ink| [ink.red(), ink.green(), ink.blue(), ink.alpha()])
                .collect(),
        });
        Ok(true)
    })?;
    Ok(images)
}

fn destination(root: &Path, args: &PlayArgs) -> (String, PathBuf) {
    if let Some(path) = &args.out {
        return (path.to_string_lossy().replace('\\', "/"), path.clone());
    }
    let name = args.target.replace('/', ".");
    let label = format!("design/.protodactyl/renders/_play-{name}.png");
    let path = root.join(&label);
    (label, path)
}

struct Film {
    label: String,
    times: Vec<f64>,
    span: f64,
    width: u32,
    height: u32,
}

fn shoot(root: &Path, project: &Project, args: &PlayArgs) -> Result<Film> {
    if args
        .scale
        .is_some_and(|scale| !(0.05..=4.0).contains(&scale))
    {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            "--scale must be between 0.05 and 4",
        ));
    }
    let assets = DiskAssets::new(project.design_dir());
    let fonts = FontSet::from_project(&project.manifest, &assets)?;
    let screen = args.target.split('/').next().unwrap_or(&args.target);
    let device = resolve_screen(
        project,
        &ScreenRef::parse(screen)?,
        args.mode.as_deref(),
        args.device.as_deref(),
    )?
    .device;
    let count = f64::from(args.frames);
    let room = (f64::from(WIDEST) - f64::from(GAP) * (count - 1.0)) / count;
    let fitting = ((room.floor() - 2.0) / (device.width + BEZEL * 2.0)).min(1.0);
    let mut crew = Crew {
        project,
        args,
        scale: args.scale.unwrap_or(fitting),
        fonts,
        assets,
    };
    let (take, transition) = take(&mut crew, &args.target)?;
    let span = match args.ms {
        Some(ms) => f64::from(ms),
        None => span(&mut crew, &take, transition.as_ref())?,
    };
    let last = f64::from(args.frames - 1);
    let times: Vec<f64> = (0..args.frames)
        .map(|at| (span * f64::from(at) / last).round())
        .collect();
    let strip = join(&film(&mut crew, &take, &times)?);
    let (label, path) = destination(root, args);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(internal)?;
    }
    std::fs::write(&path, encode_png(&strip)).map_err(|error| {
        ProtodactylError::new(
            ErrorCode::Io,
            format!("cannot write {}: {error}", path.display()),
        )
    })?;
    Ok(Film {
        label,
        times,
        span,
        width: strip.width,
        height: strip.height,
    })
}

pub fn run(json_output: bool, project_root: Option<PathBuf>, args: PlayArgs) -> i32 {
    let (root, project) = match load(project_root) {
        Ok(project) => project,
        Err(error) => return emit_err(json_output, &error),
    };
    let film = match shoot(&root, &project, &args) {
        Ok(film) => film,
        Err(error) => return emit_err(json_output, &error),
    };
    let times: Vec<String> = film.times.iter().map(|time| format!("{time}")).collect();
    let text = format!(
        "played {} for {} ms\npicture {} (left to right, ms: {})",
        args.target,
        film.span.round(),
        film.label,
        times.join(", ")
    );
    let data = json!({
        "file": film.label,
        "ms": film.span.round(),
        "times": film.times,
        "width": film.width,
        "height": film.height,
    });
    emit_ok(json_output, data, Vec::new(), || text)
}
