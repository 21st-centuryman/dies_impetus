//! Unit inspection — click a billboard to open an info panel and focus camera.
//! Click outside the panel to restore the camera.

use bevy::{prelude::*, window::PrimaryWindow};
use bevy_flair::prelude::*;

use crate::physics::camera::OrbitCamera;
use crate::units::base::{Affiliation, UnitBase};
use crate::units::panel::PlacementConfig;
use crate::units::spawn::Billboard;

// ─── Components ───────────────────────────────────────────────────────────────

/// World-space mesh dimensions; stored on every placed billboard.
#[derive(Component, Clone, Copy)]
pub struct BillboardSize {
    pub w: f32,
    pub h: f32,
}

/// Root of the floating info panel.
#[derive(Component)]
struct InspectPanel {
    unit: Entity,
}

/// Drag handle at the top of the inspect panel.
#[derive(Component)]
struct InspectDragBar;

// ─── Resources ────────────────────────────────────────────────────────────────

/// Saved camera state so we can restore it on dismiss.
#[derive(Resource, Default)]
pub struct FocusState {
    pub unit: Option<Entity>,
    saved_target: Vec3,
    saved_radius: f32,
    saved_yaw: f32,
    saved_pitch: f32,
}

/// Drag state for the inspect panel.
#[derive(Resource, Default)]
struct InspectPanelDrag {
    dragging: bool,
    drag_offset: Vec2,
    /// True after user has manually moved the panel; stops auto-sync.
    user_moved: bool,
}

#[derive(Resource, Default)]
struct InspectTracker {
    press_pos: Option<Vec2>,
    did_drag: bool,
}

// ─── Plugin ───────────────────────────────────────────────────────────────────

pub struct InspectPlugin;

impl Plugin for InspectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FocusState>()
            .init_resource::<InspectTracker>()
            .init_resource::<InspectPanelDrag>()
            .add_systems(
                Update,
                (
                    track_inspect_drag,
                    handle_unit_click,
                    drag_inspect_panel,
                    sync_panel_position,
                    cleanup_stale_focus,
                ),
            );
    }
}

// ─── Systems ─────────────────────────────────────────────────────────────────

fn track_inspect_drag(mut tracker: ResMut<InspectTracker>, mouse: Res<ButtonInput<MouseButton>>, windows: Query<&Window, With<PrimaryWindow>>) {
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };

    if mouse.just_pressed(MouseButton::Left) {
        tracker.press_pos = Some(cursor);
        tracker.did_drag = false;
    }
    if mouse.pressed(MouseButton::Left) {
        if let Some(press) = tracker.press_pos {
            if (cursor - press).length() > 4.0 {
                tracker.did_drag = true;
            }
        }
    }
}

fn drag_inspect_panel(
    mut drag: ResMut<InspectPanelDrag>,
    dragbar_q: Query<&Interaction, With<InspectDragBar>>,
    mut panel_q: Query<&mut Node, With<InspectPanel>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };

    if let Ok(interaction) = dragbar_q.single() {
        if *interaction == Interaction::Pressed && !drag.dragging {
            if let Ok(node) = panel_q.single() {
                if let (Val::Px(x), Val::Px(y)) = (node.left, node.top) {
                    drag.drag_offset = cursor - Vec2::new(x, y);
                    drag.dragging = true;
                }
            }
        }
    }

    if !mouse.pressed(MouseButton::Left) {
        drag.dragging = false;
    }

    if drag.dragging {
        let new_pos = cursor - drag.drag_offset;
        drag.user_moved = true;
        if let Ok(mut node) = panel_q.single_mut() {
            node.left = Val::Px(new_pos.x);
            node.top = Val::Px(new_pos.y);
        }
    }
}

fn handle_unit_click(
    mut commands: Commands,
    mut focus: ResMut<FocusState>,
    mut drag: ResMut<InspectPanelDrag>,
    mut cam_q: Query<&mut OrbitCamera>,
    tracker: Res<InspectTracker>,
    mouse: Res<ButtonInput<MouseButton>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    billboard_q: Query<(Entity, &GlobalTransform, &BillboardSize, &UnitBase), With<Billboard>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    interactions: Query<&Interaction>,
    cfg: Res<PlacementConfig>,
    panel_q: Query<Entity, With<InspectPanel>>,
    asset_server: Res<AssetServer>,
) {
    if !mouse.just_released(MouseButton::Left) {
        return;
    }
    if tracker.did_drag {
        return;
    }
    if cfg.active {
        return;
    }

    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };
    let Ok((camera, cam_tf)) = camera_q.single() else { return };
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else { return };

    let cam_pos = cam_tf.translation();

    struct Hit {
        entity: Entity,
        id: u32,
        aff: Affiliation,
        unit_pos: Option<(i32, i32, i32)>,
        world_pos: Vec3,
    }

    let mut best: Option<(f32, Hit)> = None;

    for (entity, gtf, size, ub) in &billboard_q {
        let center = gtf.translation();
        let to_cam = cam_pos - center;
        let normal = Vec3::new(to_cam.x, 0.0, to_cam.z).normalize_or_zero();
        if normal == Vec3::ZERO {
            continue;
        }

        let denom = ray.direction.dot(normal);
        if denom.abs() < 1e-6 {
            continue;
        }

        let t = (center - ray.origin).dot(normal) / denom;
        if t < 0.0 {
            continue;
        }
        if best.as_ref().map_or(false, |(bt, _)| t >= *bt) {
            continue;
        }

        let hit_pt = ray.origin + *ray.direction * t;
        let local = hit_pt - center;
        let right = Vec3::Y.cross(normal).normalize_or_zero();
        let lx = local.dot(right);
        let ly = local.y;

        if lx.abs() <= size.w * 0.5 && ly.abs() <= size.h * 0.5 {
            let unit_pos = ub.pos.as_ref().map(|p| (p.x, p.y, p.z));
            best = Some((
                t,
                Hit {
                    entity,
                    id: ub.id,
                    aff: ub.affiliation,
                    unit_pos,
                    world_pos: center,
                },
            ));
        }
    }

    let ui_hovered = interactions.iter().any(|i| *i != Interaction::None);

    if let Some((_, hit)) = best {
        if let Ok(mut cam) = cam_q.single_mut() {
            if focus.unit.is_none() {
                focus.saved_target = cam.target;
                focus.saved_radius = cam.radius;
                focus.saved_yaw = cam.yaw;
                focus.saved_pitch = cam.pitch;
            }
            cam.target = hit.world_pos;
            cam.radius = cam.radius.min(150.0);
        }
        focus.unit = Some(hit.entity);
        drag.user_moved = false; // reset so auto-sync positions the fresh panel

        for e in &panel_q {
            commands.entity(e).despawn();
        }
        spawn_info_panel(&mut commands, &asset_server, hit.entity, hit.id, hit.aff, hit.unit_pos, cursor);
    } else if focus.unit.is_some() && !ui_hovered {
        for e in &panel_q {
            commands.entity(e).despawn();
        }
        if let Ok(mut cam) = cam_q.single_mut() {
            cam.target = focus.saved_target;
            cam.radius = focus.saved_radius;
            cam.yaw = focus.saved_yaw;
            cam.pitch = focus.saved_pitch;
        }
        focus.unit = None;
        drag.user_moved = false;
    }
}

/// Track the unit's screen position and reposition the panel — skipped if user dragged it.
fn sync_panel_position(
    drag: Res<InspectPanelDrag>,
    focus: Res<FocusState>,
    billboard_q: Query<&GlobalTransform, With<Billboard>>,
    mut panel_q: Query<(&InspectPanel, &mut Node)>,
    camera_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    if drag.user_moved {
        return;
    }

    let Some(unit_entity) = focus.unit else { return };
    let Ok((camera, cam_tf)) = camera_q.single() else { return };
    let Ok(window) = windows.single() else { return };
    let Ok(gtf) = billboard_q.get(unit_entity) else { return };

    let Ok(screen) = camera.world_to_viewport(cam_tf, gtf.translation()) else {
        return;
    };

    for (panel, mut node) in &mut panel_q {
        if panel.unit == unit_entity {
            let x = (screen.x + 40.0).min(window.width() - 224.0);
            let y = (screen.y - 60.0).clamp(8.0, window.height() - 160.0);
            node.left = Val::Px(x);
            node.top = Val::Px(y);
        }
    }
}

/// If the focused unit was despawned (e.g. Clear Scene), restore camera.
fn cleanup_stale_focus(
    mut commands: Commands,
    mut focus: ResMut<FocusState>,
    mut drag: ResMut<InspectPanelDrag>,
    mut cam_q: Query<&mut OrbitCamera>,
    billboard_q: Query<Entity, With<Billboard>>,
    panel_q: Query<Entity, With<InspectPanel>>,
) {
    let Some(unit) = focus.unit else { return };
    if billboard_q.get(unit).is_ok() {
        return;
    }

    for e in &panel_q {
        commands.entity(e).despawn();
    }
    if let Ok(mut cam) = cam_q.single_mut() {
        cam.target = focus.saved_target;
        cam.radius = focus.saved_radius;
        cam.yaw = focus.saved_yaw;
        cam.pitch = focus.saved_pitch;
    }
    focus.unit = None;
    drag.user_moved = false;
}

// ─── Info panel UI ───────────────────────────────────────────────────────────

fn spawn_info_panel(commands: &mut Commands, asset_server: &AssetServer, unit_entity: Entity, id: u32, aff: Affiliation, pos: Option<(i32, i32, i32)>, screen_pos: Vec2) {
    const SURFACE: Color = Color::srgb(0.114, 0.110, 0.118);
    const SURF_HIGH: Color = Color::srgb(0.169, 0.161, 0.180);
    const OUTLINE_VAR: Color = Color::srgba(0.286, 0.267, 0.310, 1.0);
    const ON_SURF: Color = Color::srgb(0.902, 0.882, 0.902);
    const ON_SURF_VAR: Color = Color::srgb(0.796, 0.765, 0.820);
    const DIM: Color = Color::srgb(0.576, 0.557, 0.600);

    let css = asset_server.load("style/style.css");

    let aff_name: &str = match aff {
        Affiliation::Friend => "Friend",
        Affiliation::AssumedFriend => "Assume Friend",
        Affiliation::Neutral => "Neutral",
        Affiliation::Unknown => "Unknown",
        Affiliation::Pending => "Pending",
        Affiliation::SuspectJoker => "Suspect/Joker",
        Affiliation::HostileFaker => "Hostile/Faker",
    };

    commands
        .spawn((
            InspectPanel { unit: unit_entity },
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(screen_pos.x + 16.0),
                top: Val::Px(screen_pos.y - 20.0),
                width: Val::Px(200.0),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(SURFACE),
            BorderColor::all(OUTLINE_VAR),
            NodeStyleSheet::new(css),
            GlobalZIndex(600),
            Interaction::default(),
        ))
        .with_children(|p| {
            // ── Drag bar / title ──────────────────────────────────────────────
            p.spawn((
                InspectDragBar,
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(36.0),
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(0.0)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                },
                BackgroundColor(SURF_HIGH),
                Button,
            ))
            .with_children(|p| {
                p.spawn((
                    Text::new(format!("Unit #{}", id)),
                    TextFont {
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(ON_SURF),
                ));
                p.spawn((
                    Text::new("::"),
                    TextFont {
                        font_size: 10.0,
                        ..default()
                    },
                    TextColor(DIM),
                ));
            });

            // ── Content ───────────────────────────────────────────────────────
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|p| {
                // Affiliation row
                p.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|p| {
                    p.spawn((Node::default(), ClassList::new(aff.css_class())));
                    p.spawn((
                        Text::new(aff_name),
                        TextFont {
                            font_size: 12.0,
                            ..default()
                        },
                        TextColor(ON_SURF_VAR),
                    ));
                });

                // Coordinates
                if let Some((x, y, z)) = pos {
                    p.spawn((
                        Text::new(format!("x={} y={} z={}", x, y, z)),
                        TextFont {
                            font_size: 11.0,
                            ..default()
                        },
                        TextColor(DIM),
                    ));
                }
            });
        });
}
