mod physics;
mod terrain;
mod theme;

use bevy::prelude::*;
use physics::PhysicsPlugin;
use terrain::{DEFAULT_LAT, DEFAULT_LON, TerrainPlugin};
use theme::ThemePlugin;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: format!("{:.3}°N  {:.3}°E", DEFAULT_LAT, DEFAULT_LON),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(ThemePlugin)
        .add_plugins(TerrainPlugin)
        .add_plugins(PhysicsPlugin)
        .run();
}
