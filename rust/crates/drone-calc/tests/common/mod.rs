//! Drone générique du catalogue public, à modifier.
#![allow(dead_code)] // chaque essai n'en utilise qu'une partie
use content_id::ContentId;
use drone_calc::{CalcError, Physics, physics};
use drone_spec::{Assembly, Part, Sheet, Src, Value};

macro_rules! part {
    ($name:literal) => {
        include_str!(concat!(
            "../../../hangar-core/catalog/generic-",
            $name,
            ".toml"
        ))
    };
}

#[derive(Clone)]
pub struct Build {
    pub sheet: Sheet,
    pub parts: Vec<Part>,
}

impl Build {
    pub fn generic() -> Self {
        let texts = [
            part!("battery"),
            part!("camera"),
            part!("esc"),
            part!("fc"),
            part!("frame"),
            part!("frame-arms"),
            part!("motor"),
            part!("payload"),
            part!("prop"),
            part!("receiver"),
        ];
        let sheet = include_bytes!("../../../hangar-core/catalog/generic-5in.json");
        Self {
            sheet: Sheet::from_json(sheet).unwrap(),
            parts: texts.map(|t| Part::from_toml(t).unwrap()).into(),
        }
    }

    pub fn part(&mut self, id: &str) -> &mut Part {
        self.parts.iter_mut().find(|p| p.id.as_str() == id).unwrap()
    }

    pub fn set(&mut self, id: &str, param: &str, v: f64) {
        let value = Value {
            v,
            src: Src::Suppose,
            sigma: 0.05,
            source: None,
        };
        self.part(id).params.insert(param.into(), value);
    }

    pub fn assembly(&self) -> Assembly {
        let find = |id: &_| self.parts.iter().find(|p| p.id == *id).cloned();
        Assembly::new(self.sheet.clone(), find).unwrap()
    }

    pub fn try_physics(&self) -> Result<Physics, CalcError> {
        let id = ContentId::new("local/essai").unwrap();
        physics(&self.assembly(), &self.parts, &id, 3)
    }

    pub fn physics(&self) -> Physics {
        self.try_physics().unwrap()
    }
}
