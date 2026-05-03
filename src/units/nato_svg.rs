//! NATO APP-6D SVG generator — milsymbol-rs (MIL-STD-2525D).
//!
//! SIDC layout (20 chars):
//!   10 {ctx=0} {id} {SS=2} {St=0} {HQ=0} {AM=00} {entity=6} {mod1=2} {mod2=00}
//!   Identity at index 3, substituted from Affiliation at runtime.
//!
//! Entity codes are approximate — verify against APP-6D symbol tables.

use crate::units::base::Affiliation;
use milsymbol_rs::{Milsymbol, MilsymbolBuilder, MilsymbolOptions};
use std::cell::RefCell;

// Milsymbol holds Rc + V8 isolate — not Send. One instance per thread.
thread_local! {
    static MS: RefCell<Milsymbol> = RefCell::new(
        MilsymbolBuilder::new().build().expect("milsymbol init failed")
    );
}

fn ms_svg(sidc: &str, size: f64, unique_designation: Option<&str>) -> String {
    MS.with_borrow_mut(|ms| {
        let mut opts = MilsymbolOptions::new().size(size);
        if let Some(ud) = unique_designation {
            opts = opts.unique_designation(ud);
        }
        ms.as_svg(sidc, Some(&opts)).expect("milsymbol svg failed").svg
    })
}

// ─── Labels ───────────────────────────────────────────────────────────────────

pub mod labels {
    pub struct LabelStyle {
        pub font_size: u32,
        pub font: String,
        pub fill: String,
    }

    impl Default for LabelStyle {
        fn default() -> Self {
            Self {
                font_size: 14,
                font: "Arial".into(),
                fill: "black".into(),
            }
        }
    }

    pub fn unit_coords(x: i32, z: i32, style: &LabelStyle) -> String {
        format!(
            r#"<text x="175" y="185" text-anchor="start" font-size="{}" font-family="{}" fill="{}">{}, {}</text>"#,
            style.font_size, style.font, style.fill, x, z
        )
    }
}

// ─── Symbol Table ─────────────────────────────────────────────────────────────

pub struct EntityEntry {
    pub name: &'static str,
    pub code: &'static str, // 6-char MIL-STD-2525D entity code
    pub is_air: bool,
}

pub struct SymbolSetEntry {
    pub name: &'static str,
    pub code: &'static str, // 2-char symbol set code
    pub entities: &'static [EntityEntry],
}

pub struct ModifierEntry {
    pub name: &'static str,
    pub code: &'static str, // 2-char mod1 code
}

pub static SYMBOL_SETS: &[SymbolSetEntry] = &[
    SymbolSetEntry {
        name: "Air",
        code: "01",
        entities: &[
            EntityEntry {
                name: "Fixed Wing",
                code: "110100",
                is_air: true,
            },
            EntityEntry {
                name: "Rotary Wing",
                code: "110200",
                is_air: true,
            },
            EntityEntry {
                name: "UAV",
                code: "110300",
                is_air: true,
            },
        ],
    },
    SymbolSetEntry {
        name: "Land Unit",
        code: "10",
        entities: &[
            EntityEntry {
                name: "Infantry",
                code: "121100",
                is_air: false,
            },
            EntityEntry {
                name: "Armor",
                code: "120500",
                is_air: false,
            },
            EntityEntry {
                name: "SAM Site",
                code: "130102",
                is_air: false,
            },
        ],
    },
    SymbolSetEntry {
        name: "Land Equipment",
        code: "15",
        entities: &[EntityEntry {
            name: "Radar",
            code: "220300",
            is_air: false,
        }],
    },
    SymbolSetEntry {
        name: "Sea Surface",
        code: "30",
        entities: &[EntityEntry {
            name: "Carrier",
            code: "120100",
            is_air: false,
        }],
    },
];

pub static MODIFIERS: &[ModifierEntry] = &[
    ModifierEntry { name: "None", code: "00" },
    //ModifierEntry {
    //    name: "Short Range",
    //    code: "01",
    //},
    //ModifierEntry {
    //    name: "Medium Range",
    //    code: "02",
    //},
    //ModifierEntry {
    //    name: "Long Range",
    //    code: "03",
    //},
];

// ─── Affiliation → SIDC identity ─────────────────────────────────────────────

impl Affiliation {
    /// MIL-STD-2525D standard identity digit (SIDC index 3).
    pub fn sidc_identity(self) -> char {
        match self {
            Affiliation::Pending => '0',
            Affiliation::Unknown => '1',
            Affiliation::AssumedFriend => '2',
            Affiliation::Friend => '3',
            Affiliation::Neutral => '4',
            Affiliation::SuspectJoker => '5',
            Affiliation::HostileFaker => '6',
        }
    }
}

// ─── SVG builder ─────────────────────────────────────────────────────────────

pub fn build_svg(
    affiliation: Affiliation,
    set_idx: usize,
    entity_idx: usize,
    mod_idx: usize,
    id: u32,
    pos: Option<(i32, i32)>,
    label_style: &labels::LabelStyle,
) -> String {
    let set = &SYMBOL_SETS[set_idx];
    let entity = &set.entities[entity_idx];
    let modifier = &MODIFIERS[mod_idx];

    // 10 + ctx(0) + id(1) + SS(2) + 0000(4) + entity(6) + mod1(2) + 00(2) = 20
    let sidc = format!("100{}{}0000{}{}00", affiliation.sidc_identity(), set.code, entity.code, modifier.code,);

    let ud = id.to_string();
    let mut svg = ms_svg(&sidc, 100.0, Some(&ud));

    if let Some((x, z)) = pos {
        let overlay = labels::unit_coords(x, z, label_style);
        svg = svg.replace("</svg>", &format!("{overlay}</svg>"));
    }
    svg
}
