// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 PAM_Edit Video contributors

//! PAM_Edit Video: the Random sheet, opened from a clip's menu. The person
//! ticks what is drawn at random - speed, zoom, position, flip, rotation -
//! sets each range or takes a ready-made strength, and applies it to the
//! clips in hand or to the whole timeline. The choices are remembered.

use crate::prefs::RandomOptions;
use crate::studio::Studio;
use crate::ui::RandomSheetData;

/// Everything that can happen to the Random sheet.
#[derive(Clone, Debug)]
pub enum RandomMsg {
    /// The clip menu's row, on this clip.
    Open(String),
    Close,
    /// A switch: 0 speed, 1 zoom, 2 position, 3 flip, 4 rotation.
    Toggled(i32, bool),
    /// A number: 0 speed from, 1 speed to, 2 zoom from, 3 zoom to, 4 flip
    /// chance, 5 rotation.
    ValueEdited(i32, f32),
    /// 0 light, 1 medium, 2 strong.
    Preset(i32),
    /// 0 the clips in hand, 1 every clip on the timeline.
    ScopeChanged(i32),
    Apply,
}

/// The Random sheet's state.
#[derive(Default)]
pub struct RandomPane {
    pub open: bool,
    /// The clip the menu was opened on.
    target: String,
    options: RandomOptions,
}

impl RandomPane {
    pub fn update(&mut self, msg: RandomMsg, studio: &mut Studio) {
        match msg {
            RandomMsg::Open(clip_id) => {
                self.open = true;
                self.target = clip_id;
                self.options = studio.prefs.random.clone().sane();
            }
            RandomMsg::Close => self.open = false,
            RandomMsg::Toggled(field, on) => {
                let options = &mut self.options;
                match field {
                    0 => options.speed = on,
                    1 => options.zoom = on,
                    2 => options.offset = on,
                    3 => options.flip = on,
                    4 => options.rotate = on,
                    _ => {}
                }
            }
            RandomMsg::ValueEdited(field, value) => {
                let value = f64::from(value);
                if !value.is_finite() {
                    return;
                }
                let options = &mut self.options;
                match field {
                    0 => options.speed_min = value,
                    1 => options.speed_max = value,
                    2 => options.zoom_min = value,
                    3 => options.zoom_max = value,
                    4 => options.flip_chance = value,
                    5 => options.rotate_max = value,
                    _ => {}
                }
            }
            RandomMsg::Preset(level) => self.options.preset(level.max(0) as usize),
            RandomMsg::ScopeChanged(scope) => self.options.scope = (scope.max(0) as usize).min(1),
            RandomMsg::Apply => {
                let options = std::mem::take(&mut self.options).sane();
                self.open = false;
                studio.prefs.random = options.clone();
                studio.prefs.save(&studio.host.dirs);
                let targets = self.targets(studio, &options);
                studio.randomize(&targets, &options);
            }
        }
    }

    /// The clips an Apply would change.
    fn targets(&self, studio: &Studio, options: &RandomOptions) -> Vec<String> {
        if options.scope == 1 {
            studio.unlocked_picture_clips()
        } else {
            studio.menu_targets(&self.target)
        }
    }

    /// The sheet as Slint shows it.
    pub fn data(&self, studio: &Studio) -> RandomSheetData {
        let options = &self.options;
        let count = if self.open {
            self.targets(studio, options).len()
        } else {
            0
        };
        RandomSheetData {
            open: self.open,
            speed: options.speed,
            speed_min: options.speed_min as f32,
            speed_max: options.speed_max as f32,
            zoom: options.zoom,
            zoom_min: options.zoom_min as f32,
            zoom_max: options.zoom_max as f32,
            offset: options.offset,
            flip: options.flip,
            flip_chance: options.flip_chance as f32,
            rotate: options.rotate,
            rotate_max: options.rotate_max as f32,
            scope: options.scope as i32,
            preset: options.preset_index() as i32,
            count: count as i32,
        }
    }
}
