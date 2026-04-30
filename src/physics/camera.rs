use bevy::{
    ecs::message::MessageReader,
    input::mouse::{MouseMotion, MouseWheel},
    prelude::*,
};
use crate::terrain::{HEIGHT_SCALE, WORLD_SIZE};

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, orbit);
    }
}

#[derive(Component)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub radius: f32,
    /// Horizontal rotation angle (radians).
    pub yaw: f32,
    /// Vertical angle above the horizon (radians).
    pub pitch: f32,
}

impl OrbitCamera {
    fn from_position(pos: Vec3, target: Vec3) -> Self {
        let d = pos - target;
        let radius = d.length();
        let pitch = (d.y / radius).asin();
        let yaw = d.x.atan2(d.z);
        Self { target, radius, yaw, pitch }
    }
}

fn setup(mut commands: Commands) {
    let cam_pos = Vec3::new(0.0, HEIGHT_SCALE * 2.2, WORLD_SIZE * 0.68);
    let target   = Vec3::new(0.0, HEIGHT_SCALE * 0.35, 0.0);
    commands.spawn((
        Camera3d::default(),
        Transform::from_translation(cam_pos).looking_at(target, Vec3::Y),
        OrbitCamera::from_position(cam_pos, target),
    ));
}

fn orbit(
    mut query: Query<(&mut Transform, &mut OrbitCamera)>,
    mut mouse_motion: MessageReader<MouseMotion>,
    mut scroll: MessageReader<MouseWheel>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
) {
    let Ok((mut transform, mut cam)) = query.single_mut() else { return };
    let dragging = mouse_buttons.pressed(MouseButton::Left);

    for ev in mouse_motion.read() {
        if dragging {
            cam.yaw   -= ev.delta.x * 0.005;
            cam.pitch  = (cam.pitch - ev.delta.y * 0.005)
                .clamp(-0.063, std::f32::consts::FRAC_PI_2 - 0.05);
        }
    }
    for ev in scroll.read() {
        cam.radius = (cam.radius * (1.0 - ev.y * 0.08)).clamp(10.0, 4000.0);
    }

    let (sin_yaw, cos_yaw) = cam.yaw.sin_cos();
    let (sin_pit, cos_pit) = cam.pitch.sin_cos();
    let offset = Vec3::new(
        cam.radius * cos_pit * sin_yaw,
        cam.radius * sin_pit,
        cam.radius * cos_pit * cos_yaw,
    );
    *transform = Transform::from_translation(cam.target + offset)
        .looking_at(cam.target, Vec3::Y);
}
