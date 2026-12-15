use super::helpers::{
    copy_text_to_clipboard, download_text_file, export_svg_as_png, js_point, show_toast,
};
use super::{AtomActionCb, CanvasActionCb, DomShell, TextCommitCb};
use crate::export::{
    count_scene_scope, export_scene_cdxml_scoped, export_scene_mol_v2000_scoped,
    export_scene_png_svg_with_shapes_stereo_and_style, export_scene_sdf_scoped,
    export_scene_smiles_scoped, export_scene_svg_with_shapes_stereo_and_style, format_copy_toast,
    ExportScope,
};
use crate::session::{BondStyleName, DrawerSession, OverlayRequest};
use js_sys::{Array, Function, Object, Reflect};
use snapdraw_core::abbreviations::{get_all_label_suggestions, LabelSuggestion, SuggestionKind};
use snapdraw_core::elements::{cpk_color, element_by_symbol, ELEMENTS};
use snapdraw_core::model::{scene_to_v3_json, AtomId, AtomNode, BondId, BondOrder, BondStereo};
use snapdraw_core::policy::LabelRankingPolicy;
use snapdraw_ui_primitives::ui::components::{
    context_autocomplete_row_classes, CONTEXT_AUTOCOMPLETE_MENU_CLASS, CONTEXT_LABEL_INPUT_CLASS,
};
use snapdraw_web_ui::context_menu::{
    ContextMenuKind, DrawingContextMenu, MenuChoice, MenuItems, MenuPosition,
};
use snapdraw_web_ui::dom_listener::Listener;
use snapdraw_web_ui::element_picker::{ClosePicker, ElementPicker, SelectElement};
use snapdraw_web_ui::label_editor::{LabelEditor, LabelEffect};
use snapdraw_web_ui::ring_template_picker::RingTemplatePickerDialog;
use snapdraw_web_ui::ring_templates::{build_template_svg, RING_TEMPLATES};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Document, Element, Event, HtmlElement, HtmlInputElement, KeyboardEvent, Window};

pub(super) struct RingTemplateOverlay {
    _dialog: RingTemplatePickerDialog,
}

impl RingTemplateOverlay {
    fn open(on_select: Rc<dyn Fn(String)>, on_close: Rc<dyn Fn()>) -> Result<Self, JsValue> {
        let names = Array::new();
        let cats = Array::new();
        let svg_names = Array::new();
        let svg_vals = Array::new();
        for tpl in RING_TEMPLATES {
            names.push(&JsValue::from_str(tpl.name));
            cats.push(&JsValue::from_str(tpl.category));
            svg_names.push(&JsValue::from_str(tpl.name));
            svg_vals.push(&JsValue::from_str(&build_template_svg(tpl)));
        }

        let sel_cb = Closure::wrap(Box::new(move |name: JsValue| {
            if let Some(s) = name.as_string() {
                on_select(s);
            }
        }) as Box<dyn FnMut(JsValue)>);
        let close_cb = Closure::wrap(Box::new(move || {
            on_close();
        }) as Box<dyn FnMut()>);

        let sel_fn: Function = sel_cb.as_ref().unchecked_ref::<Function>().clone();
        let close_fn: Function = close_cb.as_ref().unchecked_ref::<Function>().clone();
        sel_cb.forget();
        close_cb.forget();

        let dialog = RingTemplatePickerDialog::new(names, cats, sel_fn, close_fn)?;
        dialog.update_previews(svg_names, svg_vals, Array::new(), Array::new(), false)?;

        Ok(Self { _dialog: dialog })
    }
}

pub(super) struct ContextMenuParams<'a> {
    doc: &'a Document,
    win: &'a Window,
    session: &'a DrawerSession,
    atom_id: Option<AtomId>,
    bond_id: Option<BondId>,
    wx: f64,
    wy: f64,
    client_x: f64,
    client_y: f64,
    on_atom_action: AtomActionCb,
    on_label_commit: Rc<dyn Fn(AtomId, String)>,
    on_bond_style: Rc<dyn Fn(BondId, BondStyleName)>,
    on_canvas_action: CanvasActionCb,
    on_close: Rc<dyn Fn()>,
}

pub(super) struct ContextMenuOverlay {
    _menu: DrawingContextMenu,
    _listeners: Vec<Listener>,
}

impl ContextMenuOverlay {
    fn open(p: ContextMenuParams<'_>) -> Result<Self, JsValue> {
        let pos_val = js_point(p.client_x, p.client_y)?;
        let pos: &MenuPosition = pos_val.unchecked_ref();
        if let Some(aid) = p.atom_id {
            return Self::open_atom_menu(&p, pos, aid);
        }
        if let Some(bid) = p.bond_id {
            return Self::open_bond_menu(&p, pos, bid);
        }
        Self::open_canvas_menu(&p, pos)
    }

    fn open_atom_menu(
        p: &ContextMenuParams<'_>,
        pos: &MenuPosition,
        aid: AtomId,
    ) -> Result<Self, JsValue> {
        let atom = p
            .session
            .scene
            .atoms
            .iter()
            .find(|a| a.id == aid)
            .ok_or_else(|| JsValue::from_str("Missing atom for context menu"))?
            .clone();

        let defs = Array::new();
        let mut actions: Vec<&'static str> = Vec::new();
        push_atom_menu_item(
            &defs,
            &mut actions,
            "+",
            "Increase Charge",
            "charge-plus",
            "charge+",
        )?;
        push_atom_menu_item(
            &defs,
            &mut actions,
            "-",
            "Decrease Charge",
            "charge-minus",
            "charge-",
        )?;
        push_atom_menu_item(
            &defs,
            &mut actions,
            "T",
            "Periodic Table",
            "periodic-table",
            "periodic",
        )?;
        for &(sym, key, act) in ATOM_MENU_ELEMENTS {
            push_atom_menu_item(&defs, &mut actions, key, sym, "atom", act)?;
        }
        push_atom_menu_item(
            &defs,
            &mut actions,
            "",
            "Cycle Counterion",
            "text",
            "counterion",
        )?;

        let active = if atom.label.is_some() {
            ""
        } else {
            atom.element.as_str()
        };
        let atomic_num =
            element_by_symbol(&atom.element).map_or(6u32, |e| u32::from(e.atomic_number));

        let on_atom_action = Rc::clone(&p.on_atom_action);
        let on_close_choice = Rc::clone(&p.on_close);
        let choice_cb = Closure::wrap(Box::new(move |idx: JsValue| {
            if let Some(i) = idx.as_f64().map(|v| v as usize) {
                if let Some(&act) = actions.get(i) {
                    on_atom_action(aid, act);
                    return;
                }
            }
            on_close_choice();
        }) as Box<dyn FnMut(JsValue)>);
        let choice_fn: Function = choice_cb.as_ref().unchecked_ref::<Function>().clone();
        choice_cb.forget();

        let menu_items: &MenuItems = defs.unchecked_ref();
        let menu_choice: MenuChoice = choice_fn.unchecked_into();
        let menu = DrawingContextMenu::new(
            pos,
            ContextMenuKind::Atom,
            menu_items,
            active,
            atomic_num,
            menu_choice,
        )?;

        let mut listeners = Vec::new();
        if let Some(slot) = menu.label_slot() {
            let is_dark = p.session.theme_registry.active().is_dark;
            attach_atom_label_editor(
                AtomLabelEditorArgs {
                    doc: p.doc,
                    win: p.win,
                    slot: &slot,
                    atom: &atom,
                    is_dark,
                    label_ranking_policy: p.session.policy.label_ranking.clone(),
                    on_label_commit: Rc::clone(&p.on_label_commit),
                    on_close: Rc::clone(&p.on_close),
                },
                &mut listeners,
            )?;
        }
        Ok(Self {
            _menu: menu,
            _listeners: listeners,
        })
    }

    fn open_bond_menu(
        p: &ContextMenuParams<'_>,
        pos: &MenuPosition,
        bid: BondId,
    ) -> Result<Self, JsValue> {
        let bond = p
            .session
            .scene
            .bonds
            .iter()
            .find(|b| b.id == bid)
            .ok_or_else(|| JsValue::from_str("Missing bond for context menu"))?
            .clone();

        let defs = Array::new();
        for &(key, label, icon, _) in BOND_MENU_ENTRIES {
            let obj = Object::new();
            Reflect::set(&obj, &"key".into(), &key.into())?;
            Reflect::set(&obj, &"label".into(), &label.into())?;
            Reflect::set(&obj, &"icon".into(), &icon.into())?;
            defs.push(&obj);
        }
        let active = active_bond_menu_key(bond.order, bond.stereo, bond.double_orient);
        let styles: Vec<BondStyleName> = BOND_MENU_ENTRIES.iter().map(|e| e.3).collect();
        let on_bond_style = Rc::clone(&p.on_bond_style);
        let close_cb = Rc::clone(&p.on_close);
        let choice_cb = Closure::wrap(Box::new(move |idx: JsValue| {
            if let Some(i) = idx.as_f64().map(|v| v as usize) {
                if let Some(&style) = styles.get(i) {
                    on_bond_style(bid, style);
                    return;
                }
            }
            close_cb();
        }) as Box<dyn FnMut(JsValue)>);
        let choice_fn: Function = choice_cb.as_ref().unchecked_ref::<Function>().clone();
        choice_cb.forget();

        let menu_items: &MenuItems = defs.unchecked_ref();
        let menu_choice: MenuChoice = choice_fn.unchecked_into();
        let menu = DrawingContextMenu::new(
            pos,
            ContextMenuKind::Bond,
            menu_items,
            active,
            0,
            menu_choice,
        )?;
        Ok(Self {
            _menu: menu,
            _listeners: Vec::new(),
        })
    }

    fn open_canvas_menu(p: &ContextMenuParams<'_>, pos: &MenuPosition) -> Result<Self, JsValue> {
        let canvas_items: Vec<(&str, &str, &str)> = if p.session.hit_text(p.wx, p.wy).is_some() {
            vec![
                ("E", "Edit Text", "edit-text"),
                ("Del", "Delete Text", "delete-target"),
            ]
        } else if p.session.hit_arrow_visible(p.wx, p.wy).is_some() {
            vec![("Del", "Delete Arrow", "delete-target")]
        } else if p.session.hit_rect_border_visible(p.wx, p.wy).is_some() {
            vec![("Del", "Delete Shape", "delete-target")]
        } else {
            vec![
                ("", "Ring Templates", "ring-templates"),
                ("", "Periodic Table", "periodic-table"),
                ("⌘A", "Select All", "select-all"),
                ("C", "Center View", "recenter"),
                ("0", "Zoom to Fit", "zoom-fit"),
                ("", "Clean 2D", "clean-2d"),
                ("", "Clear Canvas", "clear"),
            ]
        };
        let defs = Array::new();
        for &(key, label, _) in &canvas_items {
            let obj = Object::new();
            Reflect::set(&obj, &"key".into(), &key.into())?;
            Reflect::set(&obj, &"label".into(), &label.into())?;
            defs.push(&obj);
        }
        let ids: Vec<&'static str> = canvas_items.iter().map(|c| c.2).collect();
        let on_canvas_action = Rc::clone(&p.on_canvas_action);
        let close_cb = Rc::clone(&p.on_close);
        let wx = p.wx;
        let wy = p.wy;
        let choice_cb = Closure::wrap(Box::new(move |idx: JsValue| {
            if let Some(i) = idx.as_f64().map(|v| v as usize) {
                if let Some(&act) = ids.get(i) {
                    on_canvas_action(act, wx, wy);
                    return;
                }
            }
            close_cb();
        }) as Box<dyn FnMut(JsValue)>);
        let choice_fn: Function = choice_cb.as_ref().unchecked_ref::<Function>().clone();
        choice_cb.forget();

        let menu_items: &MenuItems = defs.unchecked_ref();
        let menu_choice: MenuChoice = choice_fn.unchecked_into();
        let menu =
            DrawingContextMenu::new(pos, ContextMenuKind::List, menu_items, "", 0, menu_choice)?;
        Ok(Self {
            _menu: menu,
            _listeners: Vec::new(),
        })
    }
}

const ATOM_MENU_ELEMENTS: &[(&str, &str, &str)] = &[
    ("C", "C", "el:C"),
    ("N", "N", "el:N"),
    ("O", "O", "el:O"),
    ("H", "H", "el:H"),
    ("P", "P", "el:P"),
    ("S", "S", "el:S"),
    ("B", "B", "el:B"),
    ("F", "F", "el:F"),
    ("Cl", "L", "el:Cl"),
    ("Br", "R", "el:Br"),
    ("I", "I", "el:I"),
];

const BOND_MENU_ENTRIES: &[(&str, &str, &str, BondStyleName)] = &[
    ("1", "Single", "single", BondStyleName::Single),
    ("W", "Wedge Up", "wedge-up", BondStyleName::Wedge),
    ("Q", "Dash Down", "dash-down", BondStyleName::Dash),
    ("E", "Racemic", "racemic", BondStyleName::Racemic),
    ("2", "Double", "double", BondStyleName::Double),
    ("L", "Double Left", "double-left", BondStyleName::DoubleLeft),
    (
        "R",
        "Double Right",
        "double-right",
        BondStyleName::DoubleRight,
    ),
    (
        "A",
        "Double Either",
        "double-either",
        BondStyleName::DoubleEither,
    ),
    ("3", "Triple", "triple", BondStyleName::Triple),
];

fn active_bond_menu_key(
    order: BondOrder,
    stereo: BondStereo,
    double_orient: Option<snapdraw_core::model::DoubleOrient>,
) -> &'static str {
    if stereo == BondStereo::Wedge {
        return "wedge-up";
    }
    if stereo == BondStereo::Dash {
        return "dash-down";
    }
    if stereo == BondStereo::Racemic {
        return "racemic";
    }
    if stereo == BondStereo::DoubleEither {
        return "double-either";
    }
    if order == BondOrder::Triple {
        return "triple";
    }
    if order == BondOrder::Double {
        return match double_orient.map(|o| o.as_u8()) {
            Some(0) => "double-left",
            Some(1) => "double-right",
            _ => "double",
        };
    }
    "single"
}

fn push_atom_menu_item(
    defs: &Array,
    actions: &mut Vec<&'static str>,
    key: &str,
    label: &str,
    vtype: &str,
    act: &'static str,
) -> Result<(), JsValue> {
    let obj = Object::new();
    Reflect::set(&obj, &"key".into(), &key.into())?;
    Reflect::set(&obj, &"label".into(), &label.into())?;
    Reflect::set(&obj, &"vertexType".into(), &vtype.into())?;
    defs.push(&obj);
    actions.push(act);
    Ok(())
}

struct AtomLabelEditorArgs<'a> {
    doc: &'a Document,
    win: &'a Window,
    slot: &'a Element,
    atom: &'a AtomNode,
    is_dark: bool,
    label_ranking_policy: LabelRankingPolicy,
    on_label_commit: Rc<dyn Fn(AtomId, String)>,
    on_close: Rc<dyn Fn()>,
}

struct DropdownSyncCtx {
    doc: Document,
    dropdown: Element,
    editor: Rc<RefCell<LabelEditor>>,
    catalog: Rc<Vec<LabelSuggestion>>,
    aid: AtomId,
    is_dark: bool,
    on_label_commit: Rc<dyn Fn(AtomId, String)>,
    row_els: Rc<RefCell<Vec<Element>>>,
}

fn attach_atom_label_editor(
    args: AtomLabelEditorArgs<'_>,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    let catalog = Rc::new(get_all_label_suggestions());
    let editor = Rc::new(RefCell::new(LabelEditor::with_policy(
        args.label_ranking_policy,
    )));
    {
        let mut ed = editor.borrow_mut();
        for item in catalog.iter() {
            ed.register(
                &item.label,
                item.kind == SuggestionKind::Element,
                item.kind == SuggestionKind::Composite,
            );
        }
        let initial = args
            .atom
            .label
            .clone()
            .unwrap_or_else(|| args.atom.element.clone());
        ed.reset(&initial);
    }

    let input: HtmlInputElement = args.doc.create_element("input")?.dyn_into()?;
    input.set_type("text");
    input.set_placeholder("Me, OEt...");
    input.set_value(&editor.borrow().value());
    input.set_attribute("data-testid", "context-label-input")?;
    input.set_class_name(CONTEXT_LABEL_INPUT_CLASS);

    let dropdown = args.doc.create_element("div")?;
    dropdown.set_attribute("data-testid", "context-label-suggestions")?;
    dropdown.set_class_name(CONTEXT_AUTOCOMPLETE_MENU_CLASS);
    dropdown.set_attribute(
        "style",
        "display:none;border: 1px solid var(--frame-border); background-color: var(--elevated);",
    )?;

    args.slot.append_child(&input)?;
    args.slot.append_child(&dropdown)?;

    let row_els: Rc<RefCell<Vec<Element>>> = Rc::new(RefCell::new(Vec::new()));
    let aid = args.atom.id;
    let sync_ctx = Rc::new(DropdownSyncCtx {
        doc: args.doc.clone(),
        dropdown,
        editor: Rc::clone(&editor),
        catalog,
        aid,
        is_dark: args.is_dark,
        on_label_commit: Rc::clone(&args.on_label_commit),
        row_els,
    });
    let sync_dropdown: Rc<dyn Fn()> = Rc::new(move || {
        sync_label_dropdown(&sync_ctx);
    });

    for ev_name in ["pointerdown", "click"] {
        listeners.push(Listener::attach(input.as_ref(), ev_name, |e: Event| {
            e.stop_propagation();
            Ok(())
        })?);
    }
    listeners.push(Listener::attach(input.as_ref(), "input", {
        let editor = Rc::clone(&editor);
        let input = input.clone();
        let sync_dd = Rc::clone(&sync_dropdown);
        move |_: Event| {
            editor.borrow_mut().input(&input.value());
            sync_dd();
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(input.as_ref(), "keydown", {
        let editor = Rc::clone(&editor);
        let input = input.clone();
        let sync_dd = Rc::clone(&sync_dropdown);
        let commit_cb = Rc::clone(&args.on_label_commit);
        let close_cb = Rc::clone(&args.on_close);
        move |e: Event| {
            handle_label_editor_keydown(e, aid, &editor, &input, &sync_dd, &commit_cb, &close_cb);
            Ok(())
        }
    })?);

    let focus_input = input.clone();
    let raf = Closure::once(move || {
        let _ = focus_input.focus();
        focus_input.select();
    });
    let _ = args
        .win
        .request_animation_frame(raf.as_ref().unchecked_ref());
    raf.forget();
    Ok(())
}

fn sync_label_dropdown(ctx: &DropdownSyncCtx) {
    let (showing, matches, focused) = {
        let ed = ctx.editor.borrow();
        (ed.showing(), ed.suggestions(), ed.focused())
    };
    ctx.row_els.borrow_mut().clear();
    ctx.dropdown.set_inner_html("");
    if let Ok(dd_html) = ctx.dropdown.clone().dyn_into::<HtmlElement>() {
        let st = dd_html.style();
        let _ = st.set_property("display", if showing { "block" } else { "none" });
        if showing {
            let near_bottom = ctx
                .dropdown
                .parent_element()
                .map(|p| p.get_bounding_client_rect().bottom())
                .zip(
                    web_sys::window()
                        .and_then(|w| w.inner_height().ok())
                        .and_then(|v| v.as_f64()),
                )
                .is_some_and(|(bot, vh)| bot + 140.0 > vh);
            if near_bottom {
                let _ = st.set_property("top", "auto");
                let _ = st.set_property("bottom", "100%");
                let _ = st.set_property("margin-top", "0px");
                let _ = st.set_property("margin-bottom", "4px");
            } else {
                let _ = st.remove_property("top");
                let _ = st.remove_property("bottom");
                let _ = st.remove_property("margin-top");
                let _ = st.remove_property("margin-bottom");
            }
        }
    }
    if !showing {
        return;
    }
    for (idx, &cat_idx) in matches.iter().enumerate() {
        let Some(entry) = ctx.catalog.get(cat_idx as usize) else {
            continue;
        };
        let Some(row_el) = render_suggestion_row(ctx, entry, idx, idx == focused) else {
            continue;
        };
        let _ = ctx.dropdown.append_child(&row_el);
        ctx.row_els.borrow_mut().push(row_el);
    }
}

fn render_suggestion_row(
    ctx: &DropdownSyncCtx,
    entry: &LabelSuggestion,
    idx: usize,
    is_focused: bool,
) -> Option<Element> {
    let row_el = ctx.doc.create_element("div").ok()?;
    row_el.set_class_name(context_autocomplete_row_classes(is_focused));
    append_colored_suggestion_label(&ctx.doc, &row_el, &entry.label, ctx.is_dark);

    if let Ok(right_span) = ctx.doc.create_element("span") {
        right_span.set_class_name("text-foreground-muted text-[10px]");
        let kind_text = match entry.kind {
            SuggestionKind::Abbreviation => entry.description.as_deref().unwrap_or("abbreviation"),
            SuggestionKind::Element => "element",
            SuggestionKind::Composite => "composite",
        };
        right_span.set_text_content(Some(kind_text));
        let _ = row_el.append_child(&right_span);
    }

    let ed_ref = Rc::clone(&ctx.editor);
    let commit_cb = Rc::clone(&ctx.on_label_commit);
    let aid = ctx.aid;
    let on_md = Closure::wrap(Box::new(move |e: Event| {
        e.prevent_default();
        e.stop_propagation();
        let effect = ed_ref.borrow_mut().choose(idx);
        if effect == LabelEffect::Commit {
            let val = ed_ref.borrow().value();
            commit_cb(aid, val);
        }
    }) as Box<dyn FnMut(Event)>);
    let _ = row_el.add_event_listener_with_callback("pointerdown", on_md.as_ref().unchecked_ref());
    on_md.forget();

    let ed_hover = Rc::clone(&ctx.editor);
    let rows_hover = Rc::clone(&ctx.row_els);
    let on_enter = Closure::wrap(Box::new(move |_: Event| {
        ed_hover.borrow_mut().hover(idx);
        for (j, r) in rows_hover.borrow().iter().enumerate() {
            r.set_class_name(context_autocomplete_row_classes(j == idx));
        }
    }) as Box<dyn FnMut(Event)>);
    let _ =
        row_el.add_event_listener_with_callback("mouseenter", on_enter.as_ref().unchecked_ref());
    on_enter.forget();

    Some(row_el)
}

fn append_colored_suggestion_label(doc: &Document, row_el: &Element, label: &str, is_dark: bool) {
    let Ok(left_span) = doc.create_element("span") else {
        return;
    };
    left_span.set_class_name("font-semibold");
    if let Ok(inner) = doc.create_element("span") {
        if let Some((prefix, suffix, color)) = split_cpk_label_prefix(label, is_dark) {
            if let Ok(color_span) = doc.create_element("span") {
                let _ = color_span.set_attribute("style", &format!("color: {color};"));
                color_span.set_text_content(Some(prefix));
                let _ = inner.append_child(&color_span);
            }
            if !suffix.is_empty() {
                let _ = inner.append_child(&doc.create_text_node(suffix));
            }
        } else {
            inner.set_text_content(Some(label));
        }
        let _ = left_span.append_child(&inner);
    }
    let _ = row_el.append_child(&left_span);
}

fn split_cpk_label_prefix(label: &str, is_dark: bool) -> Option<(&str, &str, &'static str)> {
    if matches!(
        label,
        "N" | "O" | "S" | "P" | "F" | "Cl" | "Br" | "I" | "B" | "Si"
    ) {
        return Some((label, "", cpk_color(label, is_dark)));
    }
    for el in ["Cl", "Br", "Si", "O", "N", "S", "P", "F", "I", "B"] {
        if let Some(rest) = label.strip_prefix(el) {
            return Some((el, rest, cpk_color(el, is_dark)));
        }
    }
    None
}

fn handle_label_editor_keydown(
    e: Event,
    aid: AtomId,
    editor: &Rc<RefCell<LabelEditor>>,
    input: &HtmlInputElement,
    sync_dd: &Rc<dyn Fn()>,
    commit_cb: &Rc<dyn Fn(AtomId, String)>,
    close_cb: &Rc<dyn Fn()>,
) {
    e.stop_propagation();
    let Ok(ke) = e.dyn_into::<KeyboardEvent>() else {
        return;
    };
    let key = ke.key();
    let eff = editor.borrow_mut().key(&key);
    if eff != LabelEffect::Ignore {
        ke.prevent_default();
    }
    if eff == LabelEffect::Commit {
        let val = editor.borrow().value();
        commit_cb(aid, val);
        return;
    }
    if eff == LabelEffect::Close {
        close_cb();
        return;
    }
    if eff == LabelEffect::Ignore && key == "Enter" {
        let raw = input.value();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            close_cb();
        } else {
            commit_cb(aid, trimmed.to_owned());
        }
        return;
    }
    let cur_val = editor.borrow().value();
    if input.value() != cur_val {
        input.set_value(&cur_val);
    }
    sync_dd();
}

pub(super) struct TextEditorParams<'a> {
    doc: &'a Document,
    win: &'a Window,
    stage_mount: &'a Element,
    text_id: Option<String>,
    wx: f64,
    wy: f64,
    sx: f64,
    sy: f64,
    max_w: f64,
    max_h: f64,
    initial: &'a str,
    on_commit: TextCommitCb,
    on_cancel: Rc<dyn Fn()>,
}

pub(super) struct TextEditorOverlay {
    input: HtmlInputElement,
    finished: Rc<Cell<bool>>,
    _listeners: Vec<Listener>,
}

impl TextEditorOverlay {
    fn open(p: TextEditorParams<'_>) -> Result<Self, JsValue> {
        let input: HtmlInputElement = p.doc.create_element("input")?.dyn_into()?;
        input.set_type("text");
        input.set_value(p.initial);
        input.set_placeholder(if p.text_id.is_some() {
            "Edit text..."
        } else {
            "Type text..."
        });
        input.set_attribute("data-testid", "text-annotation-input")?;
        let left = p.sx.clamp(8.0, (p.max_w - 140.0).max(8.0));
        let top = (p.sy - 4.0).clamp(8.0, (p.max_h - 36.0).max(8.0));
        input.set_attribute(
            "style",
            &format!(
                "position:absolute;left:{left:.1}px;top:{top:.1}px;z-index:60;height:30px;padding:4px 8px;min-width:128px;font-size:14px;font-family:Inter,system-ui,-apple-system,sans-serif;background:var(--surface);color:var(--foreground);border:1px solid var(--accent-primary);border-radius:4px;outline:none;box-shadow:0 4px 12px rgba(0,0,0,0.2);box-sizing:border-box;"
            ),
        )?;
        p.stage_mount.append_child(&input)?;

        let finished = Rc::new(Cell::new(false));
        let mut listeners = Vec::new();
        for ev_name in ["pointerdown", "mousedown", "click", "dblclick"] {
            listeners.push(Listener::attach(input.as_ref(), ev_name, |e: Event| {
                e.stop_propagation();
                Ok(())
            })?);
        }

        let wx = p.wx;
        let wy = p.wy;
        listeners.push(Listener::attach(input.as_ref(), "keydown", {
            let input = input.clone();
            let finished = Rc::clone(&finished);
            let on_commit = Rc::clone(&p.on_commit);
            let on_cancel = Rc::clone(&p.on_cancel);
            let text_id = p.text_id.clone();
            move |e: Event| {
                e.stop_propagation();
                let Ok(ke) = e.dyn_into::<KeyboardEvent>() else {
                    return Ok(());
                };
                match ke.key().as_str() {
                    "Enter" => {
                        ke.prevent_default();
                        finish_text_editor(
                            &finished, &input, &text_id, wx, wy, &on_commit, &on_cancel,
                        );
                    }
                    "Escape" => {
                        ke.prevent_default();
                        if !finished.replace(true) {
                            on_cancel();
                        }
                    }
                    _ => {}
                }
                Ok(())
            }
        })?);

        listeners.push(Listener::attach(input.as_ref(), "blur", {
            let input = input.clone();
            let finished = Rc::clone(&finished);
            let on_commit = Rc::clone(&p.on_commit);
            let on_cancel = Rc::clone(&p.on_cancel);
            let text_id = p.text_id;
            move |_: Event| {
                finish_text_editor(&finished, &input, &text_id, wx, wy, &on_commit, &on_cancel);
                Ok(())
            }
        })?);

        let focus_el = input.clone();
        let raf = Closure::once(move || {
            let _ = focus_el.focus();
            focus_el.select();
        });
        let _ = p.win.request_animation_frame(raf.as_ref().unchecked_ref());
        raf.forget();

        Ok(Self {
            input,
            finished,
            _listeners: listeners,
        })
    }
}

fn finish_text_editor(
    finished: &Rc<Cell<bool>>,
    input: &HtmlInputElement,
    text_id: &Option<String>,
    wx: f64,
    wy: f64,
    on_commit: &TextCommitCb,
    on_cancel: &Rc<dyn Fn()>,
) {
    if !finished.replace(true) {
        let val = input.value();
        if val.trim().is_empty() {
            on_cancel();
        } else {
            on_commit(text_id.clone(), wx, wy, val);
        }
    }
}

impl Drop for TextEditorOverlay {
    fn drop(&mut self) {
        self.finished.set(true);
        self.input.remove();
    }
}

impl DomShell {
    pub fn open_element_picker(
        &mut self,
        atom_id: Option<AtomId>,
        current_el: &str,
    ) -> Result<(), JsValue> {
        self.close_all_overlays();
        let symbols: Vec<String> = ELEMENTS.iter().map(|e| e.symbol.to_owned()).collect();
        let names: Vec<String> = ELEMENTS.iter().map(|e| e.name.to_owned()).collect();
        let on_sel = Rc::clone(&self.actions.on_element_select);
        let on_close = Rc::clone(&self.actions.on_close_overlays);
        let sel_cb = Closure::wrap(Box::new(move |sym: JsValue| {
            if let Some(s) = sym.as_string() {
                on_sel(&s, atom_id);
            }
        }) as Box<dyn FnMut(JsValue)>);
        let close_cb = Closure::wrap(Box::new(move || {
            on_close();
        }) as Box<dyn FnMut()>);
        let sel_fn: SelectElement = sel_cb
            .as_ref()
            .unchecked_ref::<Function>()
            .clone()
            .unchecked_into();
        let close_fn: ClosePicker = close_cb
            .as_ref()
            .unchecked_ref::<Function>()
            .clone()
            .unchecked_into();
        sel_cb.forget();
        close_cb.forget();

        let body = self
            .doc
            .body()
            .ok_or_else(|| JsValue::from_str("Missing document body"))?;
        let picker = ElementPicker::new(&body, symbols, names, sel_fn, close_fn)?;
        picker.highlight(current_el);
        self.element_picker = Some(picker);
        Ok(())
    }

    pub fn open_ring_templates(
        &mut self,
        target_x: Option<f64>,
        target_y: Option<f64>,
    ) -> Result<(), JsValue> {
        self.close_all_overlays();
        let on_sel = Rc::clone(&self.actions.on_template_select);
        let on_close = Rc::clone(&self.actions.on_close_overlays);
        let overlay = RingTemplateOverlay::open(
            Rc::new(move |name| on_sel(&name, target_x, target_y)),
            on_close,
        )?;
        self.ring_dialog = Some(overlay);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_context_menu(
        &mut self,
        session: &DrawerSession,
        atom_id: Option<AtomId>,
        bond_id: Option<BondId>,
        wx: f64,
        wy: f64,
        client_x: f64,
        client_y: f64,
    ) -> Result<(), JsValue> {
        self.close_all_overlays();
        let overlay = ContextMenuOverlay::open(ContextMenuParams {
            doc: &self.doc,
            win: &self.win,
            session,
            atom_id,
            bond_id,
            wx,
            wy,
            client_x,
            client_y,
            on_atom_action: Rc::clone(&self.actions.on_atom_context_action),
            on_label_commit: Rc::clone(&self.actions.on_label_commit),
            on_bond_style: Rc::clone(&self.actions.on_bond_style),
            on_canvas_action: Rc::clone(&self.actions.on_canvas_context_action),
            on_close: Rc::clone(&self.actions.on_close_overlays),
        })?;
        self.context_menu = Some(overlay);
        Ok(())
    }

    pub fn close_text_editor(&mut self) {
        self.text_editor.take();
    }

    pub fn close_all_overlays(&mut self) {
        self.element_picker.take();
        self.ring_dialog.take();
        self.context_menu.take();
        self.text_editor.take();
        let _ = self.copy_menu.style().set_property("display", "none");
        let _ = self.copy_btn.set_attribute("aria-expanded", "false");
        let _ = self.import_dialog.style().set_property("display", "none");
        let _ = self.help_backdrop.style().set_property("display", "none");
        let _ = self.help_modal.style().set_property("display", "none");
        let _ = self.settings_panel.style().set_property("display", "none");
        let _ = self.text_panel.style().set_property("display", "none");
        if let Ok(mut ov) = self.nav_overflow.try_borrow_mut() {
            ov.close_menu();
        }
    }

    pub fn fulfill_pending_overlay(&mut self, session: &mut DrawerSession) -> Result<(), JsValue> {
        let req = std::mem::replace(&mut session.pending_overlay, OverlayRequest::None);
        match req {
            OverlayRequest::None => {}
            OverlayRequest::CloseAll => self.close_all_overlays(),
            OverlayRequest::ElementPicker { atom_id } => {
                let current_el = atom_id
                    .and_then(|id| session.scene.atoms.iter().find(|a| a.id == id))
                    .map(|a| a.element.as_str())
                    .or_else(|| session.active_tool.strip_prefix("atom-"))
                    .unwrap_or("C");
                self.open_element_picker(atom_id, current_el)?;
            }
            OverlayRequest::RingTemplates { x, y } => {
                self.open_ring_templates(x, y)?;
            }
            OverlayRequest::ContextMenu {
                atom_id,
                bond_id,
                wx,
                wy,
                client_x,
                client_y,
            } => {
                let (ox, oy) = self.stage_offset();
                self.open_context_menu(
                    session,
                    atom_id,
                    bond_id,
                    wx,
                    wy,
                    ox + client_x,
                    oy + client_y,
                )?;
            }
            OverlayRequest::TextEditor { text_id, wx, wy } => {
                self.close_all_overlays();
                let initial = text_id
                    .as_deref()
                    .and_then(|id| session.scene.texts.iter().find(|t| t.id == id))
                    .map(|t| t.content.as_str())
                    .unwrap_or("")
                    .to_owned();
                let scr = session.camera.world_to_screen(wx, wy);
                session.active_editing_text_id = text_id.clone();
                let overlay = TextEditorOverlay::open(TextEditorParams {
                    doc: &self.doc,
                    win: &self.win,
                    stage_mount: &self.stage_mount,
                    text_id,
                    wx,
                    wy,
                    sx: scr.x,
                    sy: scr.y,
                    max_w: session.camera.width,
                    max_h: session.camera.height,
                    initial: &initial,
                    on_commit: Rc::clone(&self.actions.on_text_commit),
                    on_cancel: Rc::clone(&self.actions.on_text_cancel),
                })?;
                self.text_editor = Some(overlay);
            }
        }
        Ok(())
    }

    pub fn set_export_feedback(&self, _fmt: Option<&str>, _act: Option<&str>) {}

    pub fn show_toast(&self, message: &str) {
        show_toast(&self.doc, &self.win, message);
    }

    pub fn handle_export(
        &self,
        session: &mut DrawerSession,
        mol_id: Option<String>,
        fmt: &str,
        act: &str,
    ) -> bool {
        let is_dark = session.theme_registry.active().is_dark;
        let bond_color = session.theme_registry.active().canvas.bond.clone();
        let bg_color = session.theme_registry.active().canvas.bg.clone();
        let cache = self.ensure_cache_browser(session);
        let only = mol_id.as_deref();

        let sel_atoms: HashSet<AtomId> = session.selected_atom_ids.iter().copied().collect();
        let sel_texts: HashSet<String> = session.selected_text_ids.iter().cloned().collect();
        let sel_arrows: HashSet<String> = session.selected_arrow_ids.iter().cloned().collect();
        let sel_rects: HashSet<String> = session.selected_rect_ids.iter().cloned().collect();
        let scope = if let Some(mid) = only {
            ExportScope::Molecule(mid)
        } else if !sel_atoms.is_empty()
            || !sel_texts.is_empty()
            || !sel_arrows.is_empty()
            || !sel_rects.is_empty()
        {
            ExportScope::Selection {
                atom_ids: &sel_atoms,
                text_ids: &sel_texts,
            }
        } else {
            ExportScope::All
        };

        let (atoms, mols, mut annots) = count_scene_scope(&session.scene, scope);
        if matches!(scope, ExportScope::Selection { .. }) {
            annots += sel_arrows.len() + sel_rects.len();
        }

        let exported = match fmt {
            "svg" => {
                let svg = export_scene_svg_with_shapes_stereo_and_style(
                    &session.scene,
                    &cache,
                    is_dark,
                    &bond_color,
                    &bg_color,
                    scope,
                    &sel_arrows,
                    &sel_rects,
                    session.show_stereo_labels,
                    &session.style,
                );
                let toast = format_copy_toast("Copied", atoms, mols, annots, "SVG");
                self.deliver_text_export(
                    act,
                    &toast,
                    "snapdraw-structure.svg",
                    "image/svg+xml",
                    &svg,
                );
                true
            }
            "png" => {
                let svg = export_scene_png_svg_with_shapes_stereo_and_style(
                    &session.scene,
                    &cache,
                    scope,
                    &sel_arrows,
                    &sel_rects,
                    session.show_stereo_labels,
                    &session.style,
                );
                let toast = format_copy_toast("Copied", atoms, mols, annots, "PNG");
                export_svg_as_png(
                    &self.win,
                    &self.doc,
                    &svg,
                    "snapdraw-structure.png",
                    act == "copy",
                    &toast,
                );
                true
            }
            "mol" => {
                if atoms == 0 {
                    false
                } else {
                    let mol = export_scene_mol_v2000_scoped(&session.scene, scope);
                    let toast = format_copy_toast("Copied", atoms, mols, annots, "MOL");
                    self.deliver_text_export(
                        act,
                        &toast,
                        "snapdraw-structure.mol",
                        "chemical/x-mdl-molfile",
                        &mol,
                    );
                    true
                }
            }
            "smiles" => {
                if atoms == 0 {
                    false
                } else {
                    let smiles = export_scene_smiles_scoped(&session.scene, scope);
                    if smiles.is_empty() {
                        false
                    } else {
                        let toast = format_copy_toast("Copied", atoms, mols, annots, "SMILES");
                        self.deliver_text_export(
                            act,
                            &toast,
                            "snapdraw-structure.smi",
                            "chemical/x-daylight-smiles",
                            &smiles,
                        );
                        true
                    }
                }
            }
            "cdxml" => {
                if let Ok(cdxml) = export_scene_cdxml_scoped(
                    &session.scene,
                    scope,
                    Some(&sel_arrows),
                    Some(&sel_rects),
                ) {
                    let toast = format_copy_toast("Copied", atoms, mols, annots, "CDXML");
                    self.deliver_text_export(
                        act,
                        &toast,
                        "snapdraw-structure.cdxml",
                        "chemical/x-cdxml",
                        &cdxml,
                    );
                    true
                } else {
                    false
                }
            }
            "sdf" => {
                if atoms == 0 {
                    false
                } else {
                    let sdf = export_scene_sdf_scoped(&session.scene, scope);
                    if !sdf.is_empty() {
                        let toast = format_copy_toast("Copied", atoms, mols, annots, "SDF");
                        self.deliver_text_export(
                            act,
                            &toast,
                            "snapdraw-structures.sdf",
                            "chemical/x-mdl-sdfile",
                            &sdf,
                        );
                        true
                    } else {
                        false
                    }
                }
            }
            _ => {
                if let Ok(v3) = scene_to_v3_json(&session.scene) {
                    let toast = format_copy_toast("Copied", atoms, mols, annots, "SnapDraw JSON");
                    self.deliver_text_export(
                        act,
                        &toast,
                        "snapdraw-scene.snapdraw",
                        "application/json",
                        &v3,
                    );
                    true
                } else {
                    false
                }
            }
        };
        if exported {
            self.set_export_feedback(Some(fmt), Some(act));
        }
        exported
    }

    fn deliver_text_export(
        &self,
        act: &str,
        copied_toast: &str,
        filename: &str,
        mime: &str,
        content: &str,
    ) {
        if act == "copy" {
            copy_text_to_clipboard(&self.win, &self.doc, content);
            show_toast(&self.doc, &self.win, copied_toast);
        } else {
            download_text_file(&self.win, &self.doc, filename, mime, content);
            show_toast(&self.doc, &self.win, &format!("Saved {filename}"));
        }
    }
}
