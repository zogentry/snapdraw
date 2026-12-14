use super::helpers::{
    is_el_displayed, make_navbar_btn, make_navbar_divider, set_import_error_state, show_toast,
    wrap_inline_flex,
};
use super::panels::ImportDialogDom;
use super::reflow::{NavbarOverflow, NAVBAR_DOTS_SVG};
use super::{CopyOrCutCb, DomActions, DomShell, ExportCb, ImportAutoCb, PasteTextCb};
use crate::session::DrawerSession;
use js_sys::{Array, Function, Promise, Reflect};
use snapdraw_ui_primitives::ui::components::{
    copy_dropdown_btn_classes, navbar_icon_btn_classes, settings_trigger_btn_classes,
    COPY_MENU_CLASS, COPY_MENU_ITEM_CLASS, SIDEBAR_SPLIT_HANDLE_CLASS, SIDEBAR_TOGGLE_BTN_CLASS,
    ZOOM_SLIDER_CLASS, ZOOM_SLIDER_STYLE,
};
use snapdraw_ui_primitives::ui::icons::{
    render_svg_class, EMPTY_CANVAS_CROSSHAIR_SVG, ICON_ARROW_CLOCKWISE,
    ICON_ARROW_COUNTER_CLOCKWISE, ICON_BROOM, ICON_CARET_DOWN, ICON_CLIPBOARD_TEXT, ICON_COPY,
    ICON_CROSSHAIR_SIMPLE, ICON_FLOPPY_DISK, ICON_FOLDER_OPEN, ICON_GEAR, ICON_QUESTION,
    ICON_SIDEBAR_COLLAPSE, ICON_TRASH,
};
use snapdraw_web_ui::dom_listener::Listener;
use snapdraw_web_ui::project_table::ProjectTableList;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{
    ClipboardEvent, Document, DragEvent, Element, Event, FileReader, HtmlButtonElement,
    HtmlElement, HtmlInputElement, HtmlTextAreaElement, KeyboardEvent, MouseEvent, ResizeObserver,
    Window,
};

pub(super) struct CopyMenuRow {
    pub fmt_id: &'static str,
    pub copy_btn: HtmlButtonElement,
    pub copy_check: Element,
    pub save_btn: HtmlButtonElement,
    pub save_check: Element,
}

pub(super) struct NavbarDom {
    pub top_bar: Element,
    pub nav_inner: Element,
    pub left_group: Element,
    pub settings_container: Element,
    pub settings_btn: HtmlButtonElement,
    pub help_trigger_wrap: Element,
    pub help_btn: HtmlButtonElement,
    pub open_wrap: Element,
    pub open_btn: HtmlButtonElement,
    pub center_group: HtmlElement,
    pub copy_wrap: Element,
    pub copy_btn: HtmlButtonElement,
    pub copy_menu: HtmlElement,
    pub copy_menu_items: Vec<CopyMenuRow>,
    pub paste_wrap: Element,
    pub paste_btn: HtmlButtonElement,
    pub div_1: HtmlElement,
    pub undo_redo_group: Element,
    pub undo_btn: HtmlButtonElement,
    pub redo_btn: HtmlButtonElement,
    pub clear_wrap: Element,
    pub clear_btn: HtmlButtonElement,
    pub div_2: HtmlElement,
    pub cleanup_wrap: Element,
    pub cleanup_btn: HtmlButtonElement,
    pub recenter_wrap: Element,
    pub recenter_btn: HtmlButtonElement,
    pub right_group: HtmlElement,
    pub right_div: HtmlElement,
    pub zoom_wrap: Element,
    pub zoom_slider: HtmlInputElement,
    pub zoom_readout: Element,
    pub zoom_input: HtmlInputElement,
    pub zoom_editing: Rc<Cell<bool>>,
}

pub(super) struct WorkspaceDom {
    pub toolbar_mount: HtmlElement,
    pub stage_mount: Element,
    pub sidebar_toggle_btn: HtmlButtonElement,
    pub empty_crosshair_el: HtmlElement,
    pub sidebar_resize_handle: HtmlElement,
    pub sidebar_mount: Element,
    pub sidebar_top_mount: HtmlElement,
    pub sidebar_split_handle: HtmlElement,
    pub sidebar_bottom_mount: Element,
    pub reagent_overlay_mount: Element,
    pub notebook_toolbar_mount: Element,
    pub sidebar_split_ratio: Rc<Cell<f64>>,
}

pub(super) fn build_navbar(
    doc: &Document,
    card: &Element,
    session: &DrawerSession,
) -> Result<NavbarDom, JsValue> {
    let top_bar = doc.create_element("div")?;
    top_bar.set_class_name("bg-elevated");
    top_bar.set_attribute("style", "border-bottom: 1px solid var(--frame-border);")?;
    card.append_child(&top_bar)?;

    let nav_inner = doc.create_element("div")?;
    nav_inner.set_class_name("flex items-center px-3 py-1.5 justify-between");
    top_bar.append_child(&nav_inner)?;

    // LEFT: Settings, Help, Open File
    let left_group = doc.create_element("div")?;
    left_group.set_class_name("flex items-center gap-1");

    let settings_container = doc.create_element("div")?;
    settings_container.set_class_name("settings-panel-container relative");
    let settings_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    settings_btn.set_type("button");
    settings_btn.set_title("Editor Settings");
    settings_btn.set_attribute("data-testid", "drawer-settings-btn")?;
    settings_btn.set_attribute("aria-label", "Editor Settings")?;
    settings_btn.set_attribute("aria-pressed", "false")?;
    settings_btn.set_class_name(settings_trigger_btn_classes(false));
    settings_btn.set_inner_html(&render_svg_class(ICON_GEAR, "w-5 h-5"));
    let settings_wrap = wrap_inline_flex(doc, settings_btn.clone().into())?;
    settings_container.append_child(&settings_wrap)?;
    left_group.append_child(&settings_container)?;

    let help_trigger_wrap = doc.create_element("div")?;
    help_trigger_wrap.set_class_name("inline-block");
    let help_btn = make_navbar_btn(doc, ICON_QUESTION, "h-5 w-5", "Help", "drawer-help-btn")?;
    help_btn.set_attribute("data-tour", "help")?;
    let help_inner = wrap_inline_flex(doc, help_btn.clone().into())?;
    help_trigger_wrap.append_child(&help_inner)?;
    left_group.append_child(&help_trigger_wrap)?;

    let open_btn = make_navbar_btn(
        doc,
        ICON_FOLDER_OPEN,
        "h-5 w-5",
        "Open file or import structure",
        "drawer-import-btn",
    )?;
    open_btn.set_attribute("data-tour", "open-file")?;
    let open_wrap = wrap_inline_flex(doc, open_btn.clone().into())?;
    left_group.append_child(&open_wrap)?;
    nav_inner.append_child(&left_group)?;

    // CENTER: Copy/Paste || Undo/Redo/Trash || Cleanup/Recenter
    let center_group: HtmlElement = doc.create_element("div")?.dyn_into()?;
    center_group.set_class_name("flex items-center gap-1");

    let copy_dd = build_copy_dropdown(doc)?;
    let copy_wrap = copy_dd.copy_wrap;
    let copy_btn = copy_dd.copy_btn;
    let copy_menu = copy_dd.copy_menu;
    let copy_menu_items = copy_dd.copy_menu_items;
    center_group.append_child(&copy_wrap)?;

    let paste_btn = make_navbar_btn(
        doc,
        ICON_CLIPBOARD_TEXT,
        "h-5 w-5",
        "Paste (⌘V)",
        "drawer-paste-btn",
    )?;
    let paste_wrap = wrap_inline_flex(doc, paste_btn.clone().into())?;
    center_group.append_child(&paste_wrap)?;
    let div_1 = make_navbar_divider(doc)?;
    center_group.append_child(&div_1)?;

    let undo_redo_group = doc.create_element("div")?;
    undo_redo_group.set_class_name("flex items-center");
    undo_redo_group.set_attribute("data-tour", "undo-redo")?;
    let undo_btn = make_navbar_btn(
        doc,
        ICON_ARROW_COUNTER_CLOCKWISE,
        "h-5 w-5",
        "Undo (Ctrl+Z)",
        "undo-button",
    )?;
    let redo_btn = make_navbar_btn(
        doc,
        ICON_ARROW_CLOCKWISE,
        "h-5 w-5",
        "Redo (Ctrl+Y)",
        "redo-button",
    )?;
    let undo_wrap = wrap_inline_flex(doc, undo_btn.clone().into())?;
    let redo_wrap = wrap_inline_flex(doc, redo_btn.clone().into())?;
    undo_redo_group.append_child(&undo_wrap)?;
    undo_redo_group.append_child(&redo_wrap)?;
    center_group.append_child(&undo_redo_group)?;

    let clear_btn = make_navbar_btn(doc, ICON_TRASH, "h-5 w-5", "Clear Canvas", "clear-button")?;
    let clear_wrap = wrap_inline_flex(doc, clear_btn.clone().into())?;
    center_group.append_child(&clear_wrap)?;
    let div_2 = make_navbar_divider(doc)?;
    center_group.append_child(&div_2)?;

    let cleanup_btn = make_navbar_btn(
        doc,
        ICON_BROOM,
        "h-5 w-5",
        "Clean Up 2D Coordinates",
        "drawer-cleanup-btn",
    )?;
    cleanup_btn.set_attribute("data-tour", "cleanup")?;
    let recenter_btn = make_navbar_btn(
        doc,
        ICON_CROSSHAIR_SIMPLE,
        "h-5 w-5",
        "Center View",
        "recenter-button",
    )?;
    recenter_btn.set_attribute("data-tour", "recenter")?;
    let cleanup_wrap = wrap_inline_flex(doc, cleanup_btn.clone().into())?;
    let recenter_wrap = wrap_inline_flex(doc, recenter_btn.clone().into())?;
    center_group.append_child(&cleanup_wrap)?;
    center_group.append_child(&recenter_wrap)?;
    nav_inner.append_child(&center_group)?;

    // RIGHT: VerticalDivider + ZoomControl
    let right_group: HtmlElement = doc.create_element("div")?.dyn_into()?;
    right_group.set_class_name("flex items-center gap-1 self-stretch");
    if session.minimal {
        right_group.set_attribute("style", "display:none;")?;
    }
    let right_div = make_navbar_divider(doc)?;
    right_group.append_child(&right_div)?;

    let (zoom_wrap, zoom_slider, zoom_readout, zoom_input) = build_zoom_control(doc)?;
    let zoom_editing = Rc::new(Cell::new(false));
    right_group.append_child(&zoom_wrap)?;
    nav_inner.append_child(&right_group)?;

    Ok(NavbarDom {
        top_bar,
        nav_inner,
        left_group,
        settings_container,
        settings_btn,
        help_trigger_wrap,
        help_btn,
        open_wrap,
        open_btn,
        center_group,
        copy_wrap,
        copy_btn,
        copy_menu,
        copy_menu_items,
        paste_wrap,
        paste_btn,
        div_1,
        undo_redo_group,
        undo_btn,
        redo_btn,
        clear_wrap,
        clear_btn,
        div_2,
        cleanup_wrap,
        cleanup_btn,
        recenter_wrap,
        recenter_btn,
        right_group,
        right_div,
        zoom_wrap,
        zoom_slider,
        zoom_readout,
        zoom_input,
        zoom_editing,
    })
}

struct CopyDropdownDom {
    copy_wrap: Element,
    copy_btn: HtmlButtonElement,
    copy_menu: HtmlElement,
    copy_menu_items: Vec<CopyMenuRow>,
}

fn build_copy_dropdown(doc: &Document) -> Result<CopyDropdownDom, JsValue> {
    let copy_wrap = doc.create_element("div")?;
    copy_wrap.set_class_name("relative");
    let copy_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    copy_btn.set_type("button");
    copy_btn.set_title("Copy / Export (click for formats)");
    copy_btn.set_attribute("data-testid", "drawer-copy-btn")?;
    copy_btn.set_attribute("aria-label", "Copy / Export (click for formats)")?;
    copy_btn.set_attribute("aria-haspopup", "menu")?;
    copy_btn.set_attribute("aria-expanded", "false")?;
    copy_btn.set_class_name(&copy_dropdown_btn_classes(true));
    copy_btn.set_inner_html(&format!(
        "{}{}",
        render_svg_class(ICON_COPY, "h-5 w-5"),
        render_svg_class(ICON_CARET_DOWN, "h-3 w-3"),
    ));
    let copy_menu: HtmlElement = doc.create_element("div")?.dyn_into()?;
    copy_menu.set_attribute("data-testid", "drawer-copy-menu")?;
    copy_menu.set_attribute("aria-label", "Copy or save format")?;
    copy_menu.set_class_name(COPY_MENU_CLASS);
    copy_menu.set_attribute("style", "display: none; min-width: 152px;")?;
    let mut copy_menu_items: Vec<CopyMenuRow> = Vec::new();
    for (fmt_id, fmt_label) in [
        ("cdxml", "CDXML"),
        ("mol", "MOL"),
        ("sdf", "SDF"),
        ("smiles", "SMILES"),
        ("png", "PNG"),
        ("svg", "SVG"),
    ] {
        let row = doc.create_element("div")?;
        row.set_class_name("flex items-center gap-0.5 pr-1");

        let copy_item: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        copy_item.set_type("button");
        copy_item.set_attribute("role", "menuitem")?;
        copy_item.set_attribute("data-testid", &format!("drawer-copy-fmt-{fmt_id}"))?;
        copy_item.set_title(&format!("Copy {fmt_label} to clipboard"));
        copy_item.set_class_name(&format!("{COPY_MENU_ITEM_CLASS} flex-1"));
        let lbl_span = doc.create_element("span")?;
        lbl_span.set_text_content(Some(fmt_label));
        let chk_span = doc.create_element("span")?;
        chk_span.set_class_name("text-emerald-500 text-[10px]");
        chk_span.set_attribute("style", "display: none;")?;
        chk_span.set_text_content(Some("✓"));
        copy_item.append_child(&lbl_span)?;
        copy_item.append_child(&chk_span)?;

        let save_item: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        save_item.set_type("button");
        save_item.set_attribute("role", "menuitem")?;
        save_item.set_attribute("data-testid", &format!("drawer-save-fmt-{fmt_id}"))?;
        save_item.set_title(&format!("Save {fmt_label} file"));
        save_item.set_attribute("aria-label", &format!("Save {fmt_label} file"))?;
        save_item.set_class_name(
            "p-1 rounded text-muted-foreground hover:text-foreground hover:bg-[var(--hover)] transition-colors inline-flex items-center justify-center",
        );
        let save_icon = doc.create_element("span")?;
        save_icon.set_inner_html(&render_svg_class(ICON_FLOPPY_DISK, "h-3.5 w-3.5"));
        let save_chk = doc.create_element("span")?;
        save_chk.set_class_name("text-emerald-500 text-[10px]");
        save_chk.set_attribute("style", "display: none;")?;
        save_chk.set_text_content(Some("✓"));
        save_item.append_child(&save_icon)?;
        save_item.append_child(&save_chk)?;

        row.append_child(&copy_item)?;
        row.append_child(&save_item)?;
        copy_menu.append_child(&row)?;
        copy_menu_items.push(CopyMenuRow {
            fmt_id,
            copy_btn: copy_item,
            copy_check: chk_span,
            save_btn: save_item,
            save_check: save_chk,
        });
    }
    let copy_inner = wrap_inline_flex(doc, copy_btn.clone().into())?;
    copy_wrap.append_child(&copy_inner)?;
    copy_wrap.append_child(&copy_menu)?;
    Ok(CopyDropdownDom {
        copy_wrap,
        copy_btn,
        copy_menu,
        copy_menu_items,
    })
}

fn build_zoom_control(
    doc: &Document,
) -> Result<(Element, HtmlInputElement, Element, HtmlInputElement), JsValue> {
    let zoom_wrap = doc.create_element("div")?;
    zoom_wrap.set_class_name("flex items-center gap-2 mr-2");
    let zoom_label = doc.create_element("span")?;
    zoom_label.set_class_name("text-xs text-muted-foreground font-medium");
    zoom_label.set_text_content(Some("Zoom:"));
    let zoom_slider: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    zoom_slider.set_type("range");
    zoom_slider.set_min("10");
    zoom_slider.set_max("400");
    zoom_slider.set_step("1");
    zoom_slider.set_value("100");
    zoom_slider.set_title("Zoom level (10-400%, snap to 100%)");
    zoom_slider.set_attribute("data-testid", "zoom-slider")?;
    zoom_slider.set_attribute("aria-label", "Canvas zoom")?;
    zoom_slider.set_class_name(ZOOM_SLIDER_CLASS);
    zoom_slider.set_attribute("style", ZOOM_SLIDER_STYLE)?;
    let zoom_readout = doc.create_element("span")?;
    zoom_readout.set_attribute("data-testid", "zoom-readout")?;
    zoom_readout.set_attribute("title", "Click to enter custom zoom")?;
    zoom_readout.set_class_name("text-xs text-foreground font-mono w-12 text-right cursor-pointer hover:bg-[var(--hover)] rounded px-1 py-0.5 transition-colors");
    zoom_readout.set_text_content(Some("100%"));
    let zoom_input: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    zoom_input.set_type("text");
    zoom_input.set_attribute("data-testid", "zoom-input")?;
    zoom_input.set_attribute("title", "Enter zoom % (10-400)")?;
    zoom_input.set_attribute("aria-label", "Zoom percentage")?;
    zoom_input.set_class_name("text-xs text-foreground font-mono w-12 text-right bg-surface border border-accent rounded px-1 py-0.5 outline-none");
    zoom_input.set_attribute("style", "display: none;")?;
    zoom_wrap.append_child(&zoom_label)?;
    zoom_wrap.append_child(&zoom_slider)?;
    zoom_wrap.append_child(&zoom_readout)?;
    zoom_wrap.append_child(&zoom_input)?;
    Ok((zoom_wrap, zoom_slider, zoom_readout, zoom_input))
}

pub(super) fn build_workspace(doc: &Document, card: &Element) -> Result<WorkspaceDom, JsValue> {
    let workspace = doc.create_element("div")?;
    workspace.set_attribute(
        "style",
        "position:relative;flex:1;min-height:0;display:flex;flex-direction:row;overflow:hidden;",
    )?;
    card.append_child(&workspace)?;

    let center_col = doc.create_element("div")?;
    center_col.set_attribute(
        "style",
        "flex:1;min-width:0;display:flex;flex-direction:column;position:relative;",
    )?;
    workspace.append_child(&center_col)?;

    let toolbar_mount: HtmlElement = doc.create_element("div")?.dyn_into()?;
    center_col.append_child(&toolbar_mount)?;

    let stage_mount = doc.create_element("div")?;
    stage_mount.set_attribute("data-testid", "rust-canvas-stage")?;
    stage_mount.set_attribute("data-tour", "canvas")?;
    stage_mount.set_attribute(
        "style",
        "flex:1;min-height:0;position:relative;overflow:hidden;",
    )?;
    center_col.append_child(&stage_mount)?;

    let sidebar_toggle_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    sidebar_toggle_btn.set_type("button");
    sidebar_toggle_btn.set_title("Toggle sidebar");
    sidebar_toggle_btn.set_attribute("data-testid", "sidebar-toggle")?;
    sidebar_toggle_btn.set_attribute("aria-label", "Toggle items sidebar")?;
    sidebar_toggle_btn.set_class_name(SIDEBAR_TOGGLE_BTN_CLASS);
    sidebar_toggle_btn.set_inner_html(ICON_SIDEBAR_COLLAPSE);
    stage_mount.append_child(&sidebar_toggle_btn)?;

    let empty_crosshair_el: HtmlElement = doc.create_element("div")?.dyn_into()?;
    empty_crosshair_el.set_attribute("data-testid", "empty-canvas-crosshair")?;
    empty_crosshair_el.set_attribute(
        "style",
        "position:absolute;top:50%;left:50%;transform:translate(-50%, -50%);opacity:0.18;pointer-events:none;z-index:5;",
    )?;
    empty_crosshair_el.set_inner_html(EMPTY_CANVAS_CROSSHAIR_SVG);
    stage_mount.append_child(&empty_crosshair_el)?;

    let sidebar_resize_handle: HtmlElement = doc.create_element("div")?.dyn_into()?;
    sidebar_resize_handle.set_class_name(
        "w-6 h-full cursor-col-resize flex-shrink-0 flex items-center justify-center relative",
    );
    sidebar_resize_handle
        .set_attribute("style", "margin-left:-12px;margin-right:-12px;z-index:10;")?;
    let sidebar_resize_line = doc.create_element("div")?;
    sidebar_resize_line
        .set_class_name("w-1 h-full hover:bg-accent/50 active:bg-accent transition-colors");
    sidebar_resize_line.set_attribute("style", "border-left:1px solid var(--frame-border);")?;
    sidebar_resize_handle.append_child(&sidebar_resize_line)?;
    workspace.append_child(&sidebar_resize_handle)?;

    let sidebar_mount = doc.create_element("div")?;
    sidebar_mount.set_attribute(
        "style",
        "display:flex;flex-direction:column;flex-shrink:0;width:255px;min-width:110px;box-sizing:border-box;background:var(--elevated);overflow:hidden;",
    )?;
    let sidebar_top_mount: HtmlElement = doc.create_element("div")?.dyn_into()?;
    sidebar_top_mount.set_attribute(
        "style",
        "flex:1;min-height:0;display:flex;flex-direction:column;overflow:hidden;",
    )?;
    let sidebar_split_handle: HtmlElement = doc.create_element("div")?.dyn_into()?;
    sidebar_split_handle.set_attribute("data-testid", "drawer-sidebar-split-handle")?;
    sidebar_split_handle.set_class_name(SIDEBAR_SPLIT_HANDLE_CLASS);
    sidebar_split_handle.set_attribute(
        "style",
        "display:none;cursor:row-resize;margin-top:-8px;margin-bottom:-8px;",
    )?;
    let split_line = doc.create_element("div")?;
    split_line.set_class_name("w-full h-px");
    split_line.set_attribute("style", "background:var(--frame-border);")?;
    sidebar_split_handle.append_child(&split_line)?;

    let sidebar_bottom_mount = doc.create_element("div")?;
    sidebar_bottom_mount.set_attribute("data-testid", "drawer-sidebar-bottom-slot")?;
    sidebar_bottom_mount.set_attribute(
        "style",
        "display:none;flex-direction:column;flex-shrink:0;min-height:60px;overflow:hidden;background:var(--surface);",
    )?;
    sidebar_mount.append_child(&sidebar_top_mount)?;
    sidebar_mount.append_child(&sidebar_split_handle)?;
    sidebar_mount.append_child(&sidebar_bottom_mount)?;
    workspace.append_child(&sidebar_mount)?;

    let reagent_overlay_mount = doc.create_element("div")?;
    reagent_overlay_mount.set_attribute("data-testid", "drawer-reagent-overlay-slot")?;
    reagent_overlay_mount.set_attribute(
        "style",
        "display:none;position:absolute;inset:0;z-index:50;background:var(--elevated);flex-direction:row;overflow:hidden;box-sizing:border-box;",
    )?;
    workspace.append_child(&reagent_overlay_mount)?;

    let notebook_toolbar_mount = doc.create_element("div")?;
    notebook_toolbar_mount.set_attribute("data-testid", "drawer-notebook-toolbar-slot")?;
    notebook_toolbar_mount.set_attribute("style", "flex-shrink:0;display:none;")?;
    card.append_child(&notebook_toolbar_mount)?;

    Ok(WorkspaceDom {
        toolbar_mount,
        stage_mount,
        sidebar_toggle_btn,
        empty_crosshair_el,
        sidebar_resize_handle,
        sidebar_mount,
        sidebar_top_mount,
        sidebar_split_handle,
        sidebar_bottom_mount,
        reagent_overlay_mount,
        notebook_toolbar_mount,
        sidebar_split_ratio: Rc::new(Cell::new(0.50_f64)),
    })
}

pub(super) fn wire_sidebar_split_listeners(
    doc: &Document,
    ws: &WorkspaceDom,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    for ev_name in ["pointerdown", "mousedown", "wheel"] {
        listeners.push(Listener::attach(
            &ws.reagent_overlay_mount,
            ev_name,
            |e: Event| {
                e.stop_propagation();
                Ok(())
            },
        )?);
    }
    let split_dragging = Rc::new(Cell::new(false));
    listeners.push(Listener::attach(
        ws.sidebar_split_handle.as_ref(),
        "mousedown",
        {
            let drag = Rc::clone(&split_dragging);
            let doc_c = doc.clone();
            move |e: Event| {
                e.prevent_default();
                drag.set(true);
                if let Some(body) = doc_c.body() {
                    let _ = body.style().set_property("cursor", "row-resize");
                    let _ = body.style().set_property("user-select", "none");
                }
                Ok(())
            }
        },
    )?);
    listeners.push(Listener::attach(doc.as_ref(), "mousemove", {
        let drag = Rc::clone(&split_dragging);
        let ratio_cell = Rc::clone(&ws.sidebar_split_ratio);
        let side_el = ws.sidebar_mount.clone();
        let top_el = ws.sidebar_top_mount.clone();
        let bot_el: HtmlElement = ws.sidebar_bottom_mount.clone().dyn_into()?;
        move |e: Event| {
            if !drag.get() {
                return Ok(());
            }
            let Some(me) = e.dyn_ref::<MouseEvent>() else {
                return Ok(());
            };
            let rect = side_el.get_bounding_client_rect();
            if rect.height() > 1.0 {
                let ratio = ((me.client_y() as f64 - rect.top()) / rect.height()).clamp(0.15, 0.85);
                ratio_cell.set(ratio);
                let _ = top_el
                    .style()
                    .set_property("height", &format!("{:.4}%", ratio * 100.0));
                let _ = bot_el
                    .style()
                    .set_property("height", &format!("{:.4}%", (1.0 - ratio) * 100.0));
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(doc.as_ref(), "mouseup", {
        let drag = Rc::clone(&split_dragging);
        let doc_c = doc.clone();
        move |_: Event| {
            if drag.get() {
                drag.set(false);
                if let Some(body) = doc_c.body() {
                    let _ = body.style().remove_property("cursor");
                    let _ = body.style().remove_property("user-select");
                }
            }
            Ok(())
        }
    })?);
    Ok(())
}

pub(super) fn attach_sidebar_resizer(
    target_el: Element,
    sidebar_width: &Rc<Cell<u32>>,
    project_list: &Rc<RefCell<ProjectTableList>>,
    sidebar_mount: &Element,
    win: &Window,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    let sw = Rc::clone(sidebar_width);
    let plist = Rc::clone(project_list);
    let side_el = sidebar_mount.clone();
    let win_c = win.clone();
    listeners.push(Listener::attach(
        &target_el.into(),
        "mousedown",
        move |e: Event| {
            let Ok(me) = e.dyn_into::<MouseEvent>() else {
                return Ok(());
            };
            me.prevent_default();
            let start_x = me.client_x();
            let start_w = sw.get() as i32;
            let sw2 = Rc::clone(&sw);
            let plist2 = Rc::clone(&plist);
            let side_el_mm = side_el.clone();
            let mm = Rc::new(RefCell::new(None::<Closure<dyn FnMut(Event)>>));
            let mu = Rc::new(RefCell::new(None::<Closure<dyn FnMut(Event)>>));

            let win_mm = win_c.clone();
            let mm_c = Closure::wrap(Box::new(move |ev: Event| {
                if let Some(m) = ev.dyn_ref::<MouseEvent>() {
                    let next_w = (start_w + (start_x - m.client_x())).clamp(160, 420) as u32;
                    sw2.set(next_w);
                    plist2.borrow().set_width(next_w);
                    if let Ok(html_side) = side_el_mm.clone().dyn_into::<HtmlElement>() {
                        let _ = html_side
                            .style()
                            .set_property("width", &format!("{next_w}px"));
                    }
                }
            }) as Box<dyn FnMut(Event)>);
            let _ =
                win_mm.add_event_listener_with_callback("mousemove", mm_c.as_ref().unchecked_ref());
            *mm.borrow_mut() = Some(mm_c);

            let win_mu = win_c.clone();
            let win_mu_inner = win_mu.clone();
            let mm_holder = Rc::clone(&mm);
            let mu_holder = Rc::clone(&mu);
            let mu_c = Closure::wrap(Box::new(move |_: Event| {
                if let Some(c) = mm_holder.borrow_mut().take() {
                    let _ = win_mu_inner.remove_event_listener_with_callback(
                        "mousemove",
                        c.as_ref().unchecked_ref(),
                    );
                }
                if let Some(c) = mu_holder.borrow_mut().take() {
                    let _ = win_mu_inner
                        .remove_event_listener_with_callback("mouseup", c.as_ref().unchecked_ref());
                }
            }) as Box<dyn FnMut(Event)>);
            let _ =
                win_mu.add_event_listener_with_callback("mouseup", mu_c.as_ref().unchecked_ref());
            *mu.borrow_mut() = Some(mu_c);
            Ok(())
        },
    )?);
    Ok(())
}

pub(super) fn wire_navbar_and_zoom_listeners(
    win: &Window,
    nav: &NavbarDom,
    ws: &WorkspaceDom,
    import_dom: &ImportDialogDom,
    actions: &DomActions,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    for (btn, cb) in [
        (&nav.undo_btn, Rc::clone(&actions.on_undo)),
        (&nav.redo_btn, Rc::clone(&actions.on_redo)),
        (&nav.clear_btn, Rc::clone(&actions.on_clear)),
        (&nav.recenter_btn, Rc::clone(&actions.on_recenter)),
        (&nav.cleanup_btn, Rc::clone(&actions.on_cleanup_2d)),
    ] {
        listeners.push(Listener::attach(btn.as_ref(), "click", move |_: Event| {
            cb();
            Ok(())
        })?);
    }
    listeners.push(Listener::attach(
        ws.sidebar_toggle_btn.as_ref(),
        "click",
        {
            let cb = Rc::clone(&actions.on_toggle_sidebar);
            move |_: Event| {
                cb();
                Ok(())
            }
        },
    )?);

    wire_zoom_listeners(nav, &actions.on_zoom_slider, listeners)?;
    wire_paste_button(
        win,
        &nav.paste_btn,
        import_dom,
        &actions.on_paste_text,
        listeners,
    )?;
    wire_copy_menu(
        win,
        nav,
        &actions.on_export,
        &actions.on_toggle_settings,
        &actions.on_toggle_help,
        listeners,
    )?;
    Ok(())
}

pub(super) fn wire_doc_click_dismiss(
    doc: &Document,
    nav: &NavbarDom,
    settings_panel: &HtmlElement,
    actions: &DomActions,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    listeners.push(Listener::attach(doc.as_ref(), "click", {
        let menu = nav.copy_menu.clone();
        let trigger = nav.copy_btn.clone();
        let spanel = settings_panel.clone();
        let sbtn = nav.settings_btn.clone();
        let on_set = Rc::clone(&actions.on_toggle_settings);
        move |e: Event| {
            let _ = menu.style().set_property("display", "none");
            let _ = trigger.set_attribute("aria-expanded", "false");
            if is_el_displayed(&spanel) {
                let inside = e
                    .target()
                    .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
                    .is_some_and(|node| spanel.contains(Some(&node)) || sbtn.contains(Some(&node)));
                if !inside {
                    on_set(Some(false));
                }
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::capture(doc.as_ref(), "click", {
        let doc_c = doc.clone();
        let menu = nav.copy_menu.clone();
        let cbtn = nav.copy_btn.clone();
        let spanel = settings_panel.clone();
        let sbtn = nav.settings_btn.clone();
        let hbtn = nav.help_btn.clone();
        let on_set = Rc::clone(&actions.on_toggle_settings);
        let on_help = Rc::clone(&actions.on_toggle_help);
        move |e: Event| {
            let Some(node) = e.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok()) else {
                return Ok(());
            };
            let shapes_trigger = doc_c
                .query_selector("[data-testid=\"visual-shapes-btn\"]")
                .ok()
                .flatten();
            let shapes_menu = doc_c
                .query_selector("[data-testid=\"visual-shapes-menu\"]")
                .ok()
                .flatten()
                .and_then(|el| el.dyn_into::<HtmlElement>().ok());
            if shapes_trigger
                .as_ref()
                .is_some_and(|t| t.contains(Some(&node)))
            {
                let _ = menu.style().set_property("display", "none");
                let _ = cbtn.set_attribute("aria-expanded", "false");
                if is_el_displayed(&spanel) {
                    on_set(Some(false));
                }
                on_help(Some(false));
            } else if cbtn.contains(Some(&node))
                || sbtn.contains(Some(&node))
                || hbtn.contains(Some(&node))
            {
                if let Some(sm) = shapes_menu {
                    let _ = sm.style().set_property("display", "none");
                }
                if let Some(st) = shapes_trigger {
                    let _ = st.set_attribute("aria-expanded", "false");
                }
            }
            Ok(())
        }
    })?);
    Ok(())
}

fn wire_zoom_listeners(
    nav: &NavbarDom,
    on_zoom_slider: &Rc<dyn Fn(f64)>,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    listeners.push(Listener::attach(nav.zoom_slider.as_ref(), "input", {
        let slider = nav.zoom_slider.clone();
        let cb = Rc::clone(on_zoom_slider);
        move |_: Event| {
            if let Ok(pct) = slider.value().parse::<f64>() {
                if (95.0..=105.0).contains(&pct) {
                    slider.set_value("100");
                    cb(1.0);
                } else {
                    cb((pct / 100.0).clamp(0.10, 4.0));
                }
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(nav.zoom_readout.as_ref(), "click", {
        let readout = nav.zoom_readout.clone();
        let zinput = nav.zoom_input.clone();
        let editing = Rc::clone(&nav.zoom_editing);
        move |e: Event| {
            e.stop_propagation();
            editing.set(true);
            let cur = readout
                .text_content()
                .unwrap_or_else(|| "100%".to_owned())
                .trim_end_matches('%')
                .to_owned();
            zinput.set_value(&cur);
            if let Ok(r_el) = readout.clone().dyn_into::<HtmlElement>() {
                let _ = r_el.style().set_property("display", "none");
            }
            let _ = zinput.style().remove_property("display");
            let _ = zinput.focus();
            zinput.select();
            Ok(())
        }
    })?);
    let commit_zoom_input = {
        let readout = nav.zoom_readout.clone();
        let zinput = nav.zoom_input.clone();
        let editing = Rc::clone(&nav.zoom_editing);
        let cb = Rc::clone(on_zoom_slider);
        Rc::new(move || {
            if !editing.get() {
                return;
            }
            editing.set(false);
            let raw = zinput.value();
            let parsed = raw.trim().trim_end_matches('%').parse::<f64>().ok();
            let _ = zinput.style().set_property("display", "none");
            if let Ok(r_el) = readout.clone().dyn_into::<HtmlElement>() {
                let _ = r_el.style().remove_property("display");
            }
            if let Some(val) = parsed.filter(|v| v.is_finite()) {
                cb(val.clamp(10.0, 400.0) / 100.0);
            }
        })
    };
    listeners.push(Listener::attach(nav.zoom_input.as_ref(), "keydown", {
        let commit = Rc::clone(&commit_zoom_input);
        let readout = nav.zoom_readout.clone();
        let zinput = nav.zoom_input.clone();
        let editing = Rc::clone(&nav.zoom_editing);
        move |e: Event| {
            if let Some(ke) = e.dyn_ref::<KeyboardEvent>() {
                match ke.key().as_str() {
                    "Enter" => {
                        ke.prevent_default();
                        ke.stop_propagation();
                        commit();
                    }
                    "Escape" => {
                        ke.prevent_default();
                        ke.stop_propagation();
                        editing.set(false);
                        let _ = zinput.style().set_property("display", "none");
                        if let Ok(r_el) = readout.clone().dyn_into::<HtmlElement>() {
                            let _ = r_el.style().remove_property("display");
                        }
                    }
                    _ => {}
                }
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(nav.zoom_input.as_ref(), "blur", {
        let commit = Rc::clone(&commit_zoom_input);
        move |_: Event| {
            commit();
            Ok(())
        }
    })?);
    Ok(())
}

fn wire_paste_button(
    win: &Window,
    paste_btn: &HtmlButtonElement,
    import_dom: &ImportDialogDom,
    on_paste_text: &PasteTextCb,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    listeners.push(Listener::attach(paste_btn.as_ref(), "click", {
        let win_c = win.clone();
        let cb = Rc::clone(on_paste_text);
        let dlg = import_dom.import_dialog.clone();
        let err = import_dom.import_error.clone();
        let ta = import_dom.import_textarea.clone();
        move |_: Event| {
            trigger_clipboard_paste(&win_c, &cb, &dlg, &err, &ta);
            Ok(())
        }
    })?);
    Ok(())
}

fn trigger_clipboard_paste(
    win: &Window,
    cb: &PasteTextCb,
    dlg: &HtmlElement,
    err: &Element,
    ta: &HtmlTextAreaElement,
) {
    let try_internal_or_open_dialog =
        |paste_cb: &PasteTextCb,
         dlg_el: &HtmlElement,
         err_el: &Element,
         ta_el: &HtmlTextAreaElement,
         prefill: Option<&str>| {
            if paste_cb(None).is_ok() {
                return;
            }
            if let Some(text) = prefill.filter(|s| !s.is_empty()) {
                ta_el.set_value(text);
            }
            set_import_error_state(err_el, None);
            let _ = dlg_el.style().set_property("display", "flex");
            let _ = ta_el.focus();
        };
    let clip = win.navigator().clipboard();
    let Ok(read_fn_val) = Reflect::get(clip.as_ref(), &JsValue::from_str("readText")) else {
        try_internal_or_open_dialog(cb, dlg, err, ta, None);
        return;
    };
    let Ok(read_fn) = read_fn_val.dyn_into::<Function>() else {
        try_internal_or_open_dialog(cb, dlg, err, ta, None);
        return;
    };
    let Ok(promise) = read_fn
        .call0(clip.as_ref())
        .and_then(JsCast::dyn_into::<Promise>)
    else {
        try_internal_or_open_dialog(cb, dlg, err, ta, None);
        return;
    };
    let cb_ok = Rc::clone(cb);
    let dlg_ok = dlg.clone();
    let err_ok = err.clone();
    let ta_ok = ta.clone();
    let on_ok = Closure::once(move |v: JsValue| {
        let txt = v.as_string().unwrap_or_default();
        let arg = (!txt.trim().is_empty()).then_some(txt.as_str());
        if cb_ok(arg).is_ok() {
            return;
        }
        if arg.is_some() && cb_ok(None).is_ok() {
            return;
        }
        if !txt.is_empty() {
            ta_ok.set_value(&txt);
        }
        set_import_error_state(&err_ok, None);
        let _ = dlg_ok.style().set_property("display", "flex");
        let _ = ta_ok.focus();
    });
    let cb_err = Rc::clone(cb);
    let dlg_err = dlg.clone();
    let err_err = err.clone();
    let ta_err = ta.clone();
    let on_err = Closure::once(move |_e: JsValue| {
        if cb_err(None).is_ok() {
            return;
        }
        set_import_error_state(&err_err, None);
        let _ = dlg_err.style().set_property("display", "flex");
        let _ = ta_err.focus();
    });
    let _ = promise.then2(&on_ok, &on_err);
    on_ok.forget();
    on_err.forget();
}

fn flash_checkmark(win: &Window, chk: &Element) {
    if let Ok(chk_html) = chk.clone().dyn_into::<HtmlElement>() {
        let _ = chk_html.style().set_property("display", "inline");
        let chk_hide = chk_html;
        let hide_cb = Closure::once(move || {
            let _ = chk_hide.style().set_property("display", "none");
        });
        let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
            hide_cb.as_ref().unchecked_ref(),
            1500,
        );
        hide_cb.forget();
    }
}

fn wire_copy_menu(
    win: &Window,
    nav: &NavbarDom,
    on_export: &ExportCb,
    on_toggle_settings: &Rc<dyn Fn(Option<bool>)>,
    on_toggle_help: &Rc<dyn Fn(Option<bool>)>,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    listeners.push(Listener::attach(nav.copy_btn.as_ref(), "click", {
        let menu = nav.copy_menu.clone();
        let btn = nav.copy_btn.clone();
        let close_set = Rc::clone(on_toggle_settings);
        let close_help = Rc::clone(on_toggle_help);
        move |e: Event| {
            e.stop_propagation();
            if btn.disabled() {
                return Ok(());
            }
            let next_open = !is_el_displayed(&menu);
            if next_open {
                close_set(Some(false));
                close_help(Some(false));
            }
            let _ = menu
                .style()
                .set_property("display", if next_open { "block" } else { "none" });
            let _ = btn.set_attribute("aria-expanded", if next_open { "true" } else { "false" });
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(
        nav.copy_menu.as_ref(),
        "click",
        |e: Event| {
            e.stop_propagation();
            Ok(())
        },
    )?);
    for row in &nav.copy_menu_items {
        let fmt_id = row.fmt_id;
        for (btn, chk, act) in [
            (&row.copy_btn, &row.copy_check, "copy"),
            (&row.save_btn, &row.save_check, "save"),
        ] {
            let win_c = win.clone();
            let chk_c = chk.clone();
            let cb = Rc::clone(on_export);
            listeners.push(Listener::attach(btn.as_ref(), "click", move |e: Event| {
                e.stop_propagation();
                if cb(None, fmt_id, act) {
                    flash_checkmark(&win_c, &chk_c);
                }
                Ok(())
            })?);
        }
    }
    Ok(())
}

pub(super) fn wire_stage_drop_and_paste(
    doc: &Document,
    win: &Window,
    stage_mount: &Element,
    on_import_auto: &ImportAutoCb,
    on_paste_text: &PasteTextCb,
    on_copy_or_cut: &CopyOrCutCb,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    for (event_name, is_cut) in [("copy", false), ("cut", true)] {
        let doc_c = doc.clone();
        let cb = Rc::clone(on_copy_or_cut);
        listeners.push(Listener::attach(
            win.as_ref(),
            event_name,
            move |e: Event| {
                if is_editable_element(e.target().and_then(|t| t.dyn_into::<Element>().ok()))
                    || is_editable_element(doc_c.active_element())
                {
                    return Ok(());
                }
                if let Some(txt) = cb(is_cut) {
                    if let Some((ce, dt)) = e
                        .dyn_ref::<ClipboardEvent>()
                        .and_then(|ce| ce.clipboard_data().map(|dt| (ce, dt)))
                    {
                        let _ = dt.set_data("text/plain", &txt);
                        ce.prevent_default();
                    }
                }
                Ok(())
            },
        )?);
    }
    listeners.push(Listener::attach(win.as_ref(), "paste", {
        let doc_c = doc.clone();
        let win_c = win.clone();
        let imp_cb = Rc::clone(on_import_auto);
        let paste_cb = Rc::clone(on_paste_text);
        move |e: Event| {
            if is_editable_element(e.target().and_then(|t| t.dyn_into::<Element>().ok()))
                || is_editable_element(doc_c.active_element())
            {
                return Ok(());
            }
            if let Some((ce, dt)) = e
                .dyn_ref::<ClipboardEvent>()
                .and_then(|ce| ce.clipboard_data().map(|dt| (ce, dt)))
            {
                if let Some(file) = dt.files().and_then(|files| files.get(0)) {
                    ce.prevent_default();
                    let fname = file.name();
                    let reader = FileReader::new()?;
                    let r_clone = reader.clone();
                    let import_cb = Rc::clone(&imp_cb);
                    let doc_load = doc_c.clone();
                    let win_load = win_c.clone();
                    let on_load = Closure::once(move |_: Event| {
                        if let Some(text) = r_clone.result().ok().and_then(|res| res.as_string()) {
                            if let Ok(msg) = import_cb(&text, Some(&fname), false) {
                                show_toast(&doc_load, &win_load, &format!("Pasted {msg}"));
                            }
                        }
                    });
                    reader.set_onload(Some(on_load.as_ref().unchecked_ref()));
                    on_load.forget();
                    reader.read_as_text(&file)?;
                    return Ok(());
                }
                let raw_text = dt.get_data("text/plain").unwrap_or_default();
                let arg = (!raw_text.trim().is_empty()).then_some(raw_text.as_str());
                if paste_cb(arg).is_ok() || (arg.is_some() && paste_cb(None).is_ok()) {
                    ce.prevent_default();
                }
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(
        stage_mount.as_ref(),
        "dragover",
        |e: Event| {
            e.prevent_default();
            Ok(())
        },
    )?);
    listeners.push(Listener::attach(stage_mount.as_ref(), "drop", {
        let cb = Rc::clone(on_import_auto);
        let doc_c = doc.clone();
        let win_c = win.clone();
        move |e: Event| {
            e.prevent_default();
            if let Some(file) = e
                .dyn_ref::<DragEvent>()
                .and_then(|de| de.data_transfer())
                .and_then(|dt| dt.files())
                .and_then(|files| files.get(0))
            {
                let fname = file.name();
                let reader = FileReader::new()?;
                let r_clone = reader.clone();
                let import_cb = Rc::clone(&cb);
                let doc_load = doc_c.clone();
                let win_load = win_c.clone();
                let on_load = Closure::once(move |_: Event| {
                    if let Some(text) = r_clone.result().ok().and_then(|res| res.as_string()) {
                        if let Ok(msg) = import_cb(&text, Some(&fname), false) {
                            show_toast(&doc_load, &win_load, &format!("Imported {msg}"));
                        }
                    }
                });
                reader.set_onload(Some(on_load.as_ref().unchecked_ref()));
                on_load.forget();
                reader.read_as_text(&file)?;
            }
            Ok(())
        }
    })?);
    Ok(())
}

fn is_editable_element(el_opt: Option<Element>) -> bool {
    el_opt
        .and_then(|el| el.dyn_into::<HtmlElement>().ok())
        .is_some_and(|h| {
            matches!(h.tag_name().as_str(), "INPUT" | "TEXTAREA") || h.is_content_editable()
        })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn wire_window_keyboard(
    win: &Window,
    import_dialog: &HtmlElement,
    nav: &NavbarDom,
    settings_panel: &HtmlElement,
    help_modal: &HtmlElement,
    text_panel: &HtmlElement,
    actions: &DomActions,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    listeners.push(Listener::attach(win.as_ref(), "keydown", {
        let cb = Rc::clone(&actions.on_key_down);
        let dlg = import_dialog.clone();
        let cmenu = nav.copy_menu.clone();
        let cbtn = nav.copy_btn.clone();
        let spanel = settings_panel.clone();
        let on_set = Rc::clone(&actions.on_toggle_settings);
        let hmodal = help_modal.clone();
        let on_help = Rc::clone(&actions.on_toggle_help);
        let tpanel = text_panel.clone();
        let on_text = Rc::clone(&actions.on_toggle_text_panel);
        move |e: Event| {
            if let Some(ke) = e.dyn_ref::<KeyboardEvent>() {
                if ke.key() == "Escape"
                    && dismiss_escape_popover(
                        &cmenu, &cbtn, &dlg, &spanel, &on_set, &hmodal, &on_help, &tpanel, &on_text,
                    )
                {
                    ke.prevent_default();
                    return Ok(());
                }
                cb(ke);
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(win.as_ref(), "keyup", {
        let cb = Rc::clone(&actions.on_key_up);
        move |e: Event| {
            if let Some(ke) = e.dyn_ref::<KeyboardEvent>() {
                cb(ke);
            }
            Ok(())
        }
    })?);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn dismiss_escape_popover(
    cmenu: &HtmlElement,
    cbtn: &HtmlButtonElement,
    dlg: &HtmlElement,
    spanel: &HtmlElement,
    on_set: &Rc<dyn Fn(Option<bool>)>,
    hmodal: &HtmlElement,
    on_help: &Rc<dyn Fn(Option<bool>)>,
    tpanel: &HtmlElement,
    on_text: &Rc<dyn Fn(Option<bool>)>,
) -> bool {
    if is_el_displayed(cmenu) {
        let _ = cmenu.style().set_property("display", "none");
        let _ = cbtn.set_attribute("aria-expanded", "false");
        return true;
    }
    if is_el_displayed(dlg) {
        let _ = dlg.style().set_property("display", "none");
        return true;
    }
    if is_el_displayed(spanel) {
        on_set(Some(false));
        return true;
    }
    if is_el_displayed(hmodal) {
        on_help(Some(false));
        return true;
    }
    if is_el_displayed(tpanel) {
        on_text(Some(false));
        return true;
    }
    false
}

pub(super) struct NavbarOverflowHandles {
    pub nav_overflow: Rc<RefCell<NavbarOverflow>>,
    pub nav_overflow_btn: HtmlButtonElement,
    pub nav_observer: ResizeObserver,
    pub nav_resize_cb: Closure<dyn FnMut(Array)>,
}

pub(super) fn build_and_wire_navbar_overflow(
    doc: &Document,
    win: &Window,
    session: &DrawerSession,
    nav: &NavbarDom,
    listeners: &mut Vec<Listener>,
) -> Result<NavbarOverflowHandles, JsValue> {
    let nav_overflow_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    nav_overflow_btn.set_type("button");
    nav_overflow_btn.set_title("More toolbar controls");
    nav_overflow_btn.set_attribute("data-testid", "drawer-navbar-overflow-btn")?;
    nav_overflow_btn.set_attribute("aria-label", "More toolbar controls")?;
    nav_overflow_btn.set_attribute("aria-haspopup", "menu")?;
    nav_overflow_btn.set_attribute("aria-expanded", "false")?;
    nav_overflow_btn.set_class_name(&format!("{} shrink-0", navbar_icon_btn_classes()));
    nav_overflow_btn.set_inner_html(NAVBAR_DOTS_SVG);

    let nav_overflow_panel: HtmlElement = doc.create_element("div")?.dyn_into()?;
    nav_overflow_panel.set_attribute("role", "menu")?;
    nav_overflow_panel.set_attribute("aria-label", "More toolbar controls")?;
    nav_overflow_panel.set_attribute("data-testid", "drawer-navbar-overflow-menu")?;
    nav_overflow_panel.set_class_name("fixed z-[9999] bg-elevated rounded-md shadow-lg");
    nav_overflow_panel.set_attribute(
        "style",
        "position:fixed;z-index:9999;padding:6px;border:1px solid var(--frame-border);background-color:var(--elevated);color:var(--foreground,var(--text-primary));overflow:visible;display:flex;flex-direction:column;gap:6px;",
    )?;
    let nav_overflow_actions: HtmlElement = doc.create_element("div")?.dyn_into()?;
    nav_overflow_actions.set_attribute("style", "display:none;align-items:center;gap:4px;")?;
    let nav_overflow_zoom: HtmlElement = doc.create_element("div")?.dyn_into()?;
    nav_overflow_zoom.set_attribute("style", "display:none;")?;
    nav_overflow_panel.append_child(&nav_overflow_actions)?;
    nav_overflow_panel.append_child(&nav_overflow_zoom)?;

    let nav_overflow = Rc::new(RefCell::new(NavbarOverflow {
        doc: doc.clone(),
        win: win.clone(),
        top_bar: nav.top_bar.clone(),
        nav_inner: nav.nav_inner.clone(),
        left_group: nav.left_group.clone(),
        settings_container: nav.settings_container.clone(),
        help_trigger_wrap: nav.help_trigger_wrap.clone(),
        open_wrap: nav.open_wrap.clone(),
        center_group: nav.center_group.clone(),
        copy_wrap: nav.copy_wrap.clone(),
        paste_wrap: nav.paste_wrap.clone(),
        div_1: nav.div_1.clone(),
        undo_redo_group: nav.undo_redo_group.clone(),
        clear_wrap: nav.clear_wrap.clone(),
        div_2: nav.div_2.clone(),
        cleanup_wrap: nav.cleanup_wrap.clone(),
        recenter_wrap: nav.recenter_wrap.clone(),
        right_group: nav.right_group.clone(),
        right_div: nav.right_div.clone(),
        copy_menu: nav.copy_menu.clone(),
        copy_btn: nav.copy_btn.clone(),
        overflow_btn: nav_overflow_btn.clone(),
        overflow_panel: nav_overflow_panel.clone(),
        overflow_actions: nav_overflow_actions,
        overflow_zoom: nav_overflow_zoom,
        level: 0,
        minimal: session.minimal,
        table_expanded: false,
        open: false,
        dark: session.theme_registry.active().is_dark,
    }));

    wire_overflow_listeners(
        doc,
        &nav_overflow,
        &nav_overflow_btn,
        &nav_overflow_panel,
        &nav.zoom_wrap,
        &nav.copy_wrap,
        listeners,
    )?;

    let nav_resize_cb = Closure::wrap(Box::new({
        let nov = Rc::clone(&nav_overflow);
        move |_entries: Array| {
            if let Ok(mut st) = nov.try_borrow_mut() {
                let _ = st.reflow();
            }
        }
    }) as Box<dyn FnMut(Array)>);
    let nav_observer = ResizeObserver::new(nav_resize_cb.as_ref().unchecked_ref())?;
    nav_observer.observe(&nav.top_bar);
    nav_overflow.borrow_mut().reflow()?;

    Ok(NavbarOverflowHandles {
        nav_overflow,
        nav_overflow_btn,
        nav_observer,
        nav_resize_cb,
    })
}

fn wire_overflow_listeners(
    doc: &Document,
    nav_overflow: &Rc<RefCell<NavbarOverflow>>,
    nav_overflow_btn: &HtmlButtonElement,
    nav_overflow_panel: &HtmlElement,
    zoom_wrap: &Element,
    copy_wrap: &Element,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    listeners.push(Listener::attach(nav_overflow_btn.as_ref(), "click", {
        let nov = Rc::clone(nav_overflow);
        move |e: Event| {
            e.stop_propagation();
            let mut st = nov.borrow_mut();
            if st.open {
                st.close_menu();
            } else {
                let _ = st.open_menu();
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(nav_overflow_panel.as_ref(), "click", {
        let nov = Rc::clone(nav_overflow);
        let zwrap = zoom_wrap.clone();
        let cwrap = copy_wrap.clone();
        move |e: Event| {
            let keep_open = e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
                .is_some_and(|node| zwrap.contains(Some(&node)) || cwrap.contains(Some(&node)));
            if keep_open {
                e.stop_propagation();
                return Ok(());
            }
            if let Ok(mut st) = nov.try_borrow_mut() {
                st.close_menu();
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::capture(doc.as_ref(), "pointerdown", {
        let nov = Rc::clone(nav_overflow);
        let obtn: Element = nav_overflow_btn.clone().into();
        let opanel: Element = nav_overflow_panel.clone().into();
        move |e: Event| {
            let inside = e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
                .is_some_and(|node| obtn.contains(Some(&node)) || opanel.contains(Some(&node)));
            if !inside {
                if let Ok(mut st) = nov.try_borrow_mut() {
                    if st.open {
                        st.close_menu();
                    }
                }
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::capture(doc.as_ref(), "keydown", {
        let nov = Rc::clone(nav_overflow);
        move |e: Event| {
            if let Some(ke) = e.dyn_ref::<KeyboardEvent>() {
                if ke.key() == "Escape" {
                    if let Ok(mut st) = nov.try_borrow_mut() {
                        if st.open {
                            st.close_menu();
                            drop(st);
                            ke.prevent_default();
                            ke.stop_propagation();
                            ke.stop_immediate_propagation();
                        }
                    }
                }
            }
            Ok(())
        }
    })?);
    Ok(())
}

impl DomShell {
    pub fn sidebar_bottom_slot(&self) -> Element {
        self.sidebar_bottom_mount.clone()
    }

    pub fn reagent_overlay_slot(&self) -> Element {
        self.reagent_overlay_mount.clone()
    }

    pub fn notebook_toolbar_slot(&self) -> Element {
        self.notebook_toolbar_mount.clone()
    }

    pub fn stage_element(&self) -> Element {
        self.stage_mount.clone()
    }

    pub(super) fn apply_sidebar_split(&self) {
        let show = self.sidebar_bottom_visible.get();
        let expanded = self.table_expanded.get();
        let ratio = self.sidebar_split_ratio.get().clamp(0.15, 0.85);
        let top_pct = format!("{:.4}%", ratio * 100.0);
        let bot_pct = format!("{:.4}%", (1.0 - ratio) * 100.0);
        let _ = self
            .sidebar_split_handle
            .style()
            .set_property("display", if show && !expanded { "flex" } else { "none" });
        if show {
            let st_top = self.sidebar_top_mount.style();
            let _ = st_top.set_property("flex", "none");
            let _ = st_top.set_property("height", &top_pct);
            let _ = st_top.set_property("min-height", "60px");
            let _ = st_top.set_property("overflow", "hidden");
            if let Ok(sb_el) = self.sidebar_bottom_mount.clone().dyn_into::<HtmlElement>() {
                let st_bot = sb_el.style();
                let _ = st_bot.set_property("display", "flex");
                let _ = st_bot.set_property("flex", "none");
                let _ = st_bot.set_property("height", &bot_pct);
                let _ = st_bot.set_property("min-height", "60px");
                let _ = st_bot.set_property("overflow", "hidden");
            }
        } else {
            let st_top = self.sidebar_top_mount.style();
            let _ = st_top.set_property("flex", "1");
            let _ = st_top.set_property("height", "auto");
            let _ = st_top.set_property("min-height", "0");
            let _ = st_top.set_property("overflow", "hidden");
            if let Ok(sb_el) = self.sidebar_bottom_mount.clone().dyn_into::<HtmlElement>() {
                let st_bot = sb_el.style();
                let _ = st_bot.set_property("display", "none");
                let _ = st_bot.remove_property("height");
            }
        }
    }

    pub fn set_sidebar_bottom_visible(&self, show: bool) {
        self.sidebar_bottom_visible.set(show);
        self.apply_sidebar_split();
    }

    pub fn set_table_expanded(&self, expanded: bool) {
        self.table_expanded.set(expanded);
        for grp in [&self.center_group, &self.right_group] {
            let st = grp.style();
            if expanded {
                let _ = st.set_property("opacity", "0");
                let _ = st.set_property("pointer-events", "none");
            } else {
                let _ = st.remove_property("opacity");
                let _ = st.remove_property("pointer-events");
            }
        }
        let st_tb = self.toolbar_mount.style();
        if expanded {
            let _ = st_tb.set_property("display", "none");
        } else {
            let _ = st_tb.remove_property("display");
        }
        if let Ok(tog_el) = self.sidebar_toggle_btn.clone().dyn_into::<HtmlElement>() {
            let st_tog = tog_el.style();
            if self.minimal || expanded {
                let _ = st_tog.set_property("display", "none");
            } else {
                let _ = st_tog.remove_property("display");
            }
        }
        let show_handle = !self.minimal && !expanded && self.sidebar_open.get();
        let _ = self
            .sidebar_resize_handle
            .style()
            .set_property("display", if show_handle { "flex" } else { "none" });
        self.apply_sidebar_split();
        if let Ok(mut ov) = self.nav_overflow.try_borrow_mut() {
            ov.table_expanded = expanded;
            let _ = ov.reflow();
        }
    }

    pub fn stage_offset(&self) -> (f64, f64) {
        let rect = self.stage_mount.get_bounding_client_rect();
        (rect.left(), rect.top())
    }

    pub fn stage_dimensions(&self) -> (f64, f64, f64) {
        let rect = self.stage_mount.get_bounding_client_rect();
        (rect.width(), rect.height(), self.win.device_pixel_ratio())
    }

    pub fn resize(&mut self, width: f64, height: f64, dpr: f64) {
        self.viewport.resize(width, height, dpr);
    }

    pub fn set_transform(&mut self, tx: f64, ty: f64, scale: f64) {
        self.viewport.set_transform(tx, ty, scale);
    }

    pub fn export_png_data_url(&self) -> Option<String> {
        self.viewport
            .canvas()
            .to_data_url_with_type("image/png")
            .ok()
    }
}
