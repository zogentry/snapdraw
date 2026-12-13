use super::helpers::set_import_error_state;
use super::{DomActions, ImportAutoCb};
use crate::session::DrawerSession;
use serde_json::json;
use snapdraw_ui_primitives::ui::components::web::{append_segment_control, build_switch};
use snapdraw_ui_primitives::ui::components::{
    button_classes, input_classes, segment_control_btn_classes, ButtonIntent, ButtonSize,
    ButtonVariant, InputIntent, InputSize, SETTINGS_POPOVER_CLASS, UI_LABEL_CLASS,
    UI_LABEL_TEXT_SM_CLASS,
};
use snapdraw_ui_primitives::ui::icons::{render_svg_class, ICON_GEAR};
use snapdraw_web_ui::dom_listener::Listener;
use std::rc::Rc;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{
    Document, Element, Event, FileReader, HtmlButtonElement, HtmlElement, HtmlInputElement,
    HtmlOptionElement, HtmlSelectElement, HtmlTextAreaElement, Window,
};

pub(super) struct ImportDialogDom {
    pub import_dialog: HtmlElement,
    pub import_close_btn: HtmlButtonElement,
    pub import_file_input: HtmlInputElement,
    pub import_textarea: HtmlTextAreaElement,
    pub import_error: Element,
    pub import_submit_btn: HtmlButtonElement,
}

pub(super) struct SettingsDom {
    pub settings_panel: HtmlElement,
    pub settings_tab_btns: Vec<HtmlButtonElement>,
    pub pane_atoms: HtmlElement,
    pub pane_bonds: HtmlElement,
    pub pane_arrows: HtmlElement,
    pub set_atom_size: HtmlInputElement,
    pub set_atom_size_val: Element,
    pub set_label_clearance: HtmlInputElement,
    pub set_label_clearance_val: Element,
    pub set_label_weight: HtmlInputElement,
    pub set_label_weight_val: Element,
    pub set_use_cpk: HtmlInputElement,
    pub set_bond_thick: HtmlInputElement,
    pub set_bond_thick_val: Element,
    pub set_bond_spacing: HtmlInputElement,
    pub set_bond_spacing_val: Element,
    pub set_bond_wedge: HtmlInputElement,
    pub set_bond_wedge_val: Element,
    pub set_pi_short: HtmlInputElement,
    pub set_pi_short_val: Element,
    pub set_bond_len: HtmlInputElement,
    pub set_bond_len_val: Element,
    pub set_arrow_len: HtmlInputElement,
    pub set_arrow_len_val: Element,
    pub arrow_head_btns: Vec<HtmlButtonElement>,
    pub set_show_stereo: HtmlInputElement,
}

pub(super) struct TextPanelDom {
    pub text_panel: HtmlElement,
    pub text_panel_close_btn: HtmlButtonElement,
    pub text_panel_content: HtmlInputElement,
    pub text_panel_size: HtmlInputElement,
    pub text_panel_family: HtmlSelectElement,
    pub text_panel_color: HtmlInputElement,
    pub text_panel_insert_btn: HtmlButtonElement,
}

pub(super) fn build_import_dialog(
    doc: &Document,
    card: &Element,
) -> Result<ImportDialogDom, JsValue> {
    let import_dialog: HtmlElement = doc.create_element("div")?.dyn_into()?;
    import_dialog.set_attribute("data-testid", "drawer-import-dialog")?;
    import_dialog.set_attribute("role", "dialog")?;
    import_dialog.set_attribute("aria-label", "Import Chemical Structure")?;
    import_dialog
        .set_class_name("fixed inset-0 z-[100] items-center justify-center bg-black/45 p-4");
    import_dialog.set_attribute("style", "display:none;")?;
    let import_card = doc.create_element("div")?;
    import_card.set_class_name(
        "w-full max-w-[440px] bg-elevated text-foreground rounded-[5px] p-4 shadow-xl flex flex-col gap-2.5",
    );
    import_card.set_attribute("style", "border: 1px solid var(--frame-border);")?;
    let import_hdr = doc.create_element("div")?;
    import_hdr.set_class_name("flex items-center justify-between");
    let import_title = doc.create_element("strong")?;
    import_title.set_text_content(Some(
        "Import Structure (SMILES / MOL / SDF / CDXML / SnapDraw)",
    ));
    import_title.set_class_name("text-[13px] font-semibold");
    let import_close_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    import_close_btn.set_type("button");
    import_close_btn.set_title("Close import dialog");
    import_close_btn.set_attribute("data-testid", "drawer-import-close-btn")?;
    import_close_btn.set_attribute("aria-label", "Close import dialog")?;
    import_close_btn.set_class_name(&button_classes(
        ButtonVariant::Outlined,
        ButtonIntent::None,
        ButtonSize::Small,
        false,
        false,
        "",
    ));
    import_close_btn.set_text_content(Some("Close"));
    import_hdr.append_child(&import_title)?;
    import_hdr.append_child(&import_close_btn)?;
    import_card.append_child(&import_hdr)?;

    let import_file_input: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    import_file_input.set_type("file");
    import_file_input.set_accept(".mol,.sdf,.cdxml,.smi,.smiles,.snapdraw,.canvas,.json");
    import_file_input.set_attribute("data-testid", "drawer-import-file-input")?;
    import_file_input.set_class_name("text-xs text-foreground");
    import_card.append_child(&import_file_input)?;

    let import_textarea: HtmlTextAreaElement = doc.create_element("textarea")?.dyn_into()?;
    import_textarea.set_attribute("data-testid", "drawer-import-text-input")?;
    import_textarea.set_rows(6);
    import_textarea.set_placeholder("Paste SMILES (e.g. Cn1cnc2c1c(=O)n(C)c(=O)n2C), CXSMILES, MDL V2000/V3000 MOL, SDF, CDXML, or SnapDraw v3 JSON...");
    import_textarea.set_class_name(
        "focus-custom w-full p-2 rounded-[3px] bg-surface text-foreground font-mono text-xs resize-y",
    );
    import_textarea.set_attribute("style", "border: 1px solid var(--frame-border);")?;
    import_card.append_child(&import_textarea)?;

    let import_error = doc.create_element("div")?;
    import_error.set_attribute("data-testid", "drawer-import-error")?;
    import_error.set_class_name("text-xs");
    import_error.set_attribute("style", "display:none;color:var(--accent-error);")?;
    import_card.append_child(&import_error)?;

    let import_footer = doc.create_element("div")?;
    import_footer.set_class_name("flex justify-end gap-2");
    let import_submit_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    import_submit_btn.set_type("button");
    import_submit_btn.set_title("Parse and place structure");
    import_submit_btn.set_attribute("data-testid", "drawer-import-submit-btn")?;
    import_submit_btn.set_attribute("aria-label", "Parse and place structure")?;
    import_submit_btn.set_class_name(&button_classes(
        ButtonVariant::Filled,
        ButtonIntent::Accent,
        ButtonSize::Default,
        false,
        false,
        "px-3.5 font-semibold",
    ));
    import_submit_btn.set_text_content(Some("Import"));
    import_footer.append_child(&import_submit_btn)?;
    import_card.append_child(&import_footer)?;
    import_dialog.append_child(&import_card)?;
    card.append_child(&import_dialog)?;

    Ok(ImportDialogDom {
        import_dialog,
        import_close_btn,
        import_file_input,
        import_textarea,
        import_error,
        import_submit_btn,
    })
}

pub(super) fn wire_import_listeners(
    dom: &ImportDialogDom,
    open_btn: &HtmlButtonElement,
    on_import_auto: &ImportAutoCb,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    listeners.push(Listener::attach(open_btn.as_ref(), "click", {
        let dlg = dom.import_dialog.clone();
        let err = dom.import_error.clone();
        let ta = dom.import_textarea.clone();
        move |_: Event| {
            set_import_error_state(&err, None);
            dlg.style().set_property("display", "flex")?;
            let _ = ta.focus();
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(dom.import_close_btn.as_ref(), "click", {
        let dlg = dom.import_dialog.clone();
        move |_: Event| {
            dlg.style().set_property("display", "none")?;
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(dom.import_dialog.as_ref(), "click", {
        let dlg = dom.import_dialog.clone();
        move |e: Event| {
            if e.target().as_ref() == Some(dlg.as_ref()) {
                dlg.style().set_property("display", "none")?;
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(
        dom.import_submit_btn.as_ref(),
        "click",
        {
            let dlg = dom.import_dialog.clone();
            let ta = dom.import_textarea.clone();
            let err = dom.import_error.clone();
            let cb = Rc::clone(on_import_auto);
            move |_: Event| {
                let raw = ta.value();
                match cb(&raw, None, false) {
                    Ok(_) => {
                        set_import_error_state(&err, None);
                        ta.set_value("");
                        dlg.style().set_property("display", "none")?;
                    }
                    Err(msg) => set_import_error_state(&err, Some(&msg)),
                }
                Ok(())
            }
        },
    )?);
    listeners.push(Listener::attach(
        dom.import_file_input.as_ref(),
        "change",
        {
            let inp = dom.import_file_input.clone();
            let dlg = dom.import_dialog.clone();
            let err = dom.import_error.clone();
            let cb = Rc::clone(on_import_auto);
            move |_: Event| {
                handle_import_file_change(&inp, &dlg, &err, &cb)?;
                Ok(())
            }
        },
    )?);
    Ok(())
}

fn handle_import_file_change(
    inp: &HtmlInputElement,
    dlg: &HtmlElement,
    err: &Element,
    cb: &ImportAutoCb,
) -> Result<(), JsValue> {
    if let Some(file) = inp.files().and_then(|files| files.get(0)) {
        let fname = file.name();
        let reader = FileReader::new()?;
        let r_clone = reader.clone();
        let import_cb = Rc::clone(cb);
        let dlg_c = dlg.clone();
        let err_c = err.clone();
        let on_load = Closure::once(move |_: Event| {
            if let Some(text) = r_clone.result().ok().and_then(|res| res.as_string()) {
                match import_cb(&text, Some(&fname), false) {
                    Ok(_) => {
                        set_import_error_state(&err_c, None);
                        let _ = dlg_c.style().set_property("display", "none");
                    }
                    Err(msg) => set_import_error_state(&err_c, Some(&msg)),
                }
            }
        });
        reader.set_onload(Some(on_load.as_ref().unchecked_ref()));
        on_load.forget();
        reader.read_as_text(&file)?;
    }
    inp.set_value("");
    Ok(())
}

pub(super) fn build_settings_panel(
    doc: &Document,
    body: &Element,
    session: &DrawerSession,
) -> Result<SettingsDom, JsValue> {
    let settings_panel: HtmlElement = doc.create_element("div")?.dyn_into()?;
    settings_panel.set_attribute("data-testid", "drawer-settings-panel")?;
    settings_panel.set_attribute("role", "dialog")?;
    settings_panel.set_attribute("aria-label", "Editor Settings")?;
    settings_panel.set_class_name(SETTINGS_POPOVER_CLASS);
    settings_panel.set_attribute(
        "style",
        "display: none; top: 0px; left: 0px; border: 1px solid var(--frame-border);",
    )?;

    let set_hdr = doc.create_element("div")?;
    set_hdr.set_class_name("flex items-center gap-2 mb-3 pb-2 border-b border-default");
    set_hdr.set_inner_html(&render_svg_class(
        ICON_GEAR,
        "w-4 h-4 text-muted-foreground",
    ));
    let set_title = doc.create_element("span")?;
    set_title.set_class_name("text-sm font-semibold text-foreground");
    set_title.set_text_content(Some("Editor Settings"));
    set_hdr.append_child(&set_title)?;
    settings_panel.append_child(&set_hdr)?;

    let (_set_tabs_wrap, settings_tab_btns) = append_segment_control(
        doc,
        &settings_panel,
        &[
            ("settings-tab-atoms", "Atoms"),
            ("settings-tab-bonds", "Bonds"),
            ("settings-tab-arrows", "Arrows"),
        ],
        0,
        "w-full mb-3",
    )
    .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let pane_atoms: HtmlElement = doc.create_element("div")?.dyn_into()?;
    pane_atoms.set_class_name("p-4 space-y-4");
    let pane_bonds: HtmlElement = doc.create_element("div")?.dyn_into()?;
    pane_bonds.set_class_name("p-4 space-y-4");
    pane_bonds.set_attribute("style", "display: none;")?;
    let pane_arrows: HtmlElement = doc.create_element("div")?.dyn_into()?;
    pane_arrows.set_class_name("p-4 space-y-4");
    pane_arrows.set_attribute("style", "display: none;")?;

    let (set_atom_size, set_atom_size_val) = make_ts_slider(
        doc,
        &pane_atoms,
        SliderSpec {
            for_id: Some("atom-font-size"),
            label: "Atom Font Size",
            test_id: "settings-atom-font-size",
            min: "10",
            max: "24",
            step: "0.5",
            val: "15.6",
            val_txt: "15.6px",
            helper: None,
        },
    )?;
    let (set_label_clearance, set_label_clearance_val) = make_ts_slider(
        doc,
        &pane_atoms,
        SliderSpec {
            for_id: Some("label-padding"),
            label: "Heteroatom Padding",
            test_id: "settings-label-clearance",
            min: "2",
            max: "4",
            step: "0.2",
            val: "2.6",
            val_txt: "2.6px",
            helper: Some("Bond clearance around atom labels (N, O, S, etc.)"),
        },
    )?;
    let (set_label_weight, set_label_weight_val) = make_ts_slider(
        doc,
        &pane_atoms,
        SliderSpec {
            for_id: None,
            label: "Label Weight",
            test_id: "settings-label-weight",
            min: "0",
            max: "3",
            step: "1",
            val: "2",
            val_txt: "Semibold",
            helper: None,
        },
    )?;
    let set_use_cpk = make_ts_switch_row(
        doc,
        &pane_atoms,
        "cpk-colors",
        "Element Colors (CPK)",
        "settings-use-cpk",
        session.style.use_cpk_colors,
        "Show atoms in element-specific colors (e.g., oxygen=red, nitrogen=blue)",
    )?;
    let set_show_stereo = make_ts_switch_row(
        doc,
        &pane_atoms,
        "stereo-labels",
        "Stereocenter Labels",
        "settings-show-stereo",
        session.show_stereo_labels,
        "Show R/S configuration labels at chiral centers",
    )?;

    let (set_bond_thick, set_bond_thick_val) = make_ts_slider(
        doc,
        &pane_bonds,
        SliderSpec {
            for_id: Some("bond-thickness"),
            label: "Bond Thickness",
            test_id: "settings-bond-thickness",
            min: "1",
            max: "3",
            step: "0.2",
            val: "2.2",
            val_txt: "2.2px",
            helper: None,
        },
    )?;
    let (set_bond_spacing, set_bond_spacing_val) = make_ts_slider(
        doc,
        &pane_bonds,
        SliderSpec {
            for_id: Some("bond-spacing"),
            label: "Double/Triple Bond Spacing",
            test_id: "settings-bond-spacing",
            min: "3",
            max: "10",
            step: "0.5",
            val: "6",
            val_txt: "6px",
            helper: None,
        },
    )?;
    let (set_bond_wedge, set_bond_wedge_val) = make_ts_slider(
        doc,
        &pane_bonds,
        SliderSpec {
            for_id: Some("bond-wedge"),
            label: "Wedge Bond Width",
            test_id: "settings-bond-wedge",
            min: "4",
            max: "12",
            step: "0.5",
            val: "5",
            val_txt: "5px",
            helper: None,
        },
    )?;
    let (set_pi_short, set_pi_short_val) = make_ts_slider(
        doc,
        &pane_bonds,
        SliderSpec {
            for_id: Some("bond-shortening"),
            label: "Pi Bond Shortening",
            test_id: "settings-double-shortening",
            min: "0.1",
            max: "0.5",
            step: "0.05",
            val: "0.35",
            val_txt: "35%",
            helper: None,
        },
    )?;
    let (set_bond_len, set_bond_len_val) = make_ts_slider(
        doc,
        &pane_bonds,
        SliderSpec {
            for_id: Some("bond-length"),
            label: "Default Bond Length",
            test_id: "settings-bond-length",
            min: "15",
            max: "40",
            step: "1",
            val: "27",
            val_txt: "27px",
            helper: None,
        },
    )?;
    let bonds_footer = doc.create_element("p")?;
    bonds_footer.set_class_name("text-xs text-muted pt-2");
    bonds_footer.set_text_content(Some(
        "Adjust bond rendering properties. Changes apply immediately to the canvas.",
    ));
    pane_bonds.append_child(&bonds_footer)?;

    let (set_arrow_len, set_arrow_len_val, arrow_head_btns) =
        populate_arrows_pane(doc, &pane_arrows)?;

    settings_panel.append_child(&pane_atoms)?;
    settings_panel.append_child(&pane_bonds)?;
    settings_panel.append_child(&pane_arrows)?;
    body.append_child(&settings_panel)?;

    Ok(SettingsDom {
        settings_panel,
        settings_tab_btns,
        pane_atoms,
        pane_bonds,
        pane_arrows,
        set_atom_size,
        set_atom_size_val,
        set_label_clearance,
        set_label_clearance_val,
        set_label_weight,
        set_label_weight_val,
        set_use_cpk,
        set_bond_thick,
        set_bond_thick_val,
        set_bond_spacing,
        set_bond_spacing_val,
        set_bond_wedge,
        set_bond_wedge_val,
        set_pi_short,
        set_pi_short_val,
        set_bond_len,
        set_bond_len_val,
        set_arrow_len,
        set_arrow_len_val,
        arrow_head_btns,
        set_show_stereo,
    })
}

fn populate_arrows_pane(
    doc: &Document,
    pane_arrows: &HtmlElement,
) -> Result<(HtmlInputElement, Element, Vec<HtmlButtonElement>), JsValue> {
    let (set_arrow_len, set_arrow_len_val) = make_ts_slider(
        doc,
        pane_arrows,
        SliderSpec {
            for_id: Some("arrow-length"),
            label: "Default Arrow Length",
            test_id: "settings-arrow-length",
            min: "50",
            max: "200",
            step: "10",
            val: "90",
            val_txt: "90px",
            helper: None,
        },
    )?;
    let head_wrap = doc.create_element("div")?;
    head_wrap.set_class_name("space-y-2");
    let head_lbl = doc.create_element("label")?;
    head_lbl.set_class_name(UI_LABEL_TEXT_SM_CLASS);
    head_lbl.set_text_content(Some("Arrowhead Size"));
    head_wrap.append_child(&head_lbl)?;
    let (_arrow_head_wrap, arrow_head_btns) = append_segment_control(
        doc,
        &head_wrap,
        &[
            ("settings-arrow-head-small", "Small"),
            ("settings-arrow-head-medium", "Medium"),
            ("settings-arrow-head-large", "Large"),
        ],
        1,
        "w-full",
    )
    .map_err(|e| JsValue::from_str(&e.to_string()))?;
    pane_arrows.append_child(&head_wrap)?;

    let arrow_color_wrap = doc.create_element("div")?;
    arrow_color_wrap.set_class_name("space-y-2");
    let arrow_color_lbl = doc.create_element("label")?;
    arrow_color_lbl.set_class_name(UI_LABEL_TEXT_SM_CLASS);
    arrow_color_lbl.set_text_content(Some("Arrow Color"));
    let arrow_color_card = doc.create_element("div")?;
    arrow_color_card.set_class_name("p-3 bg-elevated rounded border border-default");
    let arrow_color_p = doc.create_element("p")?;
    arrow_color_p.set_class_name("text-sm text-foreground-muted");
    arrow_color_p.set_text_content(Some(
        "Arrows automatically match bond colors from the editor theme (bond_stroke_color property)",
    ));
    arrow_color_card.append_child(&arrow_color_p)?;
    arrow_color_wrap.append_child(&arrow_color_lbl)?;
    arrow_color_wrap.append_child(&arrow_color_card)?;
    pane_arrows.append_child(&arrow_color_wrap)?;

    let arrows_footer = doc.create_element("p")?;
    arrows_footer.set_class_name("text-xs text-muted pt-2");
    arrows_footer.set_text_content(Some(
        "Set default arrow properties for new arrows. Arrow colors automatically match bond colors based on the current theme.",
    ));
    pane_arrows.append_child(&arrows_footer)?;
    Ok((set_arrow_len, set_arrow_len_val, arrow_head_btns))
}

struct SliderSpec<'a> {
    for_id: Option<&'a str>,
    label: &'a str,
    test_id: &'a str,
    min: &'a str,
    max: &'a str,
    step: &'a str,
    val: &'a str,
    val_txt: &'a str,
    helper: Option<&'a str>,
}

fn make_ts_slider(
    doc: &Document,
    parent: &HtmlElement,
    s: SliderSpec<'_>,
) -> Result<(HtmlInputElement, Element), JsValue> {
    let wrap = doc.create_element("div")?;
    wrap.set_class_name("space-y-2");
    let top = doc.create_element("div")?;
    top.set_class_name("flex items-center justify-between");
    let lbl = doc.create_element("label")?;
    if let Some(id_val) = s.for_id {
        lbl.set_attribute("for", id_val)?;
    }
    lbl.set_class_name(UI_LABEL_TEXT_SM_CLASS);
    lbl.set_text_content(Some(s.label));
    let val_el = doc.create_element("span")?;
    val_el.set_class_name("text-xs text-muted");
    val_el.set_text_content(Some(s.val_txt));
    top.append_child(&lbl)?;
    top.append_child(&val_el)?;
    let inp: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    inp.set_type("range");
    if let Some(id_val) = s.for_id {
        inp.set_id(id_val);
    }
    inp.set_min(s.min);
    inp.set_max(s.max);
    inp.set_step(s.step);
    inp.set_value(s.val);
    inp.set_attribute("data-testid", s.test_id)?;
    inp.set_attribute("aria-label", s.label)?;
    inp.set_class_name("w-full");
    wrap.append_child(&top)?;
    wrap.append_child(&inp)?;
    if let Some(help_str) = s.helper {
        let p = doc.create_element("p")?;
        p.set_class_name("text-xs text-muted");
        p.set_text_content(Some(help_str));
        wrap.append_child(&p)?;
    }
    parent.append_child(&wrap)?;
    Ok((inp, val_el))
}

fn make_ts_switch_row(
    doc: &Document,
    parent: &HtmlElement,
    id: &str,
    label: &str,
    test_id: &str,
    checked: bool,
    helper: &str,
) -> Result<HtmlInputElement, JsValue> {
    let group = doc.create_element("div")?;
    group.set_class_name("space-y-3");
    let row = doc.create_element("div")?;
    row.set_class_name("flex items-center justify-between");
    let lbl = doc.create_element("label")?;
    lbl.set_attribute("for", id)?;
    lbl.set_class_name(&format!(
        "{UI_LABEL_CLASS} flex items-center gap-2 cursor-pointer"
    ));
    let span = doc.create_element("span")?;
    span.set_class_name("text-sm");
    span.set_text_content(Some(label));
    lbl.append_child(&span)?;
    let (switch_el, chk) = build_switch(doc, Some(id), Some(test_id), label, checked)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    row.append_child(&lbl)?;
    row.append_child(&switch_el)?;
    let p = doc.create_element("p")?;
    p.set_class_name("text-xs text-muted");
    p.set_text_content(Some(helper));
    group.append_child(&row)?;
    group.append_child(&p)?;
    parent.append_child(&group)?;
    Ok(chk)
}

pub(super) fn wire_settings_listeners(
    dom: &SettingsDom,
    settings_btn: &HtmlButtonElement,
    actions: &DomActions,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    for ev_name in ["click", "pointerdown"] {
        listeners.push(Listener::attach(
            dom.settings_panel.as_ref(),
            ev_name,
            |e: Event| {
                e.stop_propagation();
                Ok(())
            },
        )?);
    }
    listeners.push(Listener::attach(settings_btn.as_ref(), "click", {
        let cb = Rc::clone(&actions.on_toggle_settings);
        move |e: Event| {
            e.stop_propagation();
            cb(None);
            Ok(())
        }
    })?);

    let panes = [
        dom.pane_atoms.clone(),
        dom.pane_bonds.clone(),
        dom.pane_arrows.clone(),
    ];
    let last_tab = dom.settings_tab_btns.len().saturating_sub(1);
    for idx in 0..dom.settings_tab_btns.len() {
        let panes_c = panes.clone();
        let btns_c = dom.settings_tab_btns.clone();
        listeners.push(Listener::attach(
            dom.settings_tab_btns[idx].as_ref(),
            "click",
            move |_: Event| {
                for j in 0..btns_c.len() {
                    let active = j == idx;
                    let _ = panes_c[j]
                        .style()
                        .set_property("display", if active { "block" } else { "none" });
                    let _ = btns_c[j]
                        .set_attribute("aria-pressed", if active { "true" } else { "false" });
                    btns_c[j].set_class_name(&segment_control_btn_classes(
                        active,
                        j == last_tab,
                        false,
                    ));
                }
                Ok(())
            },
        )?);
    }

    for (inp, key) in [
        (&dom.set_atom_size, "atomFontSizePx"),
        (&dom.set_label_clearance, "labelClearancePx"),
        (&dom.set_bond_thick, "bondThicknessPx"),
        (&dom.set_bond_spacing, "bondSpacingPx"),
        (&dom.set_bond_wedge, "bondWedgePx"),
        (&dom.set_pi_short, "doubleBondShortening"),
        (&dom.set_bond_len, "bondLengthPx"),
        (&dom.set_arrow_len, "arrowLengthPx"),
    ] {
        let inp_c = inp.clone();
        let cb = Rc::clone(&actions.on_update_style);
        listeners.push(Listener::attach(inp.as_ref(), "input", move |_: Event| {
            if let Ok(v) = inp_c.value().parse::<f64>() {
                let mut map = serde_json::Map::new();
                map.insert(key.to_owned(), json!(v));
                cb(serde_json::Value::Object(map));
            }
            Ok(())
        })?);
    }
    listeners.push(Listener::attach(dom.set_label_weight.as_ref(), "input", {
        let inp = dom.set_label_weight.clone();
        let cb = Rc::clone(&actions.on_update_style);
        move |_: Event| {
            const WEIGHT_VALUES: [u64; 4] = [400, 500, 600, 700];
            if let Ok(idx) = inp.value().parse::<usize>() {
                if let Some(&w) = WEIGHT_VALUES.get(idx) {
                    cb(json!({ "labelWeight": w }));
                }
            }
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(dom.set_use_cpk.as_ref(), "change", {
        let chk = dom.set_use_cpk.clone();
        let cb = Rc::clone(&actions.on_update_style);
        move |_: Event| {
            cb(json!({ "useCpkColors": chk.checked() }));
            Ok(())
        }
    })?);
    let head_vals = ["small", "medium", "large"];
    for (idx, btn) in dom.arrow_head_btns.iter().enumerate() {
        let val = head_vals[idx];
        let cb = Rc::clone(&actions.on_update_style);
        listeners.push(Listener::attach(btn.as_ref(), "click", move |_: Event| {
            cb(json!({ "arrowHeadSize": val }));
            Ok(())
        })?);
    }
    listeners.push(Listener::attach(dom.set_show_stereo.as_ref(), "change", {
        let chk = dom.set_show_stereo.clone();
        let cb = Rc::clone(&actions.on_update_style);
        move |_: Event| {
            cb(json!({ "showStereoLabels": chk.checked() }));
            Ok(())
        }
    })?);
    Ok(())
}

pub(super) fn build_text_panel(
    doc: &Document,
    win: &Window,
    card: &Element,
    session: &DrawerSession,
) -> Result<TextPanelDom, JsValue> {
    let saved_text_cfg = win
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item("snapdraw-text-settings").ok().flatten())
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
    let init_txt_size = saved_text_cfg
        .as_ref()
        .and_then(|v| v.get("fontSize").and_then(serde_json::Value::as_f64))
        .unwrap_or(session.style.text_font_size_px);
    let init_txt_fam = saved_text_cfg
        .as_ref()
        .and_then(|v| v.get("fontFamily").and_then(serde_json::Value::as_str))
        .unwrap_or(&session.style.text_font_family)
        .to_owned();
    let init_txt_col = saved_text_cfg
        .as_ref()
        .and_then(|v| v.get("color").and_then(serde_json::Value::as_str))
        .unwrap_or("")
        .to_owned();

    let text_panel: HtmlElement = doc.create_element("div")?.dyn_into()?;
    text_panel.set_attribute("data-testid", "drawer-text-panel")?;
    text_panel.set_attribute("role", "dialog")?;
    text_panel.set_attribute("aria-label", "Styled Text Annotation")?;
    text_panel.set_class_name(
        "fixed top-[120px] left-6 z-[95] w-72 max-w-[calc(100vw-32px)] bg-elevated text-foreground rounded-[5px] p-3 shadow-xl flex-col gap-2 text-xs",
    );
    text_panel.set_attribute(
        "style",
        "display:none;border: 1px solid var(--frame-border);",
    )?;
    let txt_hdr = doc.create_element("div")?;
    txt_hdr.set_class_name("flex items-center justify-between");
    let txt_title = doc.create_element("strong")?;
    txt_title.set_text_content(Some("Styled Text Annotation"));
    let text_panel_close_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    text_panel_close_btn.set_type("button");
    text_panel_close_btn.set_title("Close styled text panel");
    text_panel_close_btn.set_attribute("data-testid", "text-panel-close-btn")?;
    text_panel_close_btn.set_attribute("aria-label", "Close styled text panel")?;
    text_panel_close_btn.set_class_name(&button_classes(
        ButtonVariant::Outlined,
        ButtonIntent::None,
        ButtonSize::Small,
        false,
        false,
        "",
    ));
    text_panel_close_btn.set_text_content(Some("Close"));
    txt_hdr.append_child(&txt_title)?;
    txt_hdr.append_child(&text_panel_close_btn)?;
    text_panel.append_child(&txt_hdr)?;

    let text_panel_content: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    text_panel_content.set_type("text");
    text_panel_content.set_value("rt, 12 h");
    text_panel_content.set_attribute("data-testid", "text-panel-content")?;
    text_panel_content.set_attribute("placeholder", "Conditions / label text")?;
    text_panel_content.set_class_name(&input_classes(
        InputIntent::None,
        InputSize::Small,
        "h-[28px] text-xs",
    ));
    text_panel.append_child(&text_panel_content)?;

    let txt_row = doc.create_element("div")?;
    txt_row.set_class_name("grid gap-1.5");
    txt_row.set_attribute("style", "grid-template-columns:72px 1fr 78px;")?;
    let text_panel_size: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    text_panel_size.set_type("number");
    text_panel_size.set_min("10");
    text_panel_size.set_max("48");
    text_panel_size.set_value(&format!("{init_txt_size:.0}"));
    text_panel_size.set_attribute("data-testid", "text-panel-size")?;
    text_panel_size.set_attribute("aria-label", "Text font size")?;
    text_panel_size.set_class_name(&input_classes(
        InputIntent::None,
        InputSize::Small,
        "h-[28px] px-1.5 text-xs",
    ));
    let text_panel_family: HtmlSelectElement = doc.create_element("select")?.dyn_into()?;
    text_panel_family.set_attribute("data-testid", "text-panel-family")?;
    text_panel_family.set_attribute("aria-label", "Text font family")?;
    text_panel_family
        .set_class_name("h-[28px] px-1 rounded-[3px] bg-surface text-foreground text-[11px]");
    text_panel_family.set_attribute("style", "border: 1px solid var(--frame-border);")?;
    for (fam_val, fam_lbl) in [
        ("Inter, system-ui, -apple-system, sans-serif", "Sans"),
        ("Georgia, serif", "Serif"),
        ("ui-monospace, SFMono-Regular, Menlo, monospace", "Mono"),
    ] {
        let opt: HtmlOptionElement = doc.create_element("option")?.dyn_into()?;
        opt.set_value(fam_val);
        opt.set_text_content(Some(fam_lbl));
        text_panel_family.append_child(&opt)?;
    }
    text_panel_family.set_value(&init_txt_fam);
    let text_panel_color: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    text_panel_color.set_type("text");
    text_panel_color.set_value(&init_txt_col);
    text_panel_color.set_placeholder("Auto");
    text_panel_color.set_attribute("data-testid", "text-panel-color")?;
    text_panel_color.set_attribute("aria-label", "Text color")?;
    text_panel_color.set_class_name(&input_classes(
        InputIntent::None,
        InputSize::Small,
        "h-[28px] px-1.5 text-[11px]",
    ));
    txt_row.append_child(&text_panel_size)?;
    txt_row.append_child(&text_panel_family)?;
    txt_row.append_child(&text_panel_color)?;
    text_panel.append_child(&txt_row)?;

    let text_panel_insert_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    text_panel_insert_btn.set_type("button");
    text_panel_insert_btn.set_title("Insert styled text annotation");
    text_panel_insert_btn.set_attribute("data-testid", "text-panel-insert-btn")?;
    text_panel_insert_btn.set_attribute("aria-label", "Insert styled text annotation")?;
    text_panel_insert_btn.set_class_name(&button_classes(
        ButtonVariant::Filled,
        ButtonIntent::Accent,
        ButtonSize::Default,
        false,
        false,
        "w-full font-semibold",
    ));
    text_panel_insert_btn.set_text_content(Some("Insert Text"));
    text_panel.append_child(&text_panel_insert_btn)?;
    card.append_child(&text_panel)?;

    Ok(TextPanelDom {
        text_panel,
        text_panel_close_btn,
        text_panel_content,
        text_panel_size,
        text_panel_family,
        text_panel_color,
        text_panel_insert_btn,
    })
}

pub(super) fn wire_text_panel_listeners(
    dom: &TextPanelDom,
    win: &Window,
    actions: &DomActions,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    let save_text_settings = {
        let w = win.clone();
        let sz = dom.text_panel_size.clone();
        let fam = dom.text_panel_family.clone();
        let col = dom.text_panel_color.clone();
        let upd = Rc::clone(&actions.on_update_style);
        Rc::new(move || {
            let font_size = sz.value().parse::<f64>().unwrap_or(16.0).clamp(10.0, 48.0);
            let font_family = fam.value();
            let color_str = col.value().trim().to_owned();
            let color_val = if color_str.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::Value::String(color_str)
            };
            let payload = json!({
                "fontSize": font_size,
                "fontFamily": font_family,
                "color": color_val,
            });
            if let Ok(Some(ls)) = w.local_storage() {
                let _ = ls.set_item("snapdraw-text-settings", &payload.to_string());
            }
            upd(json!({
                "textFontSizePx": font_size,
                "textFontFamily": font_family,
                "textColor": color_val,
            }));
        })
    };
    for ev_el in [
        dom.text_panel_size.as_ref(),
        dom.text_panel_family.as_ref(),
        dom.text_panel_color.as_ref(),
    ] {
        let saver = Rc::clone(&save_text_settings);
        listeners.push(Listener::attach(ev_el, "change", move |_: Event| {
            saver();
            Ok(())
        })?);
    }
    listeners.push(Listener::attach(
        dom.text_panel_close_btn.as_ref(),
        "click",
        {
            let cb = Rc::clone(&actions.on_toggle_text_panel);
            move |_: Event| {
                cb(Some(false));
                Ok(())
            }
        },
    )?);
    listeners.push(Listener::attach(
        dom.text_panel_insert_btn.as_ref(),
        "click",
        {
            let inp = dom.text_panel_content.clone();
            let saver = Rc::clone(&save_text_settings);
            let cb = Rc::clone(&actions.on_insert_styled_text);
            move |_: Event| {
                saver();
                let txt = inp.value();
                if !txt.trim().is_empty() {
                    cb(txt);
                }
                Ok(())
            }
        },
    )?);
    Ok(())
}
