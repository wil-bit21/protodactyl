use std::collections::BTreeMap;
use std::sync::Arc;

use protodactyl_model::{Assets, OverlayPosition, Result, Transition};
use protodactyl_motion::{Change, Frame, Player, Raster, Rect, Scene, Target, layers_in};
use protodactyl_text::FontSet;
use serde::Deserialize;

const SCENES: usize = 12;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CastOverlay {
    pub screen: String,
    #[serde(default)]
    pub state: Option<String>,
    pub position: OverlayPosition,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cast {
    pub screen: String,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub overlays: Vec<CastOverlay>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub device: Option<String>,
    pub scale: f64,
    #[serde(default)]
    pub framed: bool,
    #[serde(default)]
    pub reduced: bool,
    #[serde(default)]
    pub transition: Option<Transition>,
    #[serde(default)]
    pub back: bool,
    #[serde(default)]
    pub origin: Option<String>,
}

pub type SceneKey = (String, Option<String>, bool);
type Setting = (Option<String>, Option<String>, u64, bool, u64);

#[derive(Default)]
pub struct Stage {
    setting: Option<Setting>,
    scenes: BTreeMap<SceneKey, (u64, Arc<Scene>)>,
    clock: u64,
    player: Option<Player>,
    rasters: BTreeMap<u32, Arc<Raster>>,
}

impl Stage {
    pub fn close(&mut self) {
        *self = Stage::default();
    }

    pub fn refresh(&mut self, cast: &Cast, edition: u64) {
        let setting = (
            cast.mode.clone(),
            cast.device.clone(),
            cast.scale.to_bits(),
            cast.framed,
            edition,
        );
        if self.setting.as_ref() != Some(&setting) {
            let moved = self
                .setting
                .as_ref()
                .is_some_and(|old| (&old.1, old.2, old.3) != (&setting.1, setting.2, setting.3));
            if moved {
                self.player = None;
            }
            self.scenes.clear();
            self.setting = Some(setting);
        }
    }

    pub fn scene(&mut self, key: &SceneKey) -> Option<Arc<Scene>> {
        self.clock += 1;
        let entry = self.scenes.get_mut(key)?;
        entry.0 = self.clock;
        Some(entry.1.clone())
    }

    pub fn keep(&mut self, key: SceneKey, scene: Arc<Scene>) {
        if self.scenes.len() >= SCENES
            && let Some(oldest) = self
                .scenes
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(key, _)| key.clone())
        {
            self.scenes.remove(&oldest);
        }
        self.scenes.insert(key, (self.clock, scene));
    }

    pub fn show(
        &mut self,
        mut scenes: Vec<Arc<Scene>>,
        cast: &Cast,
        now: f64,
        fonts: &mut FontSet,
        assets: &dyn Assets,
    ) -> Result<()> {
        let base = scenes.remove(0);
        let positions = cast.overlays.iter().map(|overlay| overlay.position);
        let target = Target {
            base,
            overlays: scenes.into_iter().zip(positions).collect(),
        };
        let change = Change {
            transition: cast.transition.clone(),
            back: cast.back,
            origin: cast.origin.clone(),
        };
        match &mut self.player {
            Some(player) => {
                player.reduced = cast.reduced;
                player.go(target, &change, now, fonts, assets)
            }
            None => {
                let mut player = Player::new(target, now);
                player.reduced = cast.reduced;
                self.player = Some(player);
                Ok(())
            }
        }
    }

    pub fn player(&mut self) -> Option<&mut Player> {
        self.player.as_mut()
    }

    pub fn frame(&mut self, now: f64) -> Option<Frame> {
        let frame = self.player.as_mut()?.frame(now);
        self.rasters.clear();
        let rasters = &mut self.rasters;
        layers_in(&frame.ops, &mut |raster| {
            rasters.insert(raster.id, raster.clone());
        });
        Some(frame)
    }

    pub fn raster(&self, id: u32) -> Option<&Arc<Raster>> {
        self.rasters.get(&id)
    }

    pub fn hit_rects(&self, screen: &str, ids: &[String]) -> BTreeMap<String, Rect> {
        let Some(player) = &self.player else {
            return BTreeMap::new();
        };
        ids.iter()
            .filter_map(|id| Some((id.clone(), player.hit_rect(screen, id)?)))
            .collect()
    }
}
