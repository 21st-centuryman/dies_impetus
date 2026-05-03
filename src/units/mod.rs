pub mod base;
pub mod inspect;
pub mod nato_svg;
pub mod panel;
pub mod spawn;

use bevy::prelude::*;
use inspect::InspectPlugin;
use panel::ScenePanelPlugin;
use spawn::SpawnPlugin;

pub struct UnitsPlugin;

impl Plugin for UnitsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(SpawnPlugin)
            .add_plugins(ScenePanelPlugin)
            .add_plugins(InspectPlugin);
    }
}
