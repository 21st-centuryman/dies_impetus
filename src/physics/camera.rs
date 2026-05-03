use crate::terrain::{HEIGHT_SCALE, WORLD_SIZE};
use bevy::{
    ecs::message::MessageReader,
    input::mouse::{MouseMotion, MouseWheel},
    prelude::*,
};

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, orbit);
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
    /// True when the current left-drag started on a UI element.
    drag_blocked: bool,
}

impl OrbitCamera {
    fn from_position(pos: Vec3, target: Vec3) -> Self {
        let d = pos - target;
        let radius = d.length();
        let pitch = (d.y / radius).asin();
        let yaw = d.x.atan2(d.z);
        Self {
            target,
            radius,
            yaw,
            pitch,
            drag_blocked: false,
        }
    }
}

fn setup(mut commands: Commands) {
    let cam_pos = Vec3::new(0.0, HEIGHT_SCALE * 2.2, WORLD_SIZE * 0.68);
    let target = Vec3::new(0.0, HEIGHT_SCALE * 0.35, 0.0);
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
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    interactions: Query<&Interaction>,
) {
    let Ok((mut transform, mut cam)) = query.single_mut() else {
        return;
    };

    // Lock out camera drag for the entire press if it started on a UI element.
    if mouse_buttons.just_pressed(MouseButton::Left) {
        cam.drag_blocked = interactions.iter().any(|i| *i == Interaction::Pressed);
    }
    if mouse_buttons.just_released(MouseButton::Left) {
        cam.drag_blocked = false;
    }

    let dragging = mouse_buttons.pressed(MouseButton::Left) && !cam.drag_blocked;

    let pan_speed = cam.radius * 0.8 * time.delta_secs();
    let forward = Vec3::new(cam.yaw.sin(), 0.0, cam.yaw.cos());
    let right = Vec3::new(cam.yaw.cos(), 0.0, -cam.yaw.sin());
    if keys.pressed(KeyCode::KeyW) {
        cam.target += forward * pan_speed;
    }
    if keys.pressed(KeyCode::KeyS) {
        cam.target -= forward * pan_speed;
    }
    if keys.pressed(KeyCode::KeyA) {
        cam.target -= right * pan_speed;
    }
    if keys.pressed(KeyCode::KeyD) {
        cam.target += right * pan_speed;
    }
    for ev in mouse_motion.read() {
        if dragging {
            cam.yaw -= ev.delta.x * 0.005;
            cam.pitch =
                (cam.pitch - ev.delta.y * 0.005).clamp(0.05, std::f32::consts::FRAC_PI_2 - 0.05);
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
    let cam_pos = (cam.target + offset).max(Vec3::new(f32::NEG_INFINITY, 2.0, f32::NEG_INFINITY));
    *transform = Transform::from_translation(cam_pos).looking_at(cam.target, Vec3::Y);
}
