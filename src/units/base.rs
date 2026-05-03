use bevy::prelude::*;

#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Affiliation {
    Pending,
    Unknown,
    AssumedFriend,
    Friend,
    Neutral,
    SuspectJoker,
    HostileFaker,
}

impl Affiliation {
    pub fn css_class(self) -> &'static str {
        match self {
            Affiliation::Friend | Affiliation::AssumedFriend => "aff-dot-friend",
            Affiliation::SuspectJoker | Affiliation::HostileFaker => "aff-dot-hostile",
            Affiliation::Neutral => "aff-dot-neutral",
            Affiliation::Unknown | Affiliation::Pending => "aff-dot-unknown",
        }
    }
}

#[derive(Component)]
pub struct Point {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Component)]
pub struct UnitBase {
    pub id: u32,
    pub affiliation: Affiliation,
    pub pos: Option<Point>,
    pub name: Option<String>,
    pub speed: Option<f32>,
}

#[derive(Component)]
pub struct InfoBox {
    pub is_visible: bool,
    pub ui_entity: Option<Entity>,
}
