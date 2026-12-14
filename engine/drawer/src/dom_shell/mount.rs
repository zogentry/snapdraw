use super::chrome::{
    attach_sidebar_resizer, build_and_wire_navbar_overflow, build_navbar, build_workspace,
    wire_doc_click_dismiss, wire_navbar_and_zoom_listeners, wire_sidebar_split_listeners,
    wire_stage_drop_and_paste, wire_window_keyboard,
};
use super::help::{build_help_modal, build_tour_overlay, wire_help_and_tour_listeners};
use super::helpers::{apply_theme_to_document, doc_and_win, make_phosphor_em_icon};
use super::panels::{
    build_import_dialog, build_settings_panel, build_text_panel, wire_import_listeners,
    wire_settings_listeners, wire_text_panel_listeners,
};
use super::shape_tuning::{build_shape_tuning_bar, wire_shape_tuning_listeners};
use super::text_tuning::{build_text_tuning_bar, wire_text_tuning_listeners};
use super::{DomActions, DomShell};
use crate::session::DrawerSession;
use js_sys::{Array, Function};
use snapdraw_core::elements::{cpk_color, ELEMENTS};
use snapdraw_ui_primitives::ui::icons::{
    ICON_ARROW_CLOCKWISE, ICON_FLIP_HORIZONTAL, ICON_FLIP_VERTICAL, ICON_TRASH,
};
use snapdraw_web_ui::canvas_viewport::CanvasViewport;
use snapdraw_web_ui::chemistry_toolbar::{AtomColor, ChemistryToolbar, ChooseTool, ToolbarAction};
use snapdraw_web_ui::dom_listener::Listener;
use snapdraw_web_ui::drawing_tools::DrawingTools;
use snapdraw_web_ui::molecular_info::MolecularInfoPanel;
use snapdraw_web_ui::project_table::ProjectTableList;
use snapdraw_web_ui::transform_toolbar::{TransformAction, TransformHandler, TransformToolbar};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{
    Document, Element, Event, HtmlElement, MediaQueryList, MouseEvent, ResizeObserver, Window,
};

impl DomShell {
    pub fn mount(
        host: &Element,
        session: &DrawerSession,
        actions: DomActions,
    ) -> Result<Self, JsValue> {
        let (doc, win) = doc_and_win()?;
        apply_theme_to_document(&doc, session);

        let card = build_root_card(&doc, host, session)?;
        let nav = build_navbar(&doc, &card, session)?;
        let ws = build_workspace(&doc, &card)?;

        let mut listeners = Vec::new();
        wire_sidebar_split_listeners(&doc, &ws, &mut listeners)?;

        let viewport = mount_viewport(&ws.stage_mount, &win, session, &actions, &mut listeners)?;
        let (drawing_tools, toolbar) = mount_chemistry_toolbar(&ws.toolbar_mount, &actions)?;
        let tuning_bars_stack: HtmlElement = doc.create_element("div")?.dyn_into()?;
        tuning_bars_stack.set_attribute("data-testid", "tuning-bars-stack")?;
        tuning_bars_stack.set_attribute(
            "style",
            "display:none;position:absolute;top:100%;left:50%;transform:translateX(-50%);margin-top:6px;z-index:25;flex-direction:column;align-items:center;gap:4px;pointer-events:none;max-width:calc(100vw - 24px);",
        )?;
        ws.toolbar_mount.append_child(&tuning_bars_stack)?;
        let shape_tuning_dom = build_shape_tuning_bar(&doc, &tuning_bars_stack)?;
        let text_tuning_dom = build_text_tuning_bar(&doc, &tuning_bars_stack)?;
        let transform_toolbar = mount_transform_toolbar(&doc, &ws.stage_mount, &actions)?;
        let (molecular_info, molecular_info_ghs, molecular_info_ghs_tooltip) =
            mount_molecular_info(&doc, &ws.stage_mount)?;

        let sidebar_width = Rc::new(Cell::new(255u32));
        let project_list = mount_project_list(&ws.sidebar_top_mount, &sidebar_width, &actions)?;
        attach_sidebar_resizer(
            ws.sidebar_resize_handle.clone().into(),
            &sidebar_width,
            &project_list,
            &ws.sidebar_mount,
            &win,
            &mut listeners,
        )?;
        if let Ok(Some(resizer)) = ws
            .sidebar_mount
            .query_selector("[data-testid=\"project-table-resizer\"]")
        {
            attach_sidebar_resizer(
                resizer,
                &sidebar_width,
                &project_list,
                &ws.sidebar_mount,
                &win,
                &mut listeners,
            )?;
        }

        let (role_badges_overlay, stereo_labels_overlay) =
            mount_stage_accessibility_overlays(&doc, &ws.stage_mount)?;

        let import_dom = build_import_dialog(&doc, &card)?;
        let portal_body = doc
            .body()
            .ok_or_else(|| JsValue::from_str("Missing document body"))?;
        let help_dom = build_help_modal(&doc, &portal_body)?;
        let tour_dom = build_tour_overlay(&doc, &portal_body)?;
        let settings_dom = build_settings_panel(&doc, &portal_body, session)?;
        let text_dom = build_text_panel(&doc, &win, &card, session)?;

        wire_navbar_and_zoom_listeners(&win, &nav, &ws, &import_dom, &actions, &mut listeners)?;
        wire_doc_click_dismiss(
            &doc,
            &nav,
            &settings_dom.settings_panel,
            &actions,
            &mut listeners,
        )?;
        wire_help_and_tour_listeners(
            &help_dom,
            &tour_dom,
            &nav.help_btn,
            &win,
            &actions,
            &mut listeners,
        )?;
        wire_settings_listeners(&settings_dom, &nav.settings_btn, &actions, &mut listeners)?;
        wire_text_panel_listeners(&text_dom, &win, &actions, &mut listeners)?;
        wire_shape_tuning_listeners(
            &shape_tuning_dom,
            &actions.on_shape_style_patch,
            &mut listeners,
        )?;
        wire_text_tuning_listeners(
            &text_tuning_dom,
            &actions.on_text_style_patch,
            &mut listeners,
        )?;
        wire_import_listeners(
            &import_dom,
            &nav.open_btn,
            &actions.on_import_auto,
            &mut listeners,
        )?;
        wire_stage_drop_and_paste(
            &doc,
            &win,
            &ws.stage_mount,
            &actions.on_import_auto,
            &actions.on_paste_text,
            &actions.on_copy_or_cut,
            &mut listeners,
        )?;
        wire_window_keyboard(
            &win,
            &import_dom.import_dialog,
            &nav,
            &settings_dom.settings_panel,
            &help_dom.help_modal,
            &text_dom.text_panel,
            &actions,
            &mut listeners,
        )?;

        let stage_obs = attach_stage_resize_observer(&ws.stage_mount, &win, &actions.on_resize)?;
        let observer = stage_obs.observer;
        let resize_cb = stage_obs.closure;
        let nav_ov = build_and_wire_navbar_overflow(&doc, &win, session, &nav, &mut listeners)?;
        let nav_overflow = nav_ov.nav_overflow;
        let nav_overflow_btn = nav_ov.nav_overflow_btn;
        let nav_observer = nav_ov.nav_observer;
        let nav_resize_cb = nav_ov.nav_resize_cb;
        let (media_query, media_listener) =
            attach_dark_mode_watcher(&win, &actions.on_system_prefers_dark)?;

        let mut shell = Self {
            doc,
            win,
            host: host.clone(),
            stage_mount: ws.stage_mount,
            empty_crosshair_el: ws.empty_crosshair_el,
            reagent_overlay_mount: ws.reagent_overlay_mount,
            sidebar_resize_handle: ws.sidebar_resize_handle,
            sidebar_mount: ws.sidebar_mount,
            center_group: nav.center_group,
            right_group: nav.right_group,
            toolbar_mount: ws.toolbar_mount,
            sidebar_top_mount: ws.sidebar_top_mount,
            sidebar_split_handle: ws.sidebar_split_handle,
            sidebar_bottom_mount: ws.sidebar_bottom_mount,
            sidebar_split_ratio: ws.sidebar_split_ratio,
            table_expanded: Cell::new(false),
            sidebar_bottom_visible: Cell::new(false),
            sidebar_open: Cell::new(true),
            notebook_toolbar_mount: ws.notebook_toolbar_mount,
            undo_btn: nav.undo_btn,
            redo_btn: nav.redo_btn,
            settings_btn: nav.settings_btn,
            settings_panel: settings_dom.settings_panel,
            copy_btn: nav.copy_btn,
            copy_menu: nav.copy_menu,
            sidebar_toggle_btn: ws.sidebar_toggle_btn,
            minimal: session.minimal,
            set_atom_size: settings_dom.set_atom_size,
            set_atom_size_val: settings_dom.set_atom_size_val,
            set_label_clearance: settings_dom.set_label_clearance,
            set_label_clearance_val: settings_dom.set_label_clearance_val,
            set_label_weight: settings_dom.set_label_weight,
            set_label_weight_val: settings_dom.set_label_weight_val,
            set_use_cpk: settings_dom.set_use_cpk,
            set_bond_thick: settings_dom.set_bond_thick,
            set_bond_thick_val: settings_dom.set_bond_thick_val,
            set_bond_spacing: settings_dom.set_bond_spacing,
            set_bond_spacing_val: settings_dom.set_bond_spacing_val,
            set_bond_wedge: settings_dom.set_bond_wedge,
            set_bond_wedge_val: settings_dom.set_bond_wedge_val,
            set_pi_short: settings_dom.set_pi_short,
            set_pi_short_val: settings_dom.set_pi_short_val,
            set_bond_len: settings_dom.set_bond_len,
            set_bond_len_val: settings_dom.set_bond_len_val,
            set_arrow_len: settings_dom.set_arrow_len,
            set_arrow_len_val: settings_dom.set_arrow_len_val,
            arrow_head_btns: settings_dom.arrow_head_btns,
            set_show_stereo: settings_dom.set_show_stereo,
            text_panel: text_dom.text_panel,
            zoom_slider: nav.zoom_slider,
            zoom_readout: nav.zoom_readout,
            zoom_editing: nav.zoom_editing,
            import_dialog: import_dom.import_dialog,
            help_trigger_wrap: nav.help_trigger_wrap,
            help_backdrop: help_dom.help_backdrop,
            help_modal: help_dom.help_modal,
            help_search_input: help_dom.help_search_input,
            help_search_clear: help_dom.help_search_clear,
            help_categories_list: help_dom.help_categories_list,
            help_no_results: help_dom.help_no_results,
            help_no_results_text: help_dom.help_no_results_text,
            expanded_help_cats: help_dom.expanded_help_cats,
            last_help_key: None,
            tour_overlay: tour_dom.tour_overlay,
            tour_cutout: tour_dom.tour_cutout,
            tour_spotlight_ring: tour_dom.tour_spotlight_ring,
            tour_tooltip: tour_dom.tour_tooltip,
            tour_step_counter: tour_dom.tour_step_counter,
            tour_step_title: tour_dom.tour_step_title,
            tour_step_body: tour_dom.tour_step_body,
            tour_prev_btn: tour_dom.tour_prev_btn,
            tour_next_btn: tour_dom.tour_next_btn,
            role_badges_overlay,
            stereo_labels_overlay,
            _sidebar_width: sidebar_width,
            viewport,
            drawing_tools,
            toolbar,
            tuning_bars_stack,
            shape_tuning: shape_tuning_dom,
            text_tuning: text_tuning_dom,
            transform_toolbar,
            molecular_info,
            molecular_info_ghs,
            molecular_info_ghs_tooltip,
            molecular_info_ghs_views: Vec::new(),
            molecular_info_ghs_listeners: Vec::new(),
            last_info_ghs_key: None,
            project_list,
            element_picker: None,
            ring_dialog: None,
            context_menu: None,
            text_editor: None,
            resize_observer: Some(observer),
            _resize_closure: Some(resize_cb),
            nav_overflow,
            nav_overflow_btn,
            nav_resize_observer: Some(nav_observer),
            _nav_resize_closure: Some(nav_resize_cb),
            _media_query: media_query,
            _media_listener: media_listener,
            _listeners: listeners,
            actions,
        };
        shell.sync(session)?;
        Ok(shell)
    }
}

fn build_root_card(
    doc: &Document,
    host: &Element,
    session: &DrawerSession,
) -> Result<Element, JsValue> {
    host.set_inner_html("");
    host.set_class_name("rust-app-shell");
    if session.fill_viewport {
        host.set_attribute(
            "style",
            "display:flex;flex-direction:column;align-items:center;height:100vh;width:100vw;overflow:hidden;padding:12px 18px;box-sizing:border-box;font-family:Inter,system-ui,-apple-system,sans-serif;background-color:var(--app-backdrop);background-image:linear-gradient(to right,var(--app-grid-line) 1px,transparent 1px),linear-gradient(to bottom,var(--app-grid-line) 1px,transparent 1px);background-size:24px 24px;color:var(--text-primary);",
        )?;
    } else {
        host.set_attribute(
            "style",
            "display:flex;flex-direction:column;height:100%;width:100%;min-height:0;overflow:hidden;box-sizing:border-box;font-family:Inter,system-ui,-apple-system,sans-serif;color:var(--text-primary);",
        )?;
    }

    let card = doc.create_element("div")?;
    card.set_attribute("data-testid", "drawer-unified-frame")?;
    let card_style = if session.minimal {
        "width:100%;flex:1;min-height:0;display:flex;flex-direction:column;border:none;border-radius:0;background:var(--surface,var(--app-card-bg));overflow:hidden;box-sizing:border-box;"
    } else if session.fill_viewport {
        "width:100%;max-width:1152px;flex:1;min-height:0;display:flex;flex-direction:column;border:1px solid var(--frame-border,var(--app-card-border));border-radius:12px;background:var(--app-card-bg);box-shadow:var(--shadow-sm,0 8px 24px rgba(0,0,0,0.08));overflow:hidden;box-sizing:border-box;"
    } else {
        "width:100%;flex:1;min-height:0;display:flex;flex-direction:column;border:1px solid var(--frame-border);border-radius:0.75rem;background:var(--surface,var(--app-card-bg));overflow:hidden;box-sizing:border-box;"
    };
    card.set_attribute("style", card_style)?;
    host.append_child(&card)?;
    Ok(card)
}

fn mount_viewport(
    stage_mount: &Element,
    win: &Window,
    session: &DrawerSession,
    actions: &DomActions,
    listeners: &mut Vec<Listener>,
) -> Result<CanvasViewport, JsValue> {
    let pointer_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_pointer);
        move |kind: String, sx: f64, sy: f64, wx: f64, wy: f64, button: f64, mods: f64| {
            let m = mods as u32;
            let shift = (m & 1) != 0;
            let ctrl_or_meta = (m & 2) != 0;
            let alt = (m & 4) != 0;
            cb(
                &kind,
                sx,
                sy,
                wx,
                wy,
                button as i32,
                shift,
                ctrl_or_meta,
                alt,
            );
        }
    })
        as Box<dyn FnMut(String, f64, f64, f64, f64, f64, f64)>);
    let wheel_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_wheel);
        move |sx: f64, sy: f64, dx: f64, dy: f64, ctrl: bool| {
            cb(sx, sy, dx, dy, ctrl);
        }
    }) as Box<dyn FnMut(f64, f64, f64, f64, bool)>);
    let pointer_fn: Function = pointer_cb.as_ref().unchecked_ref::<Function>().clone();
    let wheel_fn: Function = wheel_cb.as_ref().unchecked_ref::<Function>().clone();
    pointer_cb.forget();
    wheel_cb.forget();
    let mut viewport = CanvasViewport::new(stage_mount, pointer_fn, wheel_fn)?;
    viewport.resize(
        session.camera.width,
        session.camera.height,
        win.device_pixel_ratio(),
    );
    viewport.set_transform(session.camera.tx, session.camera.ty, session.camera.scale);

    let canvas_el = viewport.canvas();
    listeners.push(Listener::attach(canvas_el.as_ref(), "contextmenu", {
        let cb = Rc::clone(&actions.on_context_menu);
        let canvas = canvas_el.clone();
        move |e: Event| {
            e.prevent_default();
            let Ok(me) = e.dyn_into::<MouseEvent>() else {
                return Ok(());
            };
            let rect = canvas.get_bounding_client_rect();
            let sx = f64::from(me.client_x()) - rect.left();
            let sy = f64::from(me.client_y()) - rect.top();
            cb(sx, sy, f64::from(me.client_x()), f64::from(me.client_y()));
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(canvas_el.as_ref(), "dblclick", {
        let cb = Rc::clone(&actions.on_double_click);
        let canvas = canvas_el.clone();
        move |e: Event| {
            let Ok(me) = e.dyn_into::<MouseEvent>() else {
                return Ok(());
            };
            let rect = canvas.get_bounding_client_rect();
            let sx = f64::from(me.client_x()) - rect.left();
            let sy = f64::from(me.client_y()) - rect.top();
            cb(sx, sy);
            Ok(())
        }
    })?);
    Ok(viewport)
}

fn mount_chemistry_toolbar(
    toolbar_mount: &HtmlElement,
    actions: &DomActions,
) -> Result<(DrawingTools, ChemistryToolbar), JsValue> {
    let element_list: Vec<String> = ELEMENTS.iter().map(|e| e.symbol.to_owned()).collect();
    let drawing_tools = DrawingTools::new(element_list);
    let choose_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_choose_tool);
        move |tool: JsValue| {
            if let Some(s) = tool.as_string() {
                cb(&s);
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let action_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_toolbar_action);
        move |act: JsValue| {
            if let Some(s) = act.as_string() {
                cb(&s);
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let color_cb =
        Closure::wrap(
            Box::new(|sym: String, dark: bool| JsValue::from_str(cpk_color(&sym, dark)))
                as Box<dyn FnMut(String, bool) -> JsValue>,
        );
    let choose_fn: ChooseTool = choose_cb
        .as_ref()
        .unchecked_ref::<Function>()
        .clone()
        .unchecked_into();
    let action_fn: ToolbarAction = action_cb
        .as_ref()
        .unchecked_ref::<Function>()
        .clone()
        .unchecked_into();
    let color_fn: AtomColor = color_cb
        .as_ref()
        .unchecked_ref::<Function>()
        .clone()
        .unchecked_into();
    choose_cb.forget();
    action_cb.forget();
    color_cb.forget();
    let toolbar = ChemistryToolbar::new(
        toolbar_mount,
        &drawing_tools,
        choose_fn,
        action_fn,
        color_fn,
    )?;
    Ok((drawing_tools, toolbar))
}

fn mount_transform_toolbar(
    doc: &Document,
    stage_mount: &Element,
    actions: &DomActions,
) -> Result<TransformToolbar, JsValue> {
    let transform_anchor = doc.create_comment("transform-anchor");
    stage_mount.append_child(&transform_anchor)?;
    let tf_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_transform);
        move |act: TransformAction, deg: f64| {
            cb(act as u32, deg);
        }
    }) as Box<dyn FnMut(TransformAction, f64)>);
    let tf_handler: TransformHandler = tf_cb
        .as_ref()
        .unchecked_ref::<Function>()
        .clone()
        .unchecked_into();
    tf_cb.forget();
    TransformToolbar::new(
        &transform_anchor,
        stage_mount,
        &make_phosphor_em_icon(doc, ICON_FLIP_HORIZONTAL)?,
        &make_phosphor_em_icon(doc, ICON_FLIP_VERTICAL)?,
        &make_phosphor_em_icon(doc, ICON_ARROW_CLOCKWISE)?,
        &make_phosphor_em_icon(doc, ICON_TRASH)?,
        tf_handler,
    )
}

fn mount_molecular_info(
    doc: &Document,
    stage_mount: &Element,
) -> Result<(MolecularInfoPanel, Element, Element), JsValue> {
    let molecular_info = MolecularInfoPanel::new(stage_mount, "")?;
    let molecular_info_ghs = doc.create_element("div")?;
    molecular_info_ghs.set_attribute("data-testid", "molecular-info-ghs")?;
    molecular_info_ghs.set_attribute(
        "style",
        "display:none;align-items:center;gap:4px;margin-top:6px;flex-wrap:wrap;",
    )?;
    let molecular_info_ghs_tooltip = doc.create_element("div")?;
    molecular_info_ghs_tooltip.set_attribute("data-testid", "molecular-info-ghs-tooltip")?;
    molecular_info_ghs_tooltip
        .set_class_name("bg-surface border border-default rounded-[5px] shadow-lg");
    molecular_info_ghs_tooltip.set_attribute(
        "style",
        "display:none;position:absolute;top:calc(100% + 6px);right:0;z-index:40;pointer-events:none;padding:6px 8px;width:max-content;max-width:230px;font-size:11px;font-style:italic;color:var(--accent-warning,#d97706);white-space:normal;line-height:1.35;",
    )?;
    if let Ok(Some(info_panel)) =
        stage_mount.query_selector("[data-testid=\"molecular-info-overlay\"]")
    {
        let _ = info_panel.append_child(&molecular_info_ghs);
        let _ = info_panel.append_child(&molecular_info_ghs_tooltip);
    }
    Ok((
        molecular_info,
        molecular_info_ghs,
        molecular_info_ghs_tooltip,
    ))
}

fn mount_project_list(
    sidebar_top_mount: &HtmlElement,
    sidebar_width: &Rc<Cell<u32>>,
    actions: &DomActions,
) -> Result<Rc<RefCell<ProjectTableList>>, JsValue> {
    let sel_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_project_select);
        move |id: JsValue, ev: JsValue| {
            if let Some(s) = id.as_string() {
                let (shift, ctrl_or_meta) =
                    ev.dyn_ref::<MouseEvent>().map_or((false, false), |me| {
                        (me.shift_key(), me.ctrl_key() || me.meta_key())
                    });
                cb(&s, shift, ctrl_or_meta);
            }
        }
    }) as Box<dyn FnMut(JsValue, JsValue)>);
    let hov_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_project_hover);
        move |id: JsValue| {
            cb(id.as_string());
        }
    }) as Box<dyn FnMut(JsValue)>);
    let leave_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_project_hover);
        move || {
            cb(None);
        }
    }) as Box<dyn FnMut()>);
    let vis_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_project_toggle_vis);
        move |id: JsValue| {
            if let Some(s) = id.as_string() {
                cb(&s);
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let del_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_project_delete);
        move |id: JsValue| {
            if let Some(s) = id.as_string() {
                cb(&s);
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let clr_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_project_clear);
        move || {
            cb();
        }
    }) as Box<dyn FnMut()>);
    let exp_row_cb = Closure::wrap(Box::new({
        let cb = Rc::clone(&actions.on_export);
        move |row_id: JsValue, fmt: JsValue, act: JsValue| {
            cb(
                row_id.as_string(),
                &fmt.as_string().unwrap_or_default(),
                &act.as_string().unwrap_or_default(),
            );
        }
    }) as Box<dyn FnMut(JsValue, JsValue, JsValue)>);

    let project_list = Rc::new(RefCell::new(ProjectTableList::new(
        sidebar_top_mount,
        sidebar_width.get(),
        sel_cb.as_ref().unchecked_ref::<Function>().clone(),
        hov_cb.as_ref().unchecked_ref::<Function>().clone(),
        leave_cb.as_ref().unchecked_ref::<Function>().clone(),
        vis_cb.as_ref().unchecked_ref::<Function>().clone(),
        del_cb.as_ref().unchecked_ref::<Function>().clone(),
        clr_cb.as_ref().unchecked_ref::<Function>().clone(),
        Function::new_no_args(""),
        exp_row_cb.as_ref().unchecked_ref::<Function>().clone(),
    )?));
    sel_cb.forget();
    hov_cb.forget();
    leave_cb.forget();
    vis_cb.forget();
    del_cb.forget();
    clr_cb.forget();
    exp_row_cb.forget();
    Ok(project_list)
}

fn mount_stage_accessibility_overlays(
    doc: &Document,
    stage_mount: &Element,
) -> Result<(Element, Element), JsValue> {
    let role_badges_overlay = doc.create_element("div")?;
    role_badges_overlay.set_attribute("data-testid", "role-badges-overlay")?;
    role_badges_overlay.set_attribute(
        "style",
        "position:absolute;top:0;left:0;width:1px;height:1px;pointer-events:none;overflow:visible;z-index:8;",
    )?;
    stage_mount.append_child(&role_badges_overlay)?;

    let stereo_labels_overlay = doc.create_element("div")?;
    stereo_labels_overlay.set_attribute("data-testid", "stereo-labels-overlay")?;
    stereo_labels_overlay.set_attribute(
        "style",
        "position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0,0,0,0);white-space:nowrap;pointer-events:none;",
    )?;
    stage_mount.append_child(&stereo_labels_overlay)?;
    Ok((role_badges_overlay, stereo_labels_overlay))
}

struct StageObserver {
    observer: ResizeObserver,
    closure: Closure<dyn FnMut(Array)>,
}

fn attach_stage_resize_observer(
    stage_mount: &Element,
    win: &Window,
    on_resize: &Rc<dyn Fn(f64, f64, f64)>,
) -> Result<StageObserver, JsValue> {
    let resize_cb = Closure::wrap(Box::new({
        let stage = stage_mount.clone();
        let win_r = win.clone();
        let on_resize = Rc::clone(on_resize);
        move |_entries: Array| {
            let rect = stage.get_bounding_client_rect();
            if rect.width() > 0.0 && rect.height() > 0.0 {
                on_resize(rect.width(), rect.height(), win_r.device_pixel_ratio());
            }
        }
    }) as Box<dyn FnMut(Array)>);
    let observer = ResizeObserver::new(resize_cb.as_ref().unchecked_ref())?;
    observer.observe(stage_mount);
    Ok(StageObserver {
        observer,
        closure: resize_cb,
    })
}

fn attach_dark_mode_watcher(
    win: &Window,
    on_system_prefers_dark: &Rc<dyn Fn(bool)>,
) -> Result<(Option<MediaQueryList>, Option<Listener>), JsValue> {
    let mut media_query = None;
    let mut media_listener = None;
    if let Ok(Some(mql)) = win.match_media("(prefers-color-scheme: dark)") {
        let mql_c = mql.clone();
        let cb = Rc::clone(on_system_prefers_dark);
        let l = Listener::attach(mql.as_ref(), "change", move |_: Event| {
            cb(mql_c.matches());
            Ok(())
        })?;
        media_query = Some(mql);
        media_listener = Some(l);
    }
    Ok((media_query, media_listener))
}
