//! Scene panel — draggable window for unit placement configuration.

use bevy::{input::keyboard::KeyboardInput, prelude::*, window::PrimaryWindow};
use bevy::input::ButtonState;
use bevy_flair::prelude::*;

use crate::units::base::{Affiliation, InfoBox, Point, UnitBase};
use crate::units::inspect::BillboardSize;
use crate::units::nato_svg::{build_svg, labels, MODIFIERS, SYMBOL_SETS};
use crate::theme::css_vars::CssVars;
use crate::units::spawn::{Billboard, SpawnState, svg_natural_size, svg_to_image};

const PANEL_W: f32 = 268.0;

const AFFILIATIONS: &[Affiliation] = &[
    Affiliation::Pending,
    Affiliation::Unknown,
    Affiliation::AssumedFriend,
    Affiliation::Friend,
    Affiliation::Neutral,
    Affiliation::SuspectJoker,
    Affiliation::HostileFaker,
];

fn affiliation_name(a: &Affiliation) -> &'static str {
    match a {
        Affiliation::Friend        => "Friend",
        Affiliation::AssumedFriend => "Assume Friend",
        Affiliation::Neutral       => "Neutral",
        Affiliation::Unknown       => "Unknown",
        Affiliation::Pending       => "Pending",
        Affiliation::SuspectJoker  => "Suspect/Joker",
        Affiliation::HostileFaker  => "Hostile/Faker",
    }
}

// ─── Resources ────────────────────────────────────────────────────────────────

#[derive(Resource)]
pub struct PlacementConfig {
    pub active:      bool,
    pub affiliation: Affiliation,
    pub height:      f32,
    pub set_idx:     usize,
    pub entity_idx:  usize,
    pub mod_idx:     usize,
    set_open:        bool,
    entity_open:     bool,
    mod_open:        bool,
    aff_open:        bool,
    pub search:      String,
}

impl Default for PlacementConfig {
    fn default() -> Self {
        Self {
            active:      false,
            affiliation: Affiliation::Friend,
            height:      50.0,
            set_idx:     0,
            entity_idx:  0,
            mod_idx:     0,
            set_open:    false,
            entity_open: false,
            mod_open:    false,
            aff_open:    false,
            search:      String::new(),
        }
    }
}

#[derive(Resource, Default)]
struct EntityListState {
    loaded_set: Option<usize>,
}

#[derive(Resource, Default)]
pub struct ScenePanelState {
    pub visible: bool,
    dragging:    bool,
    drag_offset: Vec2,
    pos:         Vec2,
}

#[derive(Resource, Default)]
struct ClickTracker {
    press_pos: Option<Vec2>,
    did_drag:  bool,
}

// ─── Marker components ────────────────────────────────────────────────────────

#[derive(Component)] pub struct ScenePanel;
#[derive(Component)] struct DragBar;
#[derive(Component)] struct CloseBtn;

#[derive(Component)] struct SetDropdownHeader;
#[derive(Component)] struct SetDropdownList;
#[derive(Component)] struct SetOption(usize);
#[derive(Component)] struct SetDropdownLabel;
#[derive(Component)] struct SetSearchDisplay;

#[derive(Component)] struct EntityDropdownHeader;
#[derive(Component)] struct EntityDropdownList;
#[derive(Component)] struct EntityOption(usize);
#[derive(Component)] struct EntityDropdownLabel;
#[derive(Component)] struct EntitySearchDisplay;

#[derive(Component)] struct ModDropdownHeader;
#[derive(Component)] struct ModDropdownList;
#[derive(Component)] struct ModOption(usize);
#[derive(Component)] struct ModDropdownLabel;
#[derive(Component)] struct ModSearchDisplay;

#[derive(Component)] struct AffDropdownHeader;
#[derive(Component)] struct AffDropdownList;
#[derive(Component)] struct AffOption(usize);
#[derive(Component)] struct AffDropdownLabel;
#[derive(Component)] struct AffSearchDisplay;

#[derive(Component)] struct HeightRow;
#[derive(Component)] struct HeightLabel;
#[derive(Component)] struct HeightMinusBtn;
#[derive(Component)] struct HeightPlusBtn;
#[derive(Component)] struct PlaceBtn;
#[derive(Component)] struct PlaceBtnLabel;
#[derive(Component)] struct ClearSceneBtn;

/// Name stored on each option button for search filtering.
#[derive(Component)] struct OptionName(pub &'static str);

// ─── Plugin ───────────────────────────────────────────────────────────────────

pub struct ScenePanelPlugin;

impl Plugin for ScenePanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlacementConfig>()
            .init_resource::<ScenePanelState>()
            .init_resource::<ClickTracker>()
            .init_resource::<EntityListState>()
            .add_systems(Update, (
                open_close_panel,
                drag_panel,
                dropdown_set,
                dropdown_entity,
                dropdown_mod,
                dropdown_aff,
                rebuild_entity_list,
                sync_dropdown_visibility,
                sync_dropdown_labels,
                height_buttons,
                place_btn,
                clear_scene_btn,
                track_click,
                place_on_click,
                sync_height_row_visibility,
                keyboard_search,
                filter_dropdown_options,
            ));
    }
}

// ─── Panel spawn ──────────────────────────────────────────────────────────────

fn spawn_panel(commands: &mut Commands, asset_server: &AssetServer, pos: Vec2) {
    let css = asset_server.load("style/style.css");

    let initial_set    = SYMBOL_SETS[0].name;
    let initial_entity = SYMBOL_SETS[0].entities[0].name;
    let initial_mod    = MODIFIERS[0].name;
    let initial_aff    = affiliation_name(&AFFILIATIONS[0]);

    commands.spawn((
        ScenePanel,
        Node {
            position_type: PositionType::Absolute,
            left:          Val::Px(pos.x),
            top:           Val::Px(pos.y),
            ..default()
        },
        ClassList::new("scene-panel"),
        NodeStyleSheet::new(css),
        ZIndex(100),
    ))
    .with_children(|p| {

        // ── Title / drag bar ───────────────────────────────────────────────
        p.spawn((
            DragBar,
            Node::default(),
            ClassList::new("drag-bar"),
            Interaction::default(),
        ))
        .with_children(|p| {
            p.spawn((Text::new("Scene"), ClassList::new("panel-title")));

            p.spawn((CloseBtn, Button, Node::default(), ClassList::new("close-btn")))
            .with_children(|p| {
                p.spawn((Text::new("x"), ClassList::new("close-icon")));
            });
        });

        // ── Affiliation dropdown (1st) ─────────────────────────────────────
        p.spawn((Node::default(), ClassList::new("section-label-row")))
        .with_children(|p| { p.spawn((Text::new("AFFILIATION"), ClassList::new("section-label"))); });

        p.spawn((Node { overflow: Overflow::visible(), ..default() }, ClassList::new("dropdown-wrapper")))
        .with_children(|p| {
            p.spawn((AffDropdownHeader, Button, Node::default(), ClassList::new("dropdown-header")))
            .with_children(|p| {
                p.spawn((AffDropdownLabel, Text::new(initial_aff), ClassList::new("dropdown-label")));
                p.spawn((Text::new("v"), ClassList::new("dropdown-caret")));
            });

            p.spawn((
                AffDropdownList,
                Node::default(),
                ClassList::new("dropdown-list"),
                GlobalZIndex(500),
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn((Node::default(), ClassList::new("search-bar")))
                .with_children(|p| { p.spawn((AffSearchDisplay, Text::new("Search…"), ClassList::new("search-text"))); });

                for (i, aff) in AFFILIATIONS.iter().enumerate() {
                    let name = affiliation_name(aff);
                    p.spawn((AffOption(i), OptionName(name), Button, Node::default(), ClassList::new("dropdown-option")))
                    .with_children(|p| {
                        p.spawn((Node::default(), ClassList::new(aff.css_class())));
                        p.spawn((Text::new(name), ClassList::new("option-text")));
                    });
                }
            });
        });

        // ── Symbol Set dropdown (2nd) ──────────────────────────────────────
        p.spawn((Node::default(), ClassList::new("section-label-row")))
        .with_children(|p| { p.spawn((Text::new("SYMBOL SET"), ClassList::new("section-label"))); });

        p.spawn((Node { overflow: Overflow::visible(), ..default() }, ClassList::new("dropdown-wrapper")))
        .with_children(|p| {
            p.spawn((SetDropdownHeader, Button, Node::default(), ClassList::new("dropdown-header")))
            .with_children(|p| {
                p.spawn((SetDropdownLabel, Text::new(initial_set), ClassList::new("dropdown-label")));
                p.spawn((Text::new("v"), ClassList::new("dropdown-caret")));
            });

            p.spawn((
                SetDropdownList,
                Node::default(),
                ClassList::new("dropdown-list"),
                GlobalZIndex(500),
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn((Node::default(), ClassList::new("search-bar")))
                .with_children(|p| { p.spawn((SetSearchDisplay, Text::new("Search…"), ClassList::new("search-text"))); });

                for (i, set) in SYMBOL_SETS.iter().enumerate() {
                    p.spawn((SetOption(i), OptionName(set.name), Button, Node::default(), ClassList::new("dropdown-option")))
                    .with_children(|p| { p.spawn((Text::new(set.name), ClassList::new("option-text"))); });
                }
            });
        });

        // ── Entity dropdown (3rd) ──────────────────────────────────────────
        p.spawn((Node::default(), ClassList::new("section-label-row")))
        .with_children(|p| { p.spawn((Text::new("ENTITY"), ClassList::new("section-label"))); });

        p.spawn((Node { overflow: Overflow::visible(), ..default() }, ClassList::new("dropdown-wrapper")))
        .with_children(|p| {
            p.spawn((EntityDropdownHeader, Button, Node::default(), ClassList::new("dropdown-header")))
            .with_children(|p| {
                p.spawn((EntityDropdownLabel, Text::new(initial_entity), ClassList::new("dropdown-label")));
                p.spawn((Text::new("v"), ClassList::new("dropdown-caret")));
            });

            p.spawn((
                EntityDropdownList,
                Node::default(),
                ClassList::new("dropdown-list"),
                GlobalZIndex(500),
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn((Node::default(), ClassList::new("search-bar")))
                .with_children(|p| { p.spawn((EntitySearchDisplay, Text::new("Search…"), ClassList::new("search-text"))); });
            });
        });

        // ── Modifier dropdown (4th) ────────────────────────────────────────
        p.spawn((Node::default(), ClassList::new("section-label-row")))
        .with_children(|p| { p.spawn((Text::new("MODIFIER"), ClassList::new("section-label"))); });

        p.spawn((Node { overflow: Overflow::visible(), ..default() }, ClassList::new("dropdown-wrapper")))
        .with_children(|p| {
            p.spawn((ModDropdownHeader, Button, Node::default(), ClassList::new("dropdown-header")))
            .with_children(|p| {
                p.spawn((ModDropdownLabel, Text::new(initial_mod), ClassList::new("dropdown-label")));
                p.spawn((Text::new("v"), ClassList::new("dropdown-caret")));
            });

            p.spawn((
                ModDropdownList,
                Node::default(),
                ClassList::new("dropdown-list"),
                GlobalZIndex(500),
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn((Node::default(), ClassList::new("search-bar")))
                .with_children(|p| { p.spawn((ModSearchDisplay, Text::new("Search…"), ClassList::new("search-text"))); });

                for (i, m) in MODIFIERS.iter().enumerate() {
                    p.spawn((ModOption(i), OptionName(m.name), Button, Node::default(), ClassList::new("dropdown-option")))
                    .with_children(|p| { p.spawn((Text::new(m.name), ClassList::new("option-text"))); });
                }
            });
        });

        // ── Height control ─────────────────────────────────────────────────
        p.spawn((HeightRow, Node::default(), ClassList::new("height-row")))
        .with_children(|p| {
            p.spawn((Text::new("HEIGHT"), ClassList::new("section-label")));
            p.spawn((Node::default(), ClassList::new("height-controls")))
            .with_children(|p| {
                p.spawn((HeightMinusBtn, Button, Node::default(), ClassList::new("small-btn")))
                .with_children(|p| { p.spawn((Text::new("-"), ClassList::new("small-btn-icon"))); });

                p.spawn((HeightLabel, Text::new("50m"), ClassList::new("height-value")));

                p.spawn((HeightPlusBtn, Button, Node::default(), ClassList::new("small-btn")))
                .with_children(|p| { p.spawn((Text::new("+"), ClassList::new("small-btn-icon"))); });
            });
        });

        // ── Divider ───────────────────────────────────────────────────────
        p.spawn((Node::default(), ClassList::new("divider")));

        // ── Action buttons ────────────────────────────────────────────────
        p.spawn((Node::default(), ClassList::new("action-section")))
        .with_children(|p| {
            p.spawn((PlaceBtn, Button, Node::default(), ClassList::new("place-btn")))
            .with_children(|p| {
                p.spawn((PlaceBtnLabel, Text::new("Place Unit"), ClassList::new("place-btn-label")));
            });

            p.spawn((ClearSceneBtn, Button, Node::default(), ClassList::new("clear-btn")))
            .with_children(|p| {
                p.spawn((Text::new("Clear Scene"), ClassList::new("clear-text")));
            });
        });
    });
}

// ─── Systems ──────────────────────────────────────────────────────────────────

pub fn open_close_panel(
    mut state:    ResMut<ScenePanelState>,
    mut cfg:      ResMut<PlacementConfig>,
    mut commands: Commands,
    panel_q:      Query<Entity, With<ScenePanel>>,
    close_q:      Query<&Interaction, (Changed<Interaction>, With<CloseBtn>)>,
    windows:      Query<&Window, With<PrimaryWindow>>,
    asset_server: Res<AssetServer>,
    mut entity_list_state: ResMut<EntityListState>,
) {
    for interaction in &close_q {
        if *interaction == Interaction::Pressed {
            state.visible = false;
        }
    }

    let panel_exists = !panel_q.is_empty();

    if state.visible && !panel_exists {
        let win = windows.single().unwrap_or_else(|_| panic!("no window"));
        let pos = Vec2::new(win.width() * 0.5 - PANEL_W * 0.5, 60.0);
        state.pos = pos;
        entity_list_state.loaded_set = None;
        spawn_panel(&mut commands, &asset_server, pos);
    } else if !state.visible && panel_exists {
        for e in &panel_q { commands.entity(e).despawn(); }
        cfg.active = false;
    }
}

fn drag_panel(
    mut state:   ResMut<ScenePanelState>,
    mut panel_q: Query<&mut Node, With<ScenePanel>>,
    drag_q:      Query<&Interaction, With<DragBar>>,
    windows:     Query<&Window, With<PrimaryWindow>>,
    mouse:       Res<ButtonInput<MouseButton>>,
) {
    let Ok(interaction) = drag_q.single() else { return };
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };

    if *interaction == Interaction::Pressed && !state.dragging {
        state.dragging = true;
        state.drag_offset = cursor - state.pos;
    }
    if !mouse.pressed(MouseButton::Left) { state.dragging = false; }
    if state.dragging {
        state.pos = cursor - state.drag_offset;
        if let Ok(mut node) = panel_q.single_mut() {
            node.left = Val::Px(state.pos.x);
            node.top  = Val::Px(state.pos.y);
        }
    }
}

fn dropdown_set(
    mut cfg:  ResMut<PlacementConfig>,
    header_q: Query<&Interaction, (Changed<Interaction>, With<SetDropdownHeader>)>,
    mut opt_q: Query<(&SetOption, &Interaction), Changed<Interaction>>,
) {
    if let Ok(i) = header_q.single() {
        if *i == Interaction::Pressed {
            cfg.set_open = !cfg.set_open;
            cfg.entity_open = false; cfg.mod_open = false; cfg.aff_open = false;
            if cfg.set_open { cfg.search.clear(); }
        }
    }
    for (opt, interaction) in &mut opt_q {
        if *interaction == Interaction::Pressed {
            if cfg.set_idx != opt.0 { cfg.set_idx = opt.0; cfg.entity_idx = 0; }
            cfg.set_open = false;
        }
    }
}

fn dropdown_entity(
    mut cfg:  ResMut<PlacementConfig>,
    header_q: Query<&Interaction, (Changed<Interaction>, With<EntityDropdownHeader>)>,
    mut opt_q: Query<(&EntityOption, &Interaction), Changed<Interaction>>,
) {
    if let Ok(i) = header_q.single() {
        if *i == Interaction::Pressed {
            cfg.entity_open = !cfg.entity_open;
            cfg.set_open = false; cfg.mod_open = false; cfg.aff_open = false;
            if cfg.entity_open { cfg.search.clear(); }
        }
    }
    for (opt, interaction) in &mut opt_q {
        if *interaction == Interaction::Pressed { cfg.entity_idx = opt.0; cfg.entity_open = false; }
    }
}

fn dropdown_mod(
    mut cfg:  ResMut<PlacementConfig>,
    header_q: Query<&Interaction, (Changed<Interaction>, With<ModDropdownHeader>)>,
    mut opt_q: Query<(&ModOption, &Interaction), Changed<Interaction>>,
) {
    if let Ok(i) = header_q.single() {
        if *i == Interaction::Pressed {
            cfg.mod_open = !cfg.mod_open;
            cfg.set_open = false; cfg.entity_open = false; cfg.aff_open = false;
            if cfg.mod_open { cfg.search.clear(); }
        }
    }
    for (opt, interaction) in &mut opt_q {
        if *interaction == Interaction::Pressed { cfg.mod_idx = opt.0; cfg.mod_open = false; }
    }
}

fn dropdown_aff(
    mut cfg:  ResMut<PlacementConfig>,
    header_q: Query<&Interaction, (Changed<Interaction>, With<AffDropdownHeader>)>,
    mut opt_q: Query<(&AffOption, &Interaction), Changed<Interaction>>,
) {
    if let Ok(i) = header_q.single() {
        if *i == Interaction::Pressed {
            cfg.aff_open = !cfg.aff_open;
            cfg.set_open = false; cfg.entity_open = false; cfg.mod_open = false;
            if cfg.aff_open { cfg.search.clear(); }
        }
    }
    for (opt, interaction) in &mut opt_q {
        if *interaction == Interaction::Pressed { cfg.affiliation = AFFILIATIONS[opt.0]; cfg.aff_open = false; }
    }
}

fn rebuild_entity_list(
    mut commands:   Commands,
    cfg:            Res<PlacementConfig>,
    mut list_state: ResMut<EntityListState>,
    list_q:         Query<Entity, With<EntityDropdownList>>,
) {
    if list_state.loaded_set == Some(cfg.set_idx) { return; }
    let Ok(list_entity) = list_q.single() else { return };

    commands.entity(list_entity).despawn_children();
    commands.entity(list_entity).with_children(|p| {
        p.spawn((Node::default(), ClassList::new("search-bar")))
        .with_children(|p| { p.spawn((EntitySearchDisplay, Text::new("Search…"), ClassList::new("search-text"))); });

        for (i, ent) in SYMBOL_SETS[cfg.set_idx].entities.iter().enumerate() {
            p.spawn((EntityOption(i), OptionName(ent.name), Button, Node::default(), ClassList::new("dropdown-option")))
            .with_children(|p| { p.spawn((Text::new(ent.name), ClassList::new("option-text"))); });
        }
    });
    list_state.loaded_set = Some(cfg.set_idx);
}

fn sync_dropdown_visibility(
    cfg:          Res<PlacementConfig>,
    mut set_q:    Query<&mut Visibility, (With<SetDropdownList>,    Without<EntityDropdownList>, Without<ModDropdownList>, Without<AffDropdownList>)>,
    mut entity_q: Query<&mut Visibility, (With<EntityDropdownList>, Without<SetDropdownList>,    Without<ModDropdownList>, Without<AffDropdownList>)>,
    mut mod_q:    Query<&mut Visibility, (With<ModDropdownList>,    Without<SetDropdownList>,    Without<EntityDropdownList>, Without<AffDropdownList>)>,
    mut aff_q:    Query<&mut Visibility, (With<AffDropdownList>,    Without<SetDropdownList>,    Without<EntityDropdownList>, Without<ModDropdownList>)>,
) {
    if let Ok(mut v) = set_q.single_mut()    { *v = if cfg.set_open    { Visibility::Inherited } else { Visibility::Hidden }; }
    if let Ok(mut v) = entity_q.single_mut() { *v = if cfg.entity_open { Visibility::Inherited } else { Visibility::Hidden }; }
    if let Ok(mut v) = mod_q.single_mut()    { *v = if cfg.mod_open    { Visibility::Inherited } else { Visibility::Hidden }; }
    if let Ok(mut v) = aff_q.single_mut()    { *v = if cfg.aff_open    { Visibility::Inherited } else { Visibility::Hidden }; }
}

fn sync_dropdown_labels(
    cfg:          Res<PlacementConfig>,
    mut set_q:    Query<&mut Text, (With<SetDropdownLabel>,    Without<EntityDropdownLabel>, Without<ModDropdownLabel>, Without<AffDropdownLabel>)>,
    mut entity_q: Query<&mut Text, (With<EntityDropdownLabel>, Without<SetDropdownLabel>,    Without<ModDropdownLabel>, Without<AffDropdownLabel>)>,
    mut mod_q:    Query<&mut Text, (With<ModDropdownLabel>,    Without<SetDropdownLabel>,    Without<EntityDropdownLabel>, Without<AffDropdownLabel>)>,
    mut aff_q:    Query<&mut Text, (With<AffDropdownLabel>,    Without<SetDropdownLabel>,    Without<EntityDropdownLabel>, Without<ModDropdownLabel>)>,
) {
    if let Ok(mut t) = set_q.single_mut() { t.0 = SYMBOL_SETS[cfg.set_idx].name.to_string(); }
    let entities   = SYMBOL_SETS[cfg.set_idx].entities;
    let entity_idx = cfg.entity_idx.min(entities.len().saturating_sub(1));
    if let Ok(mut t) = entity_q.single_mut() { t.0 = entities[entity_idx].name.to_string(); }
    if let Ok(mut t) = mod_q.single_mut()    { t.0 = MODIFIERS[cfg.mod_idx].name.to_string(); }
    if let Ok(mut t) = aff_q.single_mut() {
        t.0 = affiliation_name(&AFFILIATIONS[
            AFFILIATIONS.iter().position(|a| *a == cfg.affiliation).unwrap_or(0)
        ]).to_string();
    }
}

fn height_buttons(
    mut cfg:     ResMut<PlacementConfig>,
    mut label_q: Query<&mut Text, With<HeightLabel>>,
    minus_q:     Query<&Interaction, (Changed<Interaction>, With<HeightMinusBtn>, Without<HeightPlusBtn>)>,
    plus_q:      Query<&Interaction, (Changed<Interaction>, With<HeightPlusBtn>,  Without<HeightMinusBtn>)>,
) {
    if let Ok(i) = minus_q.single() { if *i == Interaction::Pressed { cfg.height = (cfg.height - 10.0).max(0.0); } }
    if let Ok(i) = plus_q.single()  { if *i == Interaction::Pressed { cfg.height += 10.0; } }
    if let Ok(mut t) = label_q.single_mut() { t.0 = format!("{}m", cfg.height as i32); }
}

fn sync_height_row_visibility(
    cfg:       Res<PlacementConfig>,
    mut row_q: Query<&mut Visibility, With<HeightRow>>,
) {
    let entities   = SYMBOL_SETS[cfg.set_idx].entities;
    let entity_idx = cfg.entity_idx.min(entities.len().saturating_sub(1));
    for mut vis in &mut row_q {
        *vis = if entities[entity_idx].is_air { Visibility::Inherited } else { Visibility::Hidden };
    }
}

fn place_btn(
    mut cfg:      ResMut<PlacementConfig>,
    mut label_q:  Query<&mut Text, With<PlaceBtnLabel>>,
    mut btn_q:    Query<(&Interaction, &mut ClassList), (Changed<Interaction>, With<PlaceBtn>)>,
) {
    for (interaction, mut classes) in &mut btn_q {
        if *interaction == Interaction::Pressed {
            cfg.active = !cfg.active;
            if cfg.active { classes.add("place-btn-active"); } else { classes.remove("place-btn-active"); }
            if let Ok(mut t) = label_q.single_mut() {
                t.0 = if cfg.active { "Cancel Placement" } else { "Place Unit" }.to_string();
            }
        }
    }
}

fn clear_scene_btn(
    mut commands: Commands,
    btn_q:        Query<&Interaction, (Changed<Interaction>, With<ClearSceneBtn>)>,
    units_q:      Query<Entity, With<Billboard>>,
    mut state:    ResMut<SpawnState>,
) {
    for interaction in btn_q.iter() {
        if *interaction == Interaction::Pressed {
            for e in &units_q { commands.entity(e).despawn(); }
            state.next_id = 0;
        }
    }
}

fn track_click(
    mut tracker: ResMut<ClickTracker>,
    mouse:       Res<ButtonInput<MouseButton>>,
    windows:     Query<&Window, With<PrimaryWindow>>,
) {
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };

    if mouse.just_pressed(MouseButton::Left) { tracker.press_pos = Some(cursor); tracker.did_drag = false; }
    if mouse.pressed(MouseButton::Left) {
        if let Some(press) = tracker.press_pos {
            if (cursor - press).length() > 4.0 { tracker.did_drag = true; }
        }
    }
}

fn place_on_click(
    mut commands:  Commands,
    cfg:           Res<PlacementConfig>,
    mut state:     ResMut<SpawnState>,
    tracker:       Res<ClickTracker>,
    mouse:         Res<ButtonInput<MouseButton>>,
    windows:       Query<&Window, With<PrimaryWindow>>,
    camera_q:      Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut meshes:    ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images:    ResMut<Assets<Image>>,
    interactions:  Query<&Interaction>,
    css:           Res<CssVars>,
) {
    if !cfg.active { return; }
    if !mouse.just_released(MouseButton::Left) { return; }
    if tracker.did_drag { return; }

    if interactions.iter().any(|i| *i != Interaction::None) { return; }

    let Ok(window)        = windows.single() else { return };
    let Some(cursor)      = window.cursor_position() else { return };
    let Ok((camera, cam_tf)) = camera_q.single() else { return };
    let Ok(ray)           = camera.viewport_to_world(cam_tf, cursor) else { return };

    let dir_y = ray.direction.y;
    if dir_y.abs() < 1e-6 { return; }
    let t = -ray.origin.y / dir_y;
    if t < 0.0 { return; }
    let hit = ray.origin + *ray.direction * t;

    let id  = state.next_id;
    let pos = (hit.x.round() as i32, hit.z.round() as i32);

    let entities   = SYMBOL_SETS[cfg.set_idx].entities;
    let entity_idx = cfg.entity_idx.min(entities.len().saturating_sub(1));
    let is_air     = entities[entity_idx].is_air;
    let y          = if is_air { cfg.height } else { 0.0 };

    let label_style = labels::LabelStyle {
        font_size: css.get("--banner-label-size").and_then(|s| s.parse::<u32>().ok()).unwrap_or(14),
        font: css.get("--banner-label-font").unwrap_or("Arial").to_string(),
        fill: css.get("--banner-label-fill").unwrap_or("black").to_string(),
    };
    let svg              = build_svg(cfg.affiliation, cfg.set_idx, entity_idx, cfg.mod_idx, id, Some(pos), &label_style);
    let (svg_w, svg_h)   = svg_natural_size(&svg);
    let handle           = images.add(svg_to_image(&svg));

    const MESH_W: f32 = 9.0;
    let mesh_h = MESH_W * (svg_h / svg_w);
    let mesh   = meshes.add(Rectangle::new(MESH_W, mesh_h));
    let mat    = materials.add(StandardMaterial {
        base_color_texture: Some(handle),
        alpha_mode:         AlphaMode::Blend,
        unlit:              true,
        double_sided:       true,
        cull_mode:          None,
        ..default()
    });

    const ICON_H: f32 = 15.0;
    let spawn_pos = Vec3::new(hit.x, y + ICON_H / 2.0, hit.z);

    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(mat),
        Transform::from_translation(spawn_pos),
        Billboard,
        BillboardSize { w: MESH_W, h: mesh_h },
        UnitBase {
            id,
            affiliation: cfg.affiliation,
            pos:  Some(Point { x: pos.0, y: y as i32, z: pos.1 }),
            name: None,
            speed: None,
        },
        InfoBox { is_visible: false, ui_entity: None },
    ));

    info!("[units] placed {:?} {}/{}/{} id={} at ({},{}) h={}",
        cfg.affiliation,
        SYMBOL_SETS[cfg.set_idx].name,
        entities[entity_idx].name,
        MODIFIERS[cfg.mod_idx].name,
        id, pos.0, pos.1, y,
    );

    state.next_id += 1;
}

// ─── Search systems ───────────────────────────────────────────────────────────

fn keyboard_search(mut cfg: ResMut<PlacementConfig>, mut keys: MessageReader<KeyboardInput>) {
    let any_open = cfg.set_open || cfg.entity_open || cfg.mod_open || cfg.aff_open;
    if !any_open { return; }

    for ev in keys.read() {
        if ev.state != ButtonState::Pressed { continue; }
        match ev.key_code {
            KeyCode::Backspace => { cfg.search.pop(); }
            KeyCode::Escape    => { cfg.search.clear(); }
            _ => {
                if let Some(text) = &ev.text {
                    for ch in text.chars() { if !ch.is_control() { cfg.search.push(ch); } }
                }
            }
        }
    }
}

fn filter_dropdown_options(
    cfg:           Res<PlacementConfig>,
    mut set_sd:    Query<&mut Text, (With<SetSearchDisplay>,    Without<EntitySearchDisplay>, Without<ModSearchDisplay>, Without<AffSearchDisplay>)>,
    mut entity_sd: Query<&mut Text, (With<EntitySearchDisplay>, Without<SetSearchDisplay>,    Without<ModSearchDisplay>, Without<AffSearchDisplay>)>,
    mut mod_sd:    Query<&mut Text, (With<ModSearchDisplay>,    Without<SetSearchDisplay>,    Without<EntitySearchDisplay>, Without<AffSearchDisplay>)>,
    mut aff_sd:    Query<&mut Text, (With<AffSearchDisplay>,    Without<SetSearchDisplay>,    Without<EntitySearchDisplay>, Without<ModSearchDisplay>)>,
    mut set_opts:    Query<(&OptionName, &mut Visibility), (With<SetOption>,    Without<EntityOption>, Without<ModOption>, Without<AffOption>)>,
    mut entity_opts: Query<(&OptionName, &mut Visibility), (With<EntityOption>, Without<SetOption>,    Without<ModOption>, Without<AffOption>)>,
    mut mod_opts:    Query<(&OptionName, &mut Visibility), (With<ModOption>,    Without<SetOption>,    Without<EntityOption>, Without<AffOption>)>,
    mut aff_opts:    Query<(&OptionName, &mut Visibility), (With<AffOption>,    Without<SetOption>,    Without<EntityOption>, Without<ModOption>)>,
) {
    let q       = cfg.search.to_lowercase();
    let display = if q.is_empty() { "Search…".to_string() } else { format!("/{}_", cfg.search) };

    macro_rules! filter {
        ($open:expr, $sd:expr, $opts:expr) => {
            if $open {
                for mut t in &mut $sd { t.0 = display.clone(); }
                for (name, mut vis) in &mut $opts {
                    *vis = if q.is_empty() || name.0.to_lowercase().contains(&q) {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                }
            }
        };
    }

    filter!(cfg.set_open,    set_sd,    set_opts);
    filter!(cfg.entity_open, entity_sd, entity_opts);
    filter!(cfg.mod_open,    mod_sd,    mod_opts);
    filter!(cfg.aff_open,    aff_sd,    aff_opts);
}
