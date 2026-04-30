use std::sync::{Arc, Mutex};
use bevy::prelude::*;

pub struct TerrainRawData {
    pub heights: Vec<f32>,
    pub width: usize,
    pub height: usize,
}

#[derive(Resource)]
pub struct TerrainState {
    pub pending: Arc<Mutex<Option<Result<TerrainRawData, String>>>>,
    pub mesh_entity: Option<Entity>,
    pub in_flight: bool,
}

impl Default for TerrainState {
    fn default() -> Self {
        Self {
            pending: Arc::new(Mutex::new(None)),
            mesh_entity: None,
            in_flight: false,
        }
    }
}
