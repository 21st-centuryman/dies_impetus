pub mod css_vars;

use crate::terrain::TerrainMaterial;
use crate::units::panel::ScenePanelState;
use bevy::prelude::*;
use bevy_flair::prelude::*;
use css_vars::CssVars;

// ─── Theme resource ───────────────────────────────────────────────────────────

#[derive(Resource, Default, PartialEq, Clone, Copy)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

// ─── Color palettes ───────────────────────────────────────────────────────────

pub struct ThemeColors {
    pub sky: Color,
    pub ambient: Color,
    pub sun_color: Color,
    pub sun_illuminance: f32,
    pub fill_color: Color,
    pub fill_illuminance: f32,
    pub btn_label: &'static str,
}

pub fn light_theme() -> ThemeColors {
    ThemeColors {
        sky: Color::srgb(0.965, 0.969, 0.976), // #F6F7F9
        ambient: Color::srgb(0.847, 0.812, 0.769), // #d8cfc4
        sun_color: Color::srgb(1.0, 0.980, 0.941), // #fffaf0
        sun_illuminance: 28_000.0,
        fill_color: Color::srgb(0.667, 0.733, 0.867), // #aabbdd
        fill_illuminance: 7_000.0,
        btn_label: "Dark",
    }
}

pub fn dark_theme() -> ThemeColors {
    ThemeColors {
        sky: Color::srgb(0.078, 0.086, 0.114), // #14161d
        ambient: Color::srgb(0.118, 0.129, 0.188), // #1e2130
        sun_color: Color::srgb(0.408, 0.533, 0.667), // #6888aa moonlight
        sun_illuminance: 14_000.0,
        fill_color: Color::srgb(0.039, 0.063, 0.125), // #0a1020
        fill_illuminance: 3_500.0,
        btn_label: "Light",
    }
}

// ─── Marker components ────────────────────────────────────────────────────────

#[derive(Component)]
pub struct SunLight;
#[derive(Component)]
pub struct FillLight;
#[derive(Component)]
struct ThemeToggleButton;
#[derive(Component)]
struct ThemeButtonLabel;
#[derive(Component)]
struct SceneButton;
/// Applied to every header button so theme_button can update all at once.
#[derive(Component)]
struct HeaderBtn;

// ─── Plugin ───────────────────────────────────────────────────────────────────

pub struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        let t = light_theme();
        app.init_resource::<Theme>()
            .insert_resource(ClearColor(t.sky))
            .insert_resource(GlobalAmbientLight {
                color: t.ambient,
                brightness: 400.0,
                ..default()
            })
            .add_systems(PreStartup, css_vars::load)
            .add_systems(Startup, (setup_lighting, setup_ui))
            .add_systems(Update, (theme_button, scene_button));
    }
}

// ─── Systems ──────────────────────────────────────────────────────────────────

fn setup_lighting(mut commands: Commands) {
    let t = light_theme();
    commands.spawn((
        DirectionalLight {
            color: t.sun_color,
            illuminance: t.sun_illuminance,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(400.0, 700.0, 300.0).looking_at(Vec3::ZERO, Vec3::Y),
        SunLight,
    ));
    commands.spawn((
        DirectionalLight {
            color: t.fill_color,
            illuminance: t.fill_illuminance,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(-300.0, 200.0, -400.0).looking_at(Vec3::ZERO, Vec3::Y),
        FillLight,
    ));
}

fn setup_ui(mut commands: Commands, asset_server: Res<AssetServer>) {
    let t = light_theme();
    let css = asset_server.load("style/style.css");

    // ── Header bar ────────────────────────────────────────────────────────────
    commands.spawn((
        Node {
            position_type:   PositionType::Absolute,
            left:            Val::Px(0.0),
            top:             Val::Px(0.0),
            width:           Val::Percent(100.0),
            height:          Val::Px(40.0),
            align_items:     AlignItems::Center,
            padding:         UiRect::axes(Val::Px(16.0), Val::Px(0.0)),
            column_gap:      Val::Px(4.0),
            ..default()
        },
        BackgroundColor(Color::srgba(0.08, 0.08, 0.12, 0.90)),
        NodeStyleSheet::new(css),
        ZIndex(50),
    ))
    .with_children(|p| {
        // Title
        p.spawn((
            Text::new("Dies Impetus"),
            TextFont { font_size: 14.0, ..default() },
            TextColor(Color::srgb(0.88, 0.90, 0.95)),
            Node { margin: UiRect::right(Val::Px(16.0)), ..default() },
        ));

        // Scene button
        p.spawn((
            SceneButton,
            HeaderBtn,
            Node::default(),
            Button,
            ClassList::new("header-btn"),
        ))
        .with_children(|p| {
            p.spawn((Text::new("Scene"), TextFont { font_size: 13.0, ..default() }, ClassList::new("header-btn-label")));
        });

        // Spacer
        p.spawn(Node { flex_grow: 1.0, ..default() });

        // Theme toggle
        p.spawn((
            ThemeToggleButton,
            HeaderBtn,
            Node::default(),
            Button,
            ClassList::new("header-btn"),
        ))
        .with_children(|p| {
            p.spawn((Text::new(t.btn_label), TextFont { font_size: 13.0, ..default() }, ClassList::new("header-btn-label"), ThemeButtonLabel));
        });
    });
}

fn scene_button(
    mut panel_state: ResMut<ScenePanelState>,
    btn_q: Query<&Interaction, (Changed<Interaction>, With<SceneButton>)>,
) {
    for interaction in &btn_q {
        if *interaction == Interaction::Pressed {
            panel_state.visible = !panel_state.visible;
        }
    }
}

fn theme_button(
    interaction_query: Query<&Interaction, (Changed<Interaction>, With<ThemeToggleButton>)>,
    mut btn_q: Query<&mut ClassList, With<HeaderBtn>>,
    mut label_query: Query<(&mut Text, &mut ClassList), (With<ThemeButtonLabel>, Without<HeaderBtn>)>,
    mut theme: ResMut<Theme>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun_q: Query<&mut DirectionalLight, (With<SunLight>, Without<FillLight>)>,
    mut fill_q: Query<&mut DirectionalLight, (With<FillLight>, Without<SunLight>)>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    css: Res<CssVars>,
) {
    for interaction in &interaction_query {
        if *interaction != Interaction::Pressed { continue; }

        *theme = if *theme == Theme::Light { Theme::Dark } else { Theme::Light };
        let is_dark = *theme == Theme::Dark;
        let t = if is_dark { dark_theme() } else { light_theme() };

        clear_color.0 = t.sky;
        ambient.color = t.ambient;

        if let Ok(mut sun) = sun_q.single_mut() {
            sun.color = t.sun_color;
            sun.illuminance = t.sun_illuminance;
        }
        if let Ok(mut fill) = fill_q.single_mut() {
            fill.color = t.fill_color;
            fill.illuminance = t.fill_illuminance;
        }

        let (gk, ck) = if is_dark {
            ("--terrain-ground-dark",   "--terrain-contour-dark")
        } else {
            ("--terrain-ground-light",  "--terrain-contour-light")
        };
        let ground  = css.hex_vec3(gk, if is_dark { Vec3::new(0.192, 0.208, 0.263) } else { Vec3::new(0.863, 0.878, 0.910) });
        let contour = css.hex_vec3(ck, if is_dark { Vec3::new(0.380, 0.416, 0.525) } else { Vec3::ONE });
        for (_, mat) in materials.iter_mut() {
            mat.data.ground_color  = Vec4::new(ground.x,  ground.y,  ground.z,  0.0);
            mat.data.contour_color = Vec4::new(contour.x, contour.y, contour.z, 0.0);
        }

        let btn_class   = if is_dark { "header-btn-dark" }       else { "header-btn" };
        let label_class = if is_dark { "header-btn-label-dark" }  else { "header-btn-label" };
        for mut cl in &mut btn_q {
            *cl = ClassList::new(btn_class);
        }
        for (mut text, mut cl) in &mut label_query {
            text.0 = t.btn_label.to_string();
            *cl = ClassList::new(label_class);
        }
    }
}
