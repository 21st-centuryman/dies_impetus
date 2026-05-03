mod physics;
mod terrain;
mod theme;
mod units;

use bevy::prelude::*;
use bevy_flair::FlairPlugin;
use physics::PhysicsPlugin;
use terrain::LantmäterietPlugin;
use theme::ThemePlugin;
use units::UnitsPlugin;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: String::from("Dies Impetus"),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(FlairPlugin)
        .add_plugins(ThemePlugin)
        .add_plugins(UnitsPlugin)
        .add_plugins(LantmäterietPlugin)
        .add_plugins(PhysicsPlugin)
        .run();
}
