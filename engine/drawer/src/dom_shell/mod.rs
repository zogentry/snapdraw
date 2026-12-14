//! Browser DOM & Canvas2D shell (`#[cfg(target_arch = "wasm32")]`) wrapping
//! `snapchem-web-ui` widgets (`CanvasViewport`, `ChemistryToolbar`,
//! `MolecularInfoPanel`, `ElementPicker`, `RingTemplatePickerDialog`,
//! `DrawingContextMenu` + `LabelEditor`, `TransformToolbar` + `RotationDial`,
//! `ProjectTableList`) and `snapchem-views` UI primitives with 100% RAII cleanup.

mod chrome;
mod help;
mod helpers;
mod mount;
mod panels;
mod popovers;
mod reflow;
mod render;
mod shape_tuning;
mod sync;
mod text_tuning;

use crate::session::BondStyleName;
use js_sys::Array;
use popovers::{ContextMenuOverlay, RingTemplateOverlay, TextEditorOverlay};
use reflow::NavbarOverflow;
use snapdraw_core::model::{AtomId, BondId};
use snapdraw_web_ui::canvas_viewport::CanvasViewport;
use snapdraw_web_ui::chemistry_toolbar::ChemistryToolbar;
use snapdraw_web_ui::dom_listener::Listener;
use snapdraw_web_ui::drawing_tools::DrawingTools;
use snapdraw_web_ui::element_picker::ElementPicker;
use snapdraw_web_ui::ghs_pictogram::GhsPictogramView;
use snapdraw_web_ui::molecular_info::MolecularInfoPanel;
use snapdraw_web_ui::project_table::ProjectTableList;
use snapdraw_web_ui::transform_toolbar::TransformToolbar;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use wasm_bindgen::prelude::Closure;
use web_sys::{
    Document, Element, HtmlButtonElement, HtmlElement, HtmlInputElement, KeyboardEvent,
    MediaQueryList, ResizeObserver, Window,
};

pub type AtomActionCb = Rc<dyn Fn(AtomId, &str)>;
pub type CanvasActionCb = Rc<dyn Fn(&str, f64, f64)>;
pub type PointerCb = Rc<dyn Fn(&str, f64, f64, f64, f64, i32, bool, bool, bool)>;
pub type ExportCb = Rc<dyn Fn(Option<String>, &str, &str) -> bool>;
pub type ElementSelectCb = Rc<dyn Fn(&str, Option<AtomId>)>;
pub type TemplateSelectCb = Rc<dyn Fn(&str, Option<f64>, Option<f64>)>;
pub type TextCommitCb = Rc<dyn Fn(Option<String>, f64, f64, String)>;
pub type ShapeStyleCb = Rc<dyn Fn(crate::session::ShapeStylePatch)>;
pub type TextStyleCb = Rc<dyn Fn(crate::session::TextStylePatch)>;
/// Callback returning status text (`Ok(summary)`) or error message (`Err(msg)`) after auto-importing.
pub type ImportAutoCb = Rc<dyn Fn(&str, Option<&str>, bool) -> Result<String, String>>;
/// Callback handling system or internal clipboard paste, returning toast message on success.
pub type PasteTextCb = Rc<dyn Fn(Option<&str>) -> Result<String, String>>;
/// Callback handling native copy (`false`) or cut (`true`), returning plain-text clipboard payload.
pub type CopyOrCutCb = Rc<dyn Fn(bool) -> Option<String>>;
pub type WheelCb = Rc<dyn Fn(f64, f64, f64, f64, bool)>;
pub type ProjectSelectCb = Rc<dyn Fn(&str, bool, bool)>;

/// Callback dispatch table handed into [`DomShell::mount`] so all UI events route
/// straight back to [`crate::SnapChemDrawer`] safely without reentrant `RefCell` borrows.
#[derive(Clone)]
pub struct DomActions {
    pub on_pointer: PointerCb,
    pub on_double_click: Rc<dyn Fn(f64, f64)>,
    pub on_text_commit: TextCommitCb,
    pub on_text_cancel: Rc<dyn Fn()>,
    pub on_wheel: WheelCb,
    pub on_context_menu: Rc<dyn Fn(f64, f64, f64, f64)>,
    pub on_key_down: Rc<dyn Fn(&KeyboardEvent)>,
    pub on_key_up: Rc<dyn Fn(&KeyboardEvent)>,
    pub on_resize: Rc<dyn Fn(f64, f64, f64)>,
    pub on_choose_tool: Rc<dyn Fn(&str)>,
    pub on_toolbar_action: Rc<dyn Fn(&str)>,
    pub on_theme_cycle: Rc<dyn Fn()>,
    pub on_import_v3: Rc<dyn Fn(&str)>,
    pub on_import_auto: ImportAutoCb,
    pub on_paste_text: PasteTextCb,
    pub on_copy_or_cut: CopyOrCutCb,
    pub on_cleanup_2d: Rc<dyn Fn()>,
    pub on_toggle_stereo: Rc<dyn Fn()>,
    pub on_toggle_help: Rc<dyn Fn(Option<bool>)>,
    pub on_export: ExportCb,
    pub on_undo: Rc<dyn Fn()>,
    pub on_redo: Rc<dyn Fn()>,
    pub on_clear: Rc<dyn Fn()>,
    pub on_recenter: Rc<dyn Fn()>,
    pub on_zoom_slider: Rc<dyn Fn(f64)>,
    pub on_zoom_in: Rc<dyn Fn()>,
    pub on_zoom_out: Rc<dyn Fn()>,
    pub on_zoom_reset: Rc<dyn Fn()>,
    pub on_zoom_fit: Rc<dyn Fn()>,
    pub on_toggle_sidebar: Rc<dyn Fn()>,
    pub on_transform: Rc<dyn Fn(u32, f64)>,
    pub on_project_select: ProjectSelectCb,
    pub on_project_hover: Rc<dyn Fn(Option<String>)>,
    pub on_project_toggle_vis: Rc<dyn Fn(&str)>,
    pub on_project_delete: Rc<dyn Fn(&str)>,
    pub on_project_clear: Rc<dyn Fn()>,
    pub on_element_select: ElementSelectCb,
    pub on_template_select: TemplateSelectCb,
    pub on_atom_context_action: AtomActionCb,
    pub on_label_commit: Rc<dyn Fn(AtomId, String)>,
    pub on_bond_style: Rc<dyn Fn(BondId, BondStyleName)>,
    pub on_canvas_context_action: CanvasActionCb,
    pub on_close_overlays: Rc<dyn Fn()>,
    pub on_system_prefers_dark: Rc<dyn Fn(bool)>,
    pub on_toggle_settings: Rc<dyn Fn(Option<bool>)>,
    pub on_update_style: Rc<dyn Fn(serde_json::Value)>,
    pub on_reset_style: Rc<dyn Fn()>,
    pub on_insert_arrow: Rc<dyn Fn()>,
    pub on_insert_visual_arrow: Rc<dyn Fn()>,
    pub on_add_rect: Rc<dyn Fn()>,
    pub on_shape_style_patch: ShapeStyleCb,
    pub on_text_style_patch: TextStyleCb,
    pub on_search_substructure: Rc<dyn Fn(&str) -> serde_json::Value>,
    pub on_toggle_text_panel: Rc<dyn Fn(Option<bool>)>,
    pub on_insert_styled_text: Rc<dyn Fn(String)>,
    pub on_help_search: Rc<dyn Fn(String)>,
    pub on_tour_action: Rc<dyn Fn(&'static str)>,
}

/// Complete browser DOM & Canvas2D owner for [`crate::SnapChemDrawer`].
pub struct DomShell {
    doc: Document,
    win: Window,
    host: Element,
    stage_mount: Element,
    empty_crosshair_el: HtmlElement,
    reagent_overlay_mount: Element,
    sidebar_resize_handle: HtmlElement,
    sidebar_mount: Element,
    center_group: HtmlElement,
    right_group: HtmlElement,
    toolbar_mount: HtmlElement,
    sidebar_top_mount: HtmlElement,
    sidebar_split_handle: HtmlElement,
    sidebar_bottom_mount: Element,
    sidebar_split_ratio: Rc<Cell<f64>>,
    table_expanded: Cell<bool>,
    sidebar_bottom_visible: Cell<bool>,
    sidebar_open: Cell<bool>,
    notebook_toolbar_mount: Element,
    undo_btn: HtmlButtonElement,
    redo_btn: HtmlButtonElement,
    settings_btn: HtmlButtonElement,
    settings_panel: HtmlElement,
    copy_btn: HtmlButtonElement,
    copy_menu: HtmlElement,
    sidebar_toggle_btn: HtmlButtonElement,
    minimal: bool,
    set_atom_size: HtmlInputElement,
    set_atom_size_val: Element,
    set_label_clearance: HtmlInputElement,
    set_label_clearance_val: Element,
    set_label_weight: HtmlInputElement,
    set_label_weight_val: Element,
    set_use_cpk: HtmlInputElement,
    set_bond_thick: HtmlInputElement,
    set_bond_thick_val: Element,
    set_bond_spacing: HtmlInputElement,
    set_bond_spacing_val: Element,
    set_bond_wedge: HtmlInputElement,
    set_bond_wedge_val: Element,
    set_pi_short: HtmlInputElement,
    set_pi_short_val: Element,
    set_bond_len: HtmlInputElement,
    set_bond_len_val: Element,
    set_arrow_len: HtmlInputElement,
    set_arrow_len_val: Element,
    arrow_head_btns: Vec<HtmlButtonElement>,
    set_show_stereo: HtmlInputElement,
    text_panel: HtmlElement,
    zoom_slider: HtmlInputElement,
    zoom_readout: Element,
    zoom_editing: Rc<Cell<bool>>,
    import_dialog: HtmlElement,
    help_trigger_wrap: Element,
    help_backdrop: HtmlElement,
    help_modal: HtmlElement,
    help_search_input: HtmlInputElement,
    help_search_clear: HtmlButtonElement,
    help_categories_list: Element,
    help_no_results: HtmlElement,
    help_no_results_text: Element,
    expanded_help_cats: Rc<RefCell<HashSet<String>>>,
    last_help_key: Option<(bool, String)>,
    tour_overlay: HtmlElement,
    tour_cutout: Element,
    tour_spotlight_ring: HtmlElement,
    tour_tooltip: HtmlElement,
    tour_step_counter: Element,
    tour_step_title: Element,
    tour_step_body: Element,
    tour_prev_btn: HtmlButtonElement,
    tour_next_btn: HtmlButtonElement,
    role_badges_overlay: Element,
    stereo_labels_overlay: Element,
    _sidebar_width: Rc<Cell<u32>>,
    viewport: CanvasViewport,
    drawing_tools: DrawingTools,
    toolbar: ChemistryToolbar,
    tuning_bars_stack: HtmlElement,
    shape_tuning: shape_tuning::ShapeTuningBarDom,
    text_tuning: text_tuning::TextTuningBarDom,
    transform_toolbar: TransformToolbar,
    molecular_info: MolecularInfoPanel,
    molecular_info_ghs: Element,
    molecular_info_ghs_tooltip: Element,
    molecular_info_ghs_views: Vec<GhsPictogramView>,
    molecular_info_ghs_listeners: Vec<Listener>,
    last_info_ghs_key: Option<(String, Vec<String>, Vec<String>)>,
    project_list: Rc<RefCell<ProjectTableList>>,
    element_picker: Option<ElementPicker>,
    ring_dialog: Option<RingTemplateOverlay>,
    context_menu: Option<ContextMenuOverlay>,
    text_editor: Option<TextEditorOverlay>,
    resize_observer: Option<ResizeObserver>,
    _resize_closure: Option<Closure<dyn FnMut(Array)>>,
    nav_overflow: Rc<RefCell<NavbarOverflow>>,
    nav_overflow_btn: HtmlButtonElement,
    nav_resize_observer: Option<ResizeObserver>,
    _nav_resize_closure: Option<Closure<dyn FnMut(Array)>>,
    _media_query: Option<MediaQueryList>,
    _media_listener: Option<Listener>,
    _listeners: Vec<Listener>,
    actions: DomActions,
}

impl Drop for DomShell {
    fn drop(&mut self) {
        self.close_all_overlays();
        self.tour_overlay.remove();
        self.settings_panel.remove();
        self.help_modal.remove();
        self.help_backdrop.remove();
        self.molecular_info_ghs_listeners.clear();
        self.molecular_info_ghs_views.clear();
        if let Some(obs) = self.resize_observer.take() {
            obs.disconnect();
        }
        if let Some(obs) = self.nav_resize_observer.take() {
            obs.disconnect();
        }
        self._listeners.clear();
        self._media_listener.take();
        self.host.set_inner_html("");
    }
}
