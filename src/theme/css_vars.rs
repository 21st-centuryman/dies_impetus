use std::collections::HashMap;
use bevy::prelude::*;

#[derive(Resource, Default)]
pub struct CssVars(HashMap<String, String>);

impl CssVars {
    pub fn get(&self, var: &str) -> Option<&str> {
        self.0.get(var).map(String::as_str)
    }

    pub fn hex_vec3(&self, var: &str, fallback: Vec3) -> Vec3 {
        self.get(var).and_then(hex_to_vec3).unwrap_or(fallback)
    }
}

pub fn load(mut commands: Commands) {
    let css = std::fs::read_to_string("assets/style/style.css").unwrap_or_default();
    let mut map = HashMap::new();
    for line in css.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("--") {
            if let Some(col) = rest.find(':') {
                let key   = format!("--{}", rest[..col].trim());
                let value = rest[col + 1..].trim().trim_end_matches(';').trim().to_string();
                map.insert(key, value);
            }
        }
    }
    commands.insert_resource(CssVars(map));
}

fn hex_to_vec3(s: &str) -> Option<Vec3> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 { return None; }
    let r = u8::from_str_radix(&s[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&s[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&s[4..6], 16).ok()? as f32 / 255.0;
    Some(Vec3::new(r, g, b))
}
