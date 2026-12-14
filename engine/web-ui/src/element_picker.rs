//! Native DOM implementation of the drawer's element picker.
use super::element;
use js_sys::Function;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Document, Element, Event, KeyboardEvent};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(extends = Function, typescript_type = "(symbol: string) => void")]
    pub type SelectElement;
    #[wasm_bindgen(extends = Function, typescript_type = "() => void")]
    #[derive(Clone)]
    pub type ClosePicker;
}

type UiResult<T> = Result<T, JsValue>;
type Listener = Closure<dyn FnMut(Event)>;

#[derive(Clone, Copy)]
enum Family {
    Alkali,
    AlkalineEarth,
    Transition,
    PostTransition,
    Metalloid,
    Nonmetal,
    Halogen,
    NobleGas,
    Lanthanide,
    Actinide,
}
impl Family {
    fn classes(self) -> &'static str {
        match self {
            Self::Alkali => "bg-red-500/30 hover:bg-red-500/50",
            Self::AlkalineEarth => "bg-orange-500/30 hover:bg-orange-500/50",
            Self::Transition => "bg-yellow-500/30 hover:bg-yellow-500/50",
            Self::PostTransition => "bg-green-500/30 hover:bg-green-500/50",
            Self::Metalloid => "bg-teal-500/30 hover:bg-teal-500/50",
            Self::Nonmetal => "bg-blue-500/30 hover:bg-blue-500/50",
            Self::Halogen => "bg-indigo-500/30 hover:bg-indigo-500/50",
            Self::NobleGas => "bg-purple-500/30 hover:bg-purple-500/50",
            Self::Lanthanide => "bg-pink-500/30 hover:bg-pink-500/50",
            Self::Actinide => "bg-rose-500/30 hover:bg-rose-500/50",
        }
    }
}

// Number at a 1-based cell in the original 18-column layout.
fn atomic_number(row: u8, col: u8) -> Option<u8> {
    match (row, col) {
        (1, 1) => Some(1),
        (1, 18) => Some(2),
        (2, 1..=2) => Some(col + 2),
        (2, 13..=18) => Some(col - 8),
        (3, 1..=2) => Some(col + 10),
        (3, 13..=18) => Some(col),
        (4, _) => Some(col + 18),
        (5, _) => Some(col + 36),
        (6, 1..=2) => Some(col + 54),
        (6, 4..=18) => Some(col + 68),
        (7, 1..=2) => Some(col + 86),
        (9, 4..=18) => Some(col + 53),
        (10, 4..=18) => Some(col + 85),
        _ => None,
    }
}
fn family(row: u8, col: u8, number: u8) -> Family {
    use Family::*;
    match (row, col) {
        (9, _) => Lanthanide,
        (10, _) => Actinide,
        (1, 1) => Nonmetal,
        (_, 1) => Alkali,
        (_, 2) => AlkalineEarth,
        (_, 3..=12) => Transition,
        (_, 17) => Halogen,
        (_, 18) => NobleGas,
        _ => match number {
            5 | 14 | 32 | 33 | 51 | 52 | 84 => Metalloid,
            6 | 7 | 8 | 15 | 16 | 34 => Nonmetal,
            _ => PostTransition,
        },
    }
}
fn node(
    doc: &Document,
    parent: &Element,
    tag: &str,
    classes: &str,
    text: &str,
) -> UiResult<Element> {
    let el = element(doc, parent, tag, text)?;
    el.set_class_name(classes);
    Ok(el)
}

const TILE: &str = "flex flex-col items-center justify-center text-[12px] leading-tight border rounded-sm transition-all duration-150 cursor-pointer";
fn tile_class(family: Family, selected: bool) -> String {
    let border = if selected {
        "ring-2 ring-primary border-primary"
    } else {
        "border-transparent"
    };
    format!("{TILE} {} {border}", family.classes())
}

struct Cell {
    symbol: String,
    family: Family,
    button: Element,
}
#[wasm_bindgen]
pub struct ElementPicker {
    doc: Document,
    root: Element,
    cells: Vec<Cell>,
    click: Listener,
    key: Listener,
}
#[wasm_bindgen]
impl ElementPicker {
    #[wasm_bindgen(constructor)]
    pub fn new(
        mount: &Element,
        symbols: Vec<String>,
        names: Vec<String>,
        select: SelectElement,
        close: ClosePicker,
    ) -> UiResult<ElementPicker> {
        if names.len() != symbols.len() || names.len() < 103 {
            return Err("Incomplete element catalog".into());
        }
        let doc = mount
            .owner_document()
            .ok_or("No document for periodic table")?;
        let root = doc.create_element("div")?;
        let backdrop = node(&doc, &root, "div", "fixed inset-0 z-[75] bg-black/50", "")?;
        backdrop.set_attribute("data-dismiss", "backdrop")?;
        let panel=node(&doc,&root,"div","fixed z-[80] p-4 bg-elevated border border-frame-border rounded-lg shadow-xl top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 max-w-[95vw] max-h-[90vh] overflow-x-auto overflow-y-auto","")?;
        panel.set_attribute("role", "dialog")?;
        panel.set_attribute("aria-label", "Select Element")?;
        let header = node(
            &doc,
            &panel,
            "div",
            "flex items-center justify-between mb-3",
            "",
        )?;
        node(
            &doc,
            &header,
            "h2",
            "text-foreground text-sm font-semibold",
            "Select Element",
        )?;
        let dismiss = node(
            &doc,
            &header,
            "button",
            "text-foreground-muted hover:text-foreground text-lg leading-none px-1",
            "×",
        )?;
        dismiss.set_attribute("aria-label", "Close")?;
        dismiss.set_attribute("data-dismiss", "close")?;
        let grid = node(&doc, &panel, "div", "grid gap-0.5 min-w-[620px]", "")?;
        grid.set_attribute("style","grid-template-columns:repeat(18,minmax(34px,1fr));grid-template-rows:repeat(10,minmax(34px,1fr))")?;
        let mut cells = Vec::with_capacity(103);
        for row in 1..=10 {
            for col in 1..=18 {
                let tile = if let Some(number) = atomic_number(row, col) {
                    let i = usize::from(number - 1);
                    let symbol = &symbols[i];
                    let family = family(row, col, number);
                    let button = node(&doc, &grid, "button", &tile_class(family, false), "")?;
                    button.set_attribute("type", "button")?;
                    button.set_attribute("data-element", symbol)?;
                    button.set_attribute("title", &format!("{} ({number})", names[i]))?;
                    node(&doc, &button, "span", "font-bold text-foreground", symbol)?;
                    node(
                        &doc,
                        &button,
                        "span",
                        "text-[9px] text-foreground-muted",
                        &number.to_string(),
                    )?;
                    cells.push(Cell {
                        symbol: symbol.clone(),
                        family,
                        button: button.clone(),
                    });
                    button
                } else if col == 3 && matches!(row, 6 | 7 | 9 | 10) {
                    let (label, f) = if matches!(row, 6 | 9) {
                        ("*", Family::Lanthanide)
                    } else {
                        ("**", Family::Actinide)
                    };
                    node(
                        &doc,
                        &grid,
                        "div",
                        &format!(
                            "flex items-center justify-center text-[10px] text-foreground-muted {}",
                            f.classes()
                        ),
                        label,
                    )?
                } else {
                    element(&doc, &grid, "div", "")?
                };
                let height = if row == 8 { ";height:8px" } else { "" };
                tile.set_attribute(
                    "style",
                    &format!("grid-row:{row};grid-column:{col}{height}"),
                )?;
            }
        }
        let legend = node(
            &doc,
            &panel,
            "div",
            "mt-3 flex flex-wrap gap-2 text-[9px]",
            "",
        )?;
        for (label, family) in [
            ("Alkali", Family::Alkali),
            ("Transition", Family::Transition),
            ("Nonmetal", Family::Nonmetal),
            ("Halogen", Family::Halogen),
            ("Noble Gas", Family::NobleGas),
        ] {
            let item = node(&doc, &legend, "div", "flex items-center gap-1", "")?;
            node(
                &doc,
                &item,
                "div",
                &format!("w-3 h-3 rounded-sm {}", family.classes()),
                "",
            )?;
            node(&doc, &item, "span", "text-foreground-muted", label)?;
        }
        let dismiss = close.clone();
        let click = Closure::wrap(Box::new(move |e: Event| {
            let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            let Some(control) = target
                .closest("[data-element],[data-dismiss]")
                .unwrap_throw()
            else {
                return;
            };
            if let Some(symbol) = control.get_attribute("data-element") {
                select
                    .call1(&JsValue::UNDEFINED, &symbol.into())
                    .unwrap_throw();
            } else if control.get_attribute("data-dismiss").as_deref() == Some("backdrop") {
                e.prevent_default();
                e.stop_propagation();
            }
            dismiss.call0(&JsValue::UNDEFINED).unwrap_throw();
        }) as Box<dyn FnMut(Event)>);
        let key = Closure::wrap(Box::new(move |e: Event| {
            if e.dyn_ref::<KeyboardEvent>()
                .is_some_and(|k| k.key() == "Escape")
            {
                e.prevent_default();
                close.call0(&JsValue::UNDEFINED).unwrap_throw();
            }
        }) as Box<dyn FnMut(Event)>);
        let picker = Self {
            doc,
            root,
            cells,
            click,
            key,
        };
        picker
            .root
            .add_event_listener_with_callback("click", picker.click.as_ref().unchecked_ref())?;
        picker
            .doc
            .add_event_listener_with_callback("keydown", picker.key.as_ref().unchecked_ref())?;
        mount.append_child(&picker.root)?;
        Ok(picker)
    }
    pub fn highlight(&self, symbol: &str) {
        for cell in &self.cells {
            cell.button
                .set_class_name(&tile_class(cell.family, cell.symbol == symbol));
        }
    }
}
impl Drop for ElementPicker {
    fn drop(&mut self) {
        let _ = self
            .doc
            .remove_event_listener_with_callback("keydown", self.key.as_ref().unchecked_ref());
        let _ = self
            .root
            .remove_event_listener_with_callback("click", self.click.as_ref().unchecked_ref());
        self.root.remove();
    }
}
