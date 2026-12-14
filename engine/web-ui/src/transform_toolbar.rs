use crate::dom_listener::Listener;
use crate::rotation_dial::RotationDial;
use snapdraw_rotation_gesture::{angle, delta, dragging};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Document, Element, HtmlElement, MouseEvent, Node, PointerEvent};

type Result<T> = std::result::Result<T, JsValue>;

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum TransformAction {
    Start,
    Rotate,
    Complete,
    FlipHorizontal,
    FlipVertical,
    Delete,
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "{ x: number, y: number }")]
    pub type CanvasPoint;
    #[wasm_bindgen(method, getter)]
    fn x(this: &CanvasPoint) -> f64;
    #[wasm_bindgen(method, getter)]
    fn y(this: &CanvasPoint) -> f64;

    #[wasm_bindgen(typescript_type = "{ y: number, center: { x: number, y: number } }")]
    pub type SelectionBounds;
    #[wasm_bindgen(method, getter)]
    fn center(this: &SelectionBounds) -> CanvasPoint;
    #[wasm_bindgen(method, getter, js_name = y)]
    fn top(this: &SelectionBounds) -> f64;

    #[wasm_bindgen(extends = js_sys::Function, typescript_type = "(action: TransformAction, degrees: number) => void")]
    pub type TransformHandler;

    #[wasm_bindgen(method, catch, js_name = call)]
    fn dispatch(
        this: &TransformHandler,
        receiver: &JsValue,
        action: TransformAction,
        degrees: f64,
    ) -> std::result::Result<(), JsValue>;
}

const BASE: &str = "flex items-center justify-center transition-all duration-150 bg-elevated/90 backdrop-blur-sm shadow-sm active:scale-95";
const FLIP: &str = "rounded-md hover:bg-accent/20 hover:text-accent cursor-pointer text-foreground";
const ROTATE: &str =
    "rounded-full hover:bg-accent/20 hover:text-accent cursor-grab text-foreground";
const DELETE: &str = "rounded-md hover:bg-[var(--accent-error)]/20 cursor-pointer";

fn button(
    doc: &Document,
    id: &str,
    title: &str,
    classes: &str,
    icon: &Element,
) -> Result<HtmlElement> {
    let node: HtmlElement = doc.create_element("button")?.dyn_into()?;
    node.set_attribute("type", "button")?;
    node.set_attribute("title", title)?;
    node.set_attribute("data-testid", id)?;
    node.set_class_name(&format!("{BASE} {classes}"));
    node.style()
        .set_css_text("width:26px;height:26px;border:1px solid var(--frame-border)");
    node.append_child(icon)?;
    Ok(node)
}
fn position(node: &HtmlElement, x: f64, y: f64) -> Result<()> {
    node.style().set_property("left", &format!("{x}px"))?;
    node.style().set_property("top", &format!("{y}px"))
}

fn read_optional_point(obj: &JsValue, prop: &str) -> Option<(f64, f64)> {
    let val = js_sys::Reflect::get(obj, &JsValue::from_str(prop))
        .ok()
        .filter(|v| !v.is_undefined() && !v.is_null())?;
    let x = js_sys::Reflect::get(&val, &JsValue::from_str("x"))
        .ok()?
        .as_f64()?;
    let y = js_sys::Reflect::get(&val, &JsValue::from_str("y"))
        .ok()?
        .as_f64()?;
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

struct Press {
    pointer: i32,
    start: [i32; 2],
    center: [f64; 2],
    angle: f64,
    dragged: bool,
    prior_cursor: String,
    dial: RotationDial,
    _listeners: Vec<Listener>,
}

struct Controls {
    anchor: Node,
    container: Element,
    body: HtmlElement,
    bar: HtmlElement,
    row: Element,
    buttons: [HtmlElement; 4],
    overlay: HtmlElement,
    svg: Element,
    emit: TransformHandler,
    center: Cell<Option<[f64; 2]>>,
    viewport: Cell<[f64; 4]>,
    selection_version: Cell<u32>,
    press: RefCell<Option<Press>>,
}

impl Controls {
    fn send(&self, action: TransformAction, degrees: f64) -> Result<()> {
        self.emit.dispatch(&JsValue::UNDEFINED, action, degrees)
    }

    fn mount(&self, node: &Element) -> Result<()> {
        if node.parent_node().is_none() {
            self.anchor
                .parent_node()
                .ok_or("Detached transform toolbar")?
                .insert_before(node, Some(&self.anchor))?;
        }
        Ok(())
    }

    fn hide_buttons(&self, hidden: bool) -> Result<()> {
        for b in &self.buttons {
            b.class_list().toggle_with_force("opacity-0", hidden)?;
            b.class_list()
                .toggle_with_force("pointer-events-none", hidden)?;
        }
        Ok(())
    }

    fn pointer_angle(&self, center: [f64; 2], event: &PointerEvent) -> f64 {
        let rect = self.container.get_bounding_client_rect();
        angle(
            f64::from(event.client_x()) - rect.left() - center[0],
            f64::from(event.client_y()) - rect.top() - center[1],
            5.,
        )
    }

    fn begin(self: &Rc<Self>, event: &PointerEvent) -> Result<()> {
        let Some(center) = self.center.get() else {
            return Ok(());
        };
        event.prevent_default();
        event.stop_propagation();
        if event.button() != 0 || !event.is_primary() || self.press.borrow().is_some() {
            return Ok(());
        }
        let listeners = self.press_listeners()?;
        let a = self.pointer_angle(center, event);
        let dial = RotationDial::new(&self.svg)?;
        dial.set_angle(a)?;
        position(&self.overlay, center[0], center[1])?;
        self.mount(&self.overlay)?;
        self.hide_buttons(true)?;
        let style = self.body.style();
        let prior_cursor = style.get_property_value("cursor")?;
        style.set_property("cursor", "grabbing")?;
        *self.press.borrow_mut() = Some(Press {
            pointer: event.pointer_id(),
            start: [event.client_x(), event.client_y()],
            center,
            angle: a,
            dragged: false,
            prior_cursor,
            dial,
            _listeners: listeners,
        });
        self.send(TransformAction::Start, 0.)
    }

    fn track(&self, event: &PointerEvent) -> Result<()> {
        let change = {
            let mut active = self.press.borrow_mut();
            let Some(p) = active.as_mut() else {
                return Ok(());
            };
            p.dragged = dragging(
                p.dragged,
                f64::from(event.client_x()) - f64::from(p.start[0]),
                f64::from(event.client_y()) - f64::from(p.start[1]),
            );
            if !p.dragged {
                return Ok(());
            }
            let a = self.pointer_angle(p.center, event);
            let change = delta(p.angle, a);
            p.angle = a;
            p.dial.set_angle(a)?;
            change
        };
        // Application callbacks may synchronously update or unmount this component.
        if change != 0. {
            self.send(TransformAction::Rotate, change)?;
        }
        Ok(())
    }

    fn finish(&self, click_if_stationary: bool) -> Result<()> {
        let active = self.press.borrow_mut().take();
        if let Some(p) = active {
            self.overlay.remove();
            self.hide_buttons(false)?;
            let style = self.body.style();
            if style.get_property_value("cursor")? == "grabbing" {
                style.set_property("cursor", &p.prior_cursor)?;
            }
            let angle_result = if click_if_stationary && !p.dragged {
                self.send(TransformAction::Rotate, 15.)
            } else {
                Ok(())
            };
            return angle_result.and(self.send(TransformAction::Complete, 0.));
        }
        Ok(())
    }

    // Idle canvas movement never enters this toolbar. Dropping the press releases
    // these document/window handlers even when the editor unmounts mid-gesture.
    fn press_listeners(self: &Rc<Self>) -> Result<Vec<Listener>> {
        let doc = self
            .anchor
            .owner_document()
            .ok_or("Missing transform document")?;
        let window = doc.default_view().ok_or("Missing window")?;
        let weak = Rc::downgrade(self);
        let pointer = |kind, handler: fn(&Controls, &PointerEvent) -> Result<()>| {
            let weak = weak.clone();
            Listener::attach(&doc, kind, move |event| {
                if let Some(c) = weak.upgrade() {
                    let event = event.dyn_ref().ok_or("Missing pointer")?;
                    if c.owns(event) {
                        handler(&c, event)?;
                    }
                }
                Ok(())
            })
        };
        Ok(vec![
            pointer("pointermove", Controls::track)?,
            pointer("pointerup", |c, e| {
                if e.button() == 0 {
                    c.track(e)?;
                    c.finish(true)?;
                }
                Ok(())
            })?,
            pointer("pointercancel", |c, _| c.finish(false))?,
            Listener::attach(&window, "blur", move |_| {
                if let Some(c) = weak.upgrade() {
                    c.finish(false)?;
                }
                Ok(())
            })?,
        ])
    }

    fn owns(&self, e: &PointerEvent) -> bool {
        self.press
            .borrow()
            .as_ref()
            .is_some_and(|p| p.pointer == e.pointer_id())
    }
}

#[wasm_bindgen]
pub struct TransformToolbar {
    controls: Rc<Controls>,
    _listeners: Vec<Listener>,
}

#[wasm_bindgen]
impl TransformToolbar {
    #[wasm_bindgen(constructor)]
    pub fn new(
        anchor: &Node,
        container: &Element,
        horizontal: &Element,
        vertical: &Element,
        rotate: &Element,
        delete: &Element,
        emit: TransformHandler,
    ) -> Result<TransformToolbar> {
        let doc = anchor
            .owner_document()
            .ok_or("Missing transform document")?;
        let body = doc.body().ok_or("Missing body")?;
        let bar: HtmlElement = doc.create_element("div")?.dyn_into()?;
        bar.set_class_name("absolute pointer-events-none z-50");
        bar.style()
            .set_property("transform", "translate(-50%, -100%)")?;
        let row = doc.create_element("div")?;
        row.set_class_name("flex items-center gap-1 pointer-events-auto");
        bar.append_child(&row)?;
        let buttons = [
            button(
                &doc,
                "transform-flip-h",
                "Flip Horizontal (H)",
                FLIP,
                horizontal,
            )?,
            button(
                &doc,
                "transform-flip-v",
                "Flip Vertical (V)",
                FLIP,
                vertical,
            )?,
            button(
                &doc,
                "transform-rotate",
                "Drag to rotate, click for 15°",
                ROTATE,
                rotate,
            )?,
            button(
                &doc,
                "transform-delete",
                "Delete Selection (⌫)",
                DELETE,
                delete,
            )?,
        ];
        buttons[3]
            .style()
            .set_property("color", "var(--accent-error)")?;
        let overlay: HtmlElement = doc.create_element("div")?.dyn_into()?;
        overlay.set_class_name("absolute pointer-events-none z-40");
        overlay
            .style()
            .set_property("transform", "translate(-50%, -50%)")?;
        let svg = doc.create_element_ns(Some("http://www.w3.org/2000/svg"), "svg")?;
        overlay.append_child(&svg)?;
        let controls = Rc::new(Controls {
            anchor: anchor.clone(),
            container: container.clone(),
            body,
            bar,
            row,
            buttons,
            overlay,
            svg,
            emit,
            center: Cell::new(None),
            viewport: Cell::new([0.; 4]),
            selection_version: Cell::new(0),
            press: RefCell::new(None),
        });
        let mut listeners = Vec::new();
        for (control, action) in controls.buttons.iter().zip([
            TransformAction::FlipHorizontal,
            TransformAction::FlipVertical,
            TransformAction::Rotate,
            TransformAction::Delete,
        ]) {
            let c = Rc::clone(&controls);
            listeners.push(Listener::attach(control, "click", move |event| {
                if matches!(action, TransformAction::Rotate) {
                    if event
                        .dyn_ref::<MouseEvent>()
                        .is_some_and(|mouse| mouse.detail() == 0)
                        && c.press.borrow().is_none()
                    {
                        event.stop_propagation();
                        c.send(TransformAction::Start, 0.)?;
                        let rotation = c.send(TransformAction::Rotate, 15.);
                        return rotation.and(c.send(TransformAction::Complete, 0.));
                    }
                    return Ok(());
                }
                event.prevent_default();
                event.stop_propagation();
                c.send(action, 0.)
            })?);
        }
        let c = Rc::clone(&controls);
        listeners.push(Listener::attach(
            &controls.buttons[2],
            "pointerdown",
            move |e| c.begin(e.dyn_ref().ok_or("Missing pointer")?),
        )?);
        Ok(Self {
            controls,
            _listeners: listeners,
        })
    }

    pub fn update(
        &self,
        selection_version: u32,
        flip: bool,
        rotate: bool,
        bounds: Option<SelectionBounds>,
        offset: &CanvasPoint,
        scale: &CanvasPoint,
    ) -> Result<()> {
        let c = &self.controls;
        let viewport = [offset.x(), offset.y(), scale.x(), scale.y()];
        let [offset_x, offset_y, scale_x, scale_y] = viewport;
        let changed_view = c.viewport.replace(viewport) != viewport;
        let changed_selection = c.selection_version.replace(selection_version) != selection_version;
        if bounds.is_none() || !rotate || changed_view || changed_selection {
            c.finish(false)?;
        }
        let Some(bounds) = bounds else {
            c.center.set(None);
            c.bar.remove();
            return Ok(());
        };
        let center = bounds.center();
        let (px, py) = read_optional_point(bounds.as_ref(), "pivot")
            .unwrap_or_else(|| (center.x(), center.y()));
        let x = (center.x() - offset_x) * scale_x;
        c.center
            .set(Some([(px - offset_x) * scale_x, (py - offset_y) * scale_y]));
        position(&c.bar, x, (bounds.top() - offset_y) * scale_y)?;
        // Keep retained buttons in place so native keyboard focus survives position updates.
        let visible = [flip, flip, rotate, true];
        let mut next: Option<&Node> = None;
        for (button, show) in c.buttons.iter().zip(visible).rev() {
            if show {
                if button.parent_node().is_none() {
                    c.row.insert_before(button, next)?;
                }
                next = Some(button);
            } else {
                button.remove();
            }
        }
        c.mount(&c.bar)
    }
}

impl Drop for TransformToolbar {
    fn drop(&mut self) {
        let _ = self.controls.finish(false);
        self.controls.bar.remove();
        self.controls.overlay.remove();
    }
}
