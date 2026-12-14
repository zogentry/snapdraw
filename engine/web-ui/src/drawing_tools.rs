//! Transient tool state shared by one editor, its toolbar, and its hover/click adapter.
use std::{cell::RefCell, collections::HashSet, rc::Rc};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const MODE_TYPE: &str = r#"
export type DrawingToolName = 'single' | 'double' | 'mixed-double' | 'triple' | 'wedge' | 'dash' | 'ionic'
    | 'ring-3' | 'ring-4' | 'ring-5' | 'ring-6' | 'ring-7' | 'ring-8' | 'phenyl'
    | `atom-${string}` | 'charge-plus' | 'charge-minus' | 'eraser' | 'text';
"#;
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "DrawingToolName")]
    pub type ToolName;
}
#[derive(Clone, PartialEq)]
pub(crate) enum Tool {
    Single,
    Double,
    Crossed,
    Triple,
    Wedge,
    Dash,
    Ionic,
    Ring(u8),
    Phenyl,
    Atom(String),
    AddCharge,
    RemoveCharge,
    Eraser,
    Text,
}
impl Tool {
    pub(crate) fn name(&self) -> String {
        match self {
            Self::Single => "single",
            Self::Double => "double",
            Self::Crossed => "mixed-double",
            Self::Triple => "triple",
            Self::Wedge => "wedge",
            Self::Dash => "dash",
            Self::Ionic => "ionic",
            Self::Phenyl => "phenyl",
            Self::Eraser => "eraser",
            Self::Text => "text",
            Self::AddCharge => "charge-plus",
            Self::RemoveCharge => "charge-minus",
            Self::Ring(n) => return format!("ring-{n}"),
            Self::Atom(s) => return format!("atom-{s}"),
        }
        .into()
    }
    fn parse(s: &str, elements: &HashSet<String>) -> Result<Self, &'static str> {
        Ok(match s {
            "single" => Self::Single,
            "double" => Self::Double,
            "mixed-double" => Self::Crossed,
            "triple" => Self::Triple,
            "wedge" => Self::Wedge,
            "dash" => Self::Dash,
            "ionic" => Self::Ionic,
            "phenyl" => Self::Phenyl,
            "eraser" => Self::Eraser,
            "text" => Self::Text,
            "charge-plus" => Self::AddCharge,
            "charge-minus" => Self::RemoveCharge,
            "ring-3" | "ring-4" | "ring-5" | "ring-6" | "ring-7" | "ring-8" => {
                Self::Ring(s.as_bytes()[5] - b'0')
            }
            _ => match s.strip_prefix("atom-") {
                Some(symbol) if elements.contains(symbol) => Self::Atom(symbol.into()),
                _ => return Err("Unsupported drawing tool"),
            },
        })
    }
}

#[wasm_bindgen]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ToolTarget {
    Background,
    Atom,
    Bond,
}
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ToolEffect {
    Default,
    Delete,
    Relabel,
    CreateAtom,
    AddCharge,
    RemoveCharge,
    AddCounterion,
    ExtendDouble,
    ExtendTriple,
    Wedge,
    Dash,
    FlipWedge,
    SetDouble,
    CycleDouble,
    SetCrossed,
    SetTriple,
    SetIonic,
}
fn effect(tool: Option<&Tool>, target: ToolTarget, bond_shape: u8) -> ToolEffect {
    use ToolEffect as E;
    match (tool, target) {
        (Some(Tool::Eraser), ToolTarget::Atom | ToolTarget::Bond) => E::Delete,
        (Some(Tool::Atom(_)), ToolTarget::Atom) => E::Relabel,
        (Some(Tool::Atom(_)), ToolTarget::Background) => E::CreateAtom,
        (Some(Tool::AddCharge), ToolTarget::Atom) => E::AddCharge,
        (Some(Tool::RemoveCharge), ToolTarget::Atom) => E::RemoveCharge,
        (Some(Tool::Ionic), ToolTarget::Atom) => E::AddCounterion,
        (Some(Tool::Double), ToolTarget::Atom) => E::ExtendDouble,
        (Some(Tool::Triple), ToolTarget::Atom) => E::ExtendTriple,
        (Some(Tool::Wedge), ToolTarget::Bond) if bond_shape == 3 => E::FlipWedge,
        (Some(Tool::Dash), ToolTarget::Bond) if bond_shape == 4 => E::FlipWedge,
        (Some(Tool::Wedge), ToolTarget::Bond) => E::Wedge,
        (Some(Tool::Dash), ToolTarget::Bond) => E::Dash,
        (Some(Tool::Double), ToolTarget::Bond) if bond_shape == 1 => E::CycleDouble,
        (Some(Tool::Double), ToolTarget::Bond) => E::SetDouble,
        (Some(Tool::Crossed), ToolTarget::Bond) => E::SetCrossed,
        (Some(Tool::Triple), ToolTarget::Bond) => E::SetTriple,
        (Some(Tool::Ionic), ToolTarget::Bond) => E::SetIonic,
        _ => E::Default,
    }
}

#[wasm_bindgen]
pub struct DrawingTools {
    pub(crate) active: Rc<RefCell<Option<Tool>>>,
    elements: HashSet<String>,
}
#[wasm_bindgen]
impl DrawingTools {
    #[wasm_bindgen(constructor)]
    pub fn new(elements: Vec<String>) -> Self {
        Self {
            active: Rc::new(RefCell::new(Some(Tool::Single))),
            elements: elements.into_iter().collect(),
        }
    }
    pub fn current(&self) -> Option<ToolName> {
        self.active
            .borrow()
            .as_ref()
            .map(|m| JsValue::from_str(&m.name()).unchecked_into())
    }
    pub fn set(&self, name: Option<ToolName>) -> Result<bool, JsValue> {
        let next = match name {
            Some(value) => Some(Tool::parse(
                &value.as_string().ok_or("Expected a drawing tool name")?,
                &self.elements,
            )?),
            None => None,
        };
        let mut active = self.active.borrow_mut();
        if *active == next {
            return Ok(false);
        }
        *active = next;
        Ok(true)
    }
    pub fn ring_code(&self) -> u8 {
        match *self.active.borrow() {
            Some(Tool::Ring(n)) => n,
            Some(Tool::Phenyl) => 9,
            _ => 0,
        }
    }
    pub fn atom_symbol(&self) -> Option<String> {
        match &*self.active.borrow() {
            Some(Tool::Atom(s)) => Some(s.clone()),
            _ => None,
        }
    }
    pub fn effect(&self, target: ToolTarget, bond_shape: u8) -> ToolEffect {
        effect(self.active.borrow().as_ref(), target, bond_shape)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tool_selects_the_action_for_its_target() {
        let elements = HashSet::from(["Pd".into(), "N".into()]);
        for name in [
            "atom-Pd",
            "ring-5",
            "phenyl",
            "eraser",
            "double",
            "mixed-double",
        ] {
            assert_eq!(Tool::parse(name, &elements).unwrap().name(), name);
        }
        for name in [
            "atom-Unknown",
            "ring-05",
            "ring-9",
            "periodic-table",
            "ring-templates",
        ] {
            assert!(Tool::parse(name, &elements).is_err());
        }
        assert_eq!(
            effect(Some(&Tool::Wedge), ToolTarget::Bond, 3),
            ToolEffect::FlipWedge
        );
        assert_eq!(
            effect(Some(&Tool::Double), ToolTarget::Bond, 1),
            ToolEffect::CycleDouble
        );
        assert_eq!(
            effect(Some(&Tool::Double), ToolTarget::Atom, 0),
            ToolEffect::ExtendDouble
        );
        assert_eq!(
            effect(Some(&Tool::Atom("N".into())), ToolTarget::Background, 0),
            ToolEffect::CreateAtom
        );
    }
}
