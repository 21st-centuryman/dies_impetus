mod behavior;
mod gym;
mod physics;
mod terrain;
mod theme;
mod units;

use bevy::prelude::*;
use terrain::{DEFAULT_LAT, DEFAULT_LON, TerrainPlugin};
use theme::ThemePlugin;
use physics::PhysicsPlugin;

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
