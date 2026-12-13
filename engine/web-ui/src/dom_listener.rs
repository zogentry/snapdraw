use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Event, EventTarget};

type Result<T> = std::result::Result<T, JsValue>;

pub struct Listener {
    node: EventTarget,
    name: &'static str,
    capture: bool,
    callback: Closure<dyn FnMut(Event)>,
}

impl Listener {
    pub fn attach(
        node: &EventTarget,
        name: &'static str,
        handler: impl Fn(Event) -> Result<()> + 'static,
    ) -> Result<Self> {
        Self::with_capture(node, name, false, handler)
    }

    pub fn capture(
        node: &EventTarget,
        name: &'static str,
        handler: impl Fn(Event) -> Result<()> + 'static,
    ) -> Result<Self> {
        Self::with_capture(node, name, true, handler)
    }

    fn with_capture(
        node: &EventTarget,
        name: &'static str,
        capture: bool,
        handler: impl Fn(Event) -> Result<()> + 'static,
    ) -> Result<Self> {
        let callback = Closure::wrap(Box::new(move |event| {
            if let Err(err) = handler(event) {
                wasm_bindgen::throw_val(err);
            }
        }) as Box<dyn FnMut(Event)>);
        node.add_event_listener_with_callback_and_bool(
            name,
            callback.as_ref().unchecked_ref(),
            capture,
        )?;
        Ok(Self {
            node: node.clone(),
            name,
            capture,
            callback,
        })
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.node.remove_event_listener_with_callback_and_bool(
            self.name,
            self.callback.as_ref().unchecked_ref(),
            self.capture,
        );
    }
}
