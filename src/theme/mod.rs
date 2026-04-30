use bevy::prelude::*;
use crate::terrain::TerrainMaterial;

// ─── Theme resource ───────────────────────────────────────────────────────────

#[derive(Resource, Default, PartialEq, Clone, Copy)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

// ─── Color palettes ───────────────────────────────────────────────────────────

pub struct ThemeColors {
    pub sky:              Color,
    pub ground:           Vec3,
    pub contour:          Vec3,
    pub ambient:          Color,
    pub sun_color:        Color,
    pub sun_illuminance:  f32,
    pub fill_color:       Color,
    pub fill_illuminance: f32,
    pub btn_idle:         Color,
    pub btn_hover:        Color,
    pub btn_text:         Color,
    pub btn_label:        &'static str,
}

pub fn light_theme() -> ThemeColors {
    ThemeColors {
        sky:              Color::srgb(0.965, 0.969, 0.976), // #F6F7F9
        ground:           Vec3::new(0.863, 0.878, 0.910),
        contour:          Vec3::new(1.0,   1.0,   1.0),
        ambient:          Color::srgb(0.847, 0.812, 0.769), // #d8cfc4
        sun_color:        Color::srgb(1.0,  0.980, 0.941),  // #fffaf0
        sun_illuminance:  28_000.0,
        fill_color:       Color::srgb(0.667, 0.733, 0.867), // #aabbdd
        fill_illuminance: 7_000.0,
        btn_idle:         Color::srgba(0.10, 0.10, 0.14, 0.72),
        btn_hover:        Color::srgba(0.18, 0.18, 0.24, 0.88),
        btn_text:         Color::srgb(0.95, 0.95, 0.97),
        btn_label:        "Dark",
    }
}

pub fn dark_theme() -> ThemeColors {
    ThemeColors {
        sky:              Color::srgb(0.078, 0.086, 0.114), // #14161d
        ground:           Vec3::new(0.192, 0.208, 0.263),
        contour:          Vec3::new(0.380, 0.416, 0.525),
        ambient:          Color::srgb(0.118, 0.129, 0.188), // #1e2130
        sun_color:        Color::srgb(0.408, 0.533, 0.667), // #6888aa moonlight
        sun_illuminance:  14_000.0,
        fill_color:       Color::srgb(0.039, 0.063, 0.125), // #0a1020
        fill_illuminance: 3_500.0,
        btn_idle:         Color::srgba(0.85, 0.87, 0.92, 0.12),
        btn_hover:        Color::srgba(0.85, 0.87, 0.92, 0.22),
        btn_text:         Color::srgb(0.80, 0.84, 0.92),
        btn_label:        "Light",
    }
}

// ─── Marker components ────────────────────────────────────────────────────────

#[derive(Component)] pub struct SunLight;
#[derive(Component)] pub struct FillLight;
#[derive(Component)] struct ThemeToggleButton;
#[derive(Component)] struct ThemeButtonLabel;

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
            .add_systems(Startup, (setup_lighting, setup_ui))
            .add_systems(Update, theme_button);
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

fn setup_ui(mut commands: Commands) {
    let t = light_theme();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(16.0),
                top: Val::Px(16.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(20.0)),
                ..default()
            },
            Button,
            BackgroundColor(t.btn_idle),
            ThemeToggleButton,
        ))
        .with_children(|p| {
            p.spawn((
                Text::new(t.btn_label),
                TextFont { font_size: 13.0, ..default() },
                TextColor(t.btn_text),
                ThemeButtonLabel,
            ));
        });
}

fn theme_button(
    mut interaction_query: Query<
        (&Interaction, &mut BackgroundColor),
        (Changed<Interaction>, With<ThemeToggleButton>),
    >,
    mut label_query: Query<(&mut Text, &mut TextColor), With<ThemeButtonLabel>>,
    mut theme: ResMut<Theme>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun_q: Query<&mut DirectionalLight, (With<SunLight>, Without<FillLight>)>,
    mut fill_q: Query<&mut DirectionalLight, (With<FillLight>, Without<SunLight>)>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
) {
    for (interaction, mut bg) in &mut interaction_query {
        let current = if *theme == Theme::Light { light_theme() } else { dark_theme() };

        match *interaction {
            Interaction::Pressed => {
                *theme = if *theme == Theme::Light { Theme::Dark } else { Theme::Light };
                let t = if *theme == Theme::Light { light_theme() } else { dark_theme() };

                clear_color.0 = t.sky;
                ambient.color  = t.ambient;

                if let Ok(mut sun) = sun_q.single_mut() {
                    sun.color = t.sun_color;
                    sun.illuminance = t.sun_illuminance;
                }
                if let Ok(mut fill) = fill_q.single_mut() {
                    fill.color = t.fill_color;
                    fill.illuminance = t.fill_illuminance;
                }
                for (_, mat) in materials.iter_mut() {
                    mat.data.ground_color  = Vec4::new(t.ground.x,  t.ground.y,  t.ground.z,  0.0);
                    mat.data.contour_color = Vec4::new(t.contour.x, t.contour.y, t.contour.z, 0.0);
                }
                for (mut text, mut color) in &mut label_query {
                    text.0 = t.btn_label.to_string();
                    *color = TextColor(t.btn_text);
                }
                *bg = BackgroundColor(t.btn_hover);
            }
            Interaction::Hovered => *bg = BackgroundColor(current.btn_hover),
            Interaction::None    => *bg = BackgroundColor(current.btn_idle),
        }
    }
}
