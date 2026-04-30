pub mod fetch;
pub mod material;
pub mod mesh;
pub mod state;

pub use material::{TerrainMaterial, TerrainMaterialData};
pub use state::TerrainState;

use std::{sync::Arc, thread};
use bevy::prelude::*;
use crate::theme::{self, Theme};

// ─── Shared constants ─────────────────────────────────────────────────────────

pub const DEFAULT_LAT: f64 = 59.320;
pub const DEFAULT_LON: f64 = 18.068;

/// Render-mesh grid resolution (vertices per side).
pub const GRID: usize = 4096;

/// Vertical exaggeration. 1 world unit ≈ 60 m horizontal → 12.0 ≈ 5× exaggeration.
pub const HEIGHT_SCALE: f32 = 12.0;

/// World-space diameter of the terrain square.
pub const WORLD_SIZE: f32 = 1000.0;

/// Contour-line spacing in world-Y units (~14 bands over full height).
pub const CONTOUR_SPACING: f32 = HEIGHT_SCALE / 14.0;

// ─── Plugin ───────────────────────────────────────────────────────────────────

pub struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<TerrainMaterial>::default())
            .init_resource::<TerrainState>()
            .add_systems(Startup, start_fetch)
            .add_systems(Update, apply_terrain);
    }
}

// ─── Systems ──────────────────────────────────────────────────────────────────

fn start_fetch(mut state: ResMut<TerrainState>) {
    if state.in_flight { return; }
    state.in_flight = true;
    let pending = Arc::clone(&state.pending);
    thread::spawn(move || {
        let result = fetch::fetch_terrain(DEFAULT_LAT, DEFAULT_LON);
        if let Err(ref e) = result {
            error!("[fetch] failed: {e}");
        }
        *pending.lock().unwrap() = Some(result);
    });
}

fn apply_terrain(
    mut commands: Commands,
    mut state: ResMut<TerrainState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    theme: Res<Theme>,
) {
    let mut lock = state.pending.lock().unwrap();
    let Some(result) = lock.take() else { return };
    drop(lock);

    state.in_flight = false;

    match result {
        Err(e) => error!("[terrain] fetch error: {e}"),
        Ok(data) => {
            info!("[terrain] building mesh…");
            let mesh = mesh::build_terrain_mesh(&data);
            let mesh_h = meshes.add(mesh);

            let t = if *theme == Theme::Light { theme::light_theme() } else { theme::dark_theme() };
            let mat_h = materials.add(TerrainMaterial {
                data: TerrainMaterialData {
                    params: Vec4::new(CONTOUR_SPACING, 0.0, 0.0, 0.0),
                    ground_color: Vec4::new(t.ground.x, t.ground.y, t.ground.z, 0.0),
                    contour_color: Vec4::new(t.contour.x, t.contour.y, t.contour.z, 0.0),
                },
            });

            if let Some(old) = state.mesh_entity.take() {
                commands.entity(old).despawn();
            }
            let entity = commands.spawn((Mesh3d(mesh_h), MeshMaterial3d(mat_h))).id();
            state.mesh_entity = Some(entity);
            info!("[terrain] spawned entity {:?}", entity);
        }
    }
}
