use bevy::{
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

/// Uniform data sent to the GPU — must match `TerrainMaterial` in terrain.wgsl.
/// All fields are `Vec4` so alignment is trivially correct (16-byte stride).
#[derive(ShaderType, Clone, Debug)]
pub struct TerrainMaterialData {
    /// x = contour spacing (world-Y units); yzw = padding
    pub params: Vec4,
    /// xyz = ground/terrain base color; w = unused
    pub ground_color: Vec4,
    /// xyz = contour line color; w = unused
    pub contour_color: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct TerrainMaterial {
    #[uniform(0)]
    pub data: TerrainMaterialData,
}

impl Material for TerrainMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/terrain.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }
}
