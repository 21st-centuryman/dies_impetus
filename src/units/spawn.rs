//! Shared unit spawning infrastructure.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

// ─── State ────────────────────────────────────────────────────────────────────

#[derive(Resource, Default)]
pub struct SpawnState {
    pub next_id: u32,
}

// ─── Components ───────────────────────────────────────────────────────────────

#[derive(Component)]
pub struct Billboard;

// ─── Plugin ───────────────────────────────────────────────────────────────────

pub struct SpawnPlugin;

impl Plugin for SpawnPlugin {
    fn build(&self, app: &mut App) { app.init_resource::<SpawnState>().add_systems(Update, billboard_face_camera); }
}

// ─── SVG → Bevy Image ─────────────────────────────────────────────────────────

/// Returns (width_px, height_px) of the SVG's natural size.
pub fn svg_natural_size(svg: &str) -> (f32, f32) {
    use resvg::usvg;
    let mut opt = usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_str(svg, &opt).expect("invalid SVG");
    let s = tree.size();
    (s.width(), s.height())
}

pub fn svg_to_image(svg: &str) -> Image {
    use resvg::{tiny_skia, usvg};

    let scale = 4.0_f32;

    let mut opt = usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_str(svg, &opt).expect("invalid SVG");
    let size = tree.size().to_int_size();

    let w = (size.width() as f32 * scale) as u32;
    let h = (size.height() as f32 * scale) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("pixmap alloc");
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());

    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixmap.take(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

// ─── Systems ──────────────────────────────────────────────────────────────────

fn billboard_face_camera(camera_q: Query<&GlobalTransform, With<Camera3d>>, mut billboard_q: Query<&mut Transform, With<Billboard>>) {
    let Ok(cam_tf) = camera_q.single() else { return };
    let cam_pos = cam_tf.translation();

    for mut tf in billboard_q.iter_mut() {
        let to_cam = cam_pos - tf.translation;
        let horizontal = Vec3::new(to_cam.x, 0.0, to_cam.z).normalize();
        tf.rotation = Quat::from_rotation_arc(Vec3::Z, horizontal);
    }
}
