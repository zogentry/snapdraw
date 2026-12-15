use super::helpers::{apply_theme_to_document, js_point};
use super::DomShell;
use crate::help_tour::TourStep;
use crate::session::{DrawerSession, SelectionMode, StoichiometricFragmentSummary};
use js_sys::{Array, Object, Reflect};
use snapdraw_core::ghs::ghs_tooltip;
use snapdraw_core::model::{ArrowKind, AtomId, AtomNode, TextNode};
use snapdraw_core::registries::{AppMode, OverlayId};
use snapdraw_core::scene::compute_component_properties;
use snapdraw_ui_primitives::ui::components::{
    copy_dropdown_btn_classes, segment_control_btn_classes, settings_trigger_btn_classes,
};
use snapdraw_ui_primitives::ui::icons::{render_svg_class, ICON_CARET_RIGHT};
use snapdraw_web_ui::dom_listener::Listener;
use snapdraw_web_ui::drawing_tools::ToolName;
use snapdraw_web_ui::ghs_pictogram::GhsPictogramView;
use snapdraw_web_ui::molecular_info::compute_lcms_mass_entries;
use snapdraw_web_ui::transform_toolbar::{CanvasPoint, SelectionBounds};
use std::collections::HashSet;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Event, HtmlElement};

type InfoGhsKey = Option<(String, Vec<String>, Vec<String>)>;

impl DomShell {
    pub fn sync(&mut self, session: &DrawerSession) -> Result<(), JsValue> {
        apply_theme_to_document(&self.doc, session);

        self.sync_panel_visibility(session);
        self.sync_toolbar_and_zoom(session);
        self.sync_help_modal(session);
        self.sync_settings_panel(session);
        self.sync_tour_overlay(session);
        self.sync_chemistry_toolbar(session)?;

        let fragments = session.fragment_summaries();
        self.sync_project_list(session, &fragments)?;
        self.sync_role_badges(session, &fragments)?;
        self.sync_stereo_labels(session)?;
        self.sync_transform_toolbar(session)?;
        self.sync_tuning_bars(session);
        self.sync_molecular_info(session)?;

        Ok(())
    }

    fn sync_panel_visibility(&self, session: &DrawerSession) {
        let show_side = !self.minimal && session.panel_registry.is_open("project-list");
        self.sidebar_open.set(show_side);
        let table_expanded = self.table_expanded.get();
        let _ = self.sidebar_resize_handle.style().set_property(
            "display",
            if !self.minimal && show_side && !table_expanded {
                "flex"
            } else {
                "none"
            },
        );
        if let Ok(side_el) = self.sidebar_mount.clone().dyn_into::<HtmlElement>() {
            let _ = side_el
                .style()
                .set_property("display", if show_side { "flex" } else { "none" });
        }
        if let Ok(tog_el) = self.sidebar_toggle_btn.clone().dyn_into::<HtmlElement>() {
            if self.minimal || table_expanded {
                let _ = tog_el.style().set_property("display", "none");
            } else {
                let _ = tog_el.style().remove_property("display");
            }
        }
        if let Ok(Some(svg)) = self.sidebar_toggle_btn.query_selector("svg") {
            let _ = svg.set_attribute(
                "style",
                if show_side {
                    "transform: rotate(0deg);"
                } else {
                    "transform: rotate(180deg);"
                },
            );
        }
        if let Ok(tb_el) = self
            .notebook_toolbar_mount
            .clone()
            .dyn_into::<HtmlElement>()
        {
            let show_tb = session.mode == AppMode::Notebook
                && self.notebook_toolbar_mount.child_element_count() > 0;
            let _ = tb_el
                .style()
                .set_property("display", if show_tb { "block" } else { "none" });
        }
        let show_sb = session.mode == AppMode::Notebook
            && (self.sidebar_bottom_visible.get()
                || self.sidebar_bottom_mount.child_element_count() > 0);
        if show_sb != self.sidebar_bottom_visible.get() {
            self.sidebar_bottom_visible.set(show_sb);
        }
        self.apply_sidebar_split();
    }

    fn sync_toolbar_and_zoom(&mut self, session: &DrawerSession) {
        self.undo_btn.set_disabled(!session.history.can_undo());
        self.redo_btn.set_disabled(!session.history.can_redo());
        let has_copyable = !session.scene.atoms.is_empty()
            || !session.scene.arrows.is_empty()
            || !session.scene.texts.is_empty()
            || !session.scene.rects.is_empty();
        self.copy_btn.set_disabled(!has_copyable);
        self.copy_btn
            .set_class_name(&copy_dropdown_btn_classes(!has_copyable));
        let pct = (session.camera.scale * 100.0).round() as i32;
        self.zoom_slider.set_value(&pct.to_string());
        if !self.zoom_editing.get() {
            self.zoom_readout.set_text_content(Some(&format!("{pct}%")));
        }
        self.viewport
            .set_transform(session.camera.tx, session.camera.ty, session.camera.scale);

        if let Ok(mut ov) = self.nav_overflow.try_borrow_mut() {
            ov.dark = session.theme_registry.active().is_dark;
            ov.sync_theme(ov.dark);
            let _ = ov.reflow();
        }
    }

    fn sync_help_modal(&mut self, session: &DrawerSession) {
        let _ = self
            .help_backdrop
            .style()
            .set_property("display", if session.help_open { "block" } else { "none" });
        let _ = self
            .help_modal
            .style()
            .set_property("display", if session.help_open { "block" } else { "none" });
        if !session.help_open {
            self.last_help_key = None;
            return;
        }
        let _ = self.copy_menu.style().set_property("display", "none");
        let _ = self.copy_btn.set_attribute("aria-expanded", "false");
        if let Ok(Some(sm)) = self
            .doc
            .query_selector("[data-testid=\"visual-shapes-menu\"]")
        {
            if let Ok(sm_el) = sm.dyn_into::<web_sys::HtmlElement>() {
                let _ = sm_el.style().set_property("display", "none");
            }
        }
        if let Ok(Some(sb)) = self
            .doc
            .query_selector("[data-testid=\"visual-shapes-btn\"]")
        {
            let _ = sb.set_attribute("aria-expanded", "false");
        }
        let raw_rect = self.help_trigger_wrap.get_bounding_client_rect();
        let wrap_rect = if raw_rect.width() > 0.0 {
            raw_rect
        } else {
            self.nav_overflow_btn.get_bounding_client_rect()
        };
        let vw = self.viewport_width_or(1440.0);
        let vh = self.viewport_height_or(960.0);
        let clamped_left = wrap_rect.left().min((vw - 408.0).max(8.0)).max(8.0);
        let clamped_top = (wrap_rect.bottom() + 4.0).clamp(8.0, (vh - 160.0).max(8.0));
        let help_st = self.help_modal.style();
        let _ = help_st.set_property("top", &format!("{clamped_top:.1}px"));
        let _ = help_st.set_property("left", &format!("{clamped_left:.1}px"));
        if self.help_search_input.value() != session.help_query {
            self.help_search_input.set_value(&session.help_query);
        }
        let key = (true, session.help_query.clone());
        if self.last_help_key.as_ref() != Some(&key) {
            self.render_help_categories(&session.help_query);
            self.last_help_key = Some(key);
        }
    }

    fn sync_settings_panel(&self, session: &DrawerSession) {
        self.settings_btn
            .set_class_name(settings_trigger_btn_classes(session.settings_open));
        let _ = self.settings_btn.set_attribute(
            "aria-pressed",
            if session.settings_open {
                "true"
            } else {
                "false"
            },
        );
        let _ = self.settings_panel.style().set_property(
            "display",
            if session.settings_open {
                "block"
            } else {
                "none"
            },
        );
        if session.settings_open {
            let _ = self.copy_menu.style().set_property("display", "none");
            let _ = self.copy_btn.set_attribute("aria-expanded", "false");
            if let Ok(Some(sm)) = self
                .doc
                .query_selector("[data-testid=\"visual-shapes-menu\"]")
            {
                if let Ok(sm_el) = sm.dyn_into::<web_sys::HtmlElement>() {
                    let _ = sm_el.style().set_property("display", "none");
                }
            }
            if let Ok(Some(sb)) = self
                .doc
                .query_selector("[data-testid=\"visual-shapes-btn\"]")
            {
                let _ = sb.set_attribute("aria-expanded", "false");
            }
            let btn_rect = self.settings_btn.get_bounding_client_rect();
            let vw = self.viewport_width_or(1440.0);
            let vh = self.viewport_height_or(960.0);
            let clamped_left = btn_rect.left().min((vw - 296.0).max(8.0)).max(8.0);
            let clamped_top = (btn_rect.bottom() + 4.0).clamp(8.0, (vh - 160.0).max(8.0));
            let max_h = (vh - clamped_top - 12.0).max(160.0);
            let st = self.settings_panel.style();
            let _ = st.set_property("top", &format!("{clamped_top:.1}px"));
            let _ = st.set_property("left", &format!("{clamped_left:.1}px"));
            let _ = st.set_property("max-height", &format!("{max_h:.1}px"));
            let _ = st.set_property("overflow-y", "auto");
        }
        self.sync_settings_sliders(session);
    }

    fn sync_settings_sliders(&self, session: &DrawerSession) {
        self.set_atom_size
            .set_value(&format!("{:.1}", session.style.atom_font_size_px));
        self.set_atom_size_val
            .set_text_content(Some(&format!("{:.1}px", session.style.atom_font_size_px)));
        self.set_label_clearance
            .set_value(&format!("{:.1}", session.style.label_clearance_px));
        self.set_label_clearance_val
            .set_text_content(Some(&format!("{:.1}px", session.style.label_clearance_px)));
        const WEIGHT_VALUES: [u16; 4] = [400, 500, 600, 700];
        const WEIGHT_LABELS: [&str; 4] = ["Regular", "Medium", "Semibold", "Bold"];
        let weight_idx = WEIGHT_VALUES
            .iter()
            .position(|&w| w == session.style.label_weight)
            .unwrap_or(2);
        self.set_label_weight.set_value(&weight_idx.to_string());
        self.set_label_weight_val
            .set_text_content(Some(WEIGHT_LABELS[weight_idx]));
        self.set_use_cpk.set_checked(session.style.use_cpk_colors);
        self.set_show_stereo.set_checked(session.show_stereo_labels);

        let fmt_num = |v: f64| -> String { ((v * 100.0).round() / 100.0).to_string() };
        self.set_bond_thick
            .set_value(&fmt_num(session.style.bond_thickness_px));
        self.set_bond_thick_val.set_text_content(Some(&format!(
            "{}px",
            fmt_num(session.style.bond_thickness_px)
        )));
        self.set_bond_spacing
            .set_value(&fmt_num(session.style.bond_spacing_px));
        self.set_bond_spacing_val.set_text_content(Some(&format!(
            "{}px",
            fmt_num(session.style.bond_spacing_px)
        )));
        self.set_bond_wedge
            .set_value(&fmt_num(session.style.bond_wedge_px));
        self.set_bond_wedge_val
            .set_text_content(Some(&format!("{}px", fmt_num(session.style.bond_wedge_px))));
        self.set_pi_short
            .set_value(&format!("{:.2}", session.style.double_bond_shortening));
        let pi_pct = (session.style.double_bond_shortening * 100.0).round() as i32;
        self.set_pi_short_val
            .set_text_content(Some(&format!("{pi_pct}%")));
        self.set_bond_len
            .set_value(&fmt_num(session.style.bond_length_px));
        self.set_bond_len_val.set_text_content(Some(&format!(
            "{}px",
            fmt_num(session.style.bond_length_px)
        )));
        self.set_arrow_len
            .set_value(&fmt_num(session.style.arrow_length_px));
        self.set_arrow_len_val.set_text_content(Some(&format!(
            "{}px",
            fmt_num(session.style.arrow_length_px)
        )));
        let active_head_idx = match session.style.arrow_head_size.as_str() {
            "small" => 0,
            "large" => 2,
            _ => 1,
        };
        let last_head = self.arrow_head_btns.len().saturating_sub(1);
        for (i, btn) in self.arrow_head_btns.iter().enumerate() {
            let active = i == active_head_idx;
            btn.set_class_name(&segment_control_btn_classes(active, i == last_head, false));
            let _ = btn.set_attribute("aria-pressed", if active { "true" } else { "false" });
        }
    }

    fn sync_tour_overlay(&self, session: &DrawerSession) {
        if self.minimal || !session.tour.active {
            let _ = self.tour_overlay.style().set_property("display", "none");
            let _ = self
                .tour_spotlight_ring
                .style()
                .set_property("display", "none");
            let _ = self.tour_tooltip.style().set_property("display", "none");
            return;
        }
        let _ = self.tour_overlay.style().set_property("display", "block");
        let total = crate::help_tour::TourState::total_steps();
        let idx = session.tour.step_index.min(total.saturating_sub(1));
        let step = session.tour.current_step();

        if step.id == "reaction-table" {
            if let Ok(Some(tog)) = self.doc.query_selector("[data-tour-table-toggle]") {
                if tog.get_attribute("data-table-expanded").as_deref() == Some("true") {
                    if let Ok(html_tog) = tog.dyn_into::<HtmlElement>() {
                        html_tog.click();
                    }
                }
            }
        }

        let win_w = self.viewport_width_or(1440.0);
        let win_h = self.viewport_height_or(960.0);
        let (rx, ry, rw, rh) = self.tour_target_rect(&step, win_w, win_h);
        self.apply_tour_spotlight(rx, ry, rw, rh);

        self.tour_step_counter
            .set_text_content(Some(&format!("{} of {total}", idx + 1)));
        self.tour_step_title.set_text_content(Some(&step.title));
        self.tour_step_body.set_inner_html(&step.content_html);
        self.tour_prev_btn.set_disabled(idx == 0);
        if idx + 1 >= total {
            self.tour_next_btn.set_text_content(Some("Finish"));
        } else {
            self.tour_next_btn.set_inner_html(&format!(
                "Next{}",
                render_svg_class(ICON_CARET_RIGHT, "h-4 w-4 ml-1")
            ));
        }

        self.position_tour_tooltip(&step.placement, (rx, ry, rw, rh), (win_w, win_h));
    }

    fn tour_target_rect(&self, step: &TourStep, win_w: f64, win_h: f64) -> (f64, f64, f64, f64) {
        let target_el = self
            .doc
            .query_selector(&step.target_selector)
            .ok()
            .flatten()
            .or_else(|| {
                if step.id == "arrow-tool" {
                    self.doc
                        .query_selector(r#"[data-testid="visual-shapes-btn"]"#)
                        .ok()
                        .flatten()
                } else {
                    None
                }
            })
            .or_else(|| {
                if step.is_canvas_step {
                    self.doc
                        .query_selector(r#"[data-tour="canvas"]"#)
                        .ok()
                        .flatten()
                } else {
                    None
                }
            });
        if let Some(el) = target_el {
            let rect = el.get_bounding_client_rect();
            let pad = f64::from(step.spotlight_padding);
            (
                rect.x() - pad,
                rect.y() - pad,
                rect.width() + pad * 2.0,
                rect.height() + pad * 2.0,
            )
        } else {
            (win_w * 0.5, win_h * 0.5, 0.0, 0.0)
        }
    }

    fn apply_tour_spotlight(&self, rx: f64, ry: f64, rw: f64, rh: f64) {
        let _ = self.tour_cutout.set_attribute("x", &format!("{rx}"));
        let _ = self.tour_cutout.set_attribute("y", &format!("{ry}"));
        let _ = self.tour_cutout.set_attribute("width", &format!("{rw}"));
        let _ = self.tour_cutout.set_attribute("height", &format!("{rh}"));

        let ring_st = self.tour_spotlight_ring.style();
        let _ = ring_st.set_property(
            "display",
            if rw > 0.0 && rh > 0.0 {
                "block"
            } else {
                "none"
            },
        );
        let _ = ring_st.set_property("left", &format!("{rx}px"));
        let _ = ring_st.set_property("top", &format!("{ry}px"));
        let _ = ring_st.set_property("width", &format!("{rw}px"));
        let _ = ring_st.set_property("height", &format!("{rh}px"));
    }

    fn position_tour_tooltip(
        &self,
        placement: &str,
        (rx, ry, rw, rh): (f64, f64, f64, f64),
        (win_w, win_h): (f64, f64),
    ) {
        const TOOLTIP_WIDTH: f64 = 320.0;
        const TOOLTIP_GAP: f64 = 16.0;
        const SCREEN_PADDING: f64 = 16.0;
        let _ = self.tour_tooltip.style().set_property("display", "block");
        let tooltip_h = self
            .tour_tooltip
            .get_bounding_client_rect()
            .height()
            .max(160.0);
        let (raw_x, raw_y) = match placement {
            "top" => (
                rx + rw / 2.0 - TOOLTIP_WIDTH / 2.0,
                ry - tooltip_h - TOOLTIP_GAP,
            ),
            "bottom" => (rx + rw / 2.0 - TOOLTIP_WIDTH / 2.0, ry + rh + TOOLTIP_GAP),
            "left" => (
                rx - TOOLTIP_WIDTH - TOOLTIP_GAP,
                ry + rh / 2.0 - tooltip_h / 2.0,
            ),
            "right" => (rx + rw + TOOLTIP_GAP, ry + rh / 2.0 - tooltip_h / 2.0),
            _ => (rx, ry + rh + TOOLTIP_GAP),
        };
        let max_x = (win_w - TOOLTIP_WIDTH - SCREEN_PADDING).max(SCREEN_PADDING);
        let max_y = (win_h - tooltip_h - SCREEN_PADDING).max(SCREEN_PADDING);
        let tx = raw_x.clamp(SCREEN_PADDING, max_x);
        let ty = raw_y.clamp(SCREEN_PADDING, max_y);
        let _ = self
            .tour_tooltip
            .style()
            .set_property("left", &format!("{tx}px"));
        let _ = self
            .tour_tooltip
            .style()
            .set_property("top", &format!("{ty}px"));
    }

    fn sync_chemistry_toolbar(&mut self, session: &DrawerSession) -> Result<(), JsValue> {
        let is_template = session.active_tool.starts_with("template:");
        let active_tool_js: Option<ToolName> = if matches!(
            session.active_tool.as_str(),
            "select" | "lasso" | "pan" | "arrow"
        ) || is_template
        {
            None
        } else {
            Some(JsValue::from_str(&session.active_tool).unchecked_into())
        };
        let _ = self.drawing_tools.set(active_tool_js);
        let is_dark = session.theme_registry.active().is_dark;
        let is_lasso =
            session.selection_mode == SelectionMode::Lasso || session.active_tool == "lasso";
        let has_arrow = session
            .scene
            .arrows
            .iter()
            .any(|a| a.kind == ArrowKind::Reaction);
        let is_standalone = session.mode == AppMode::Standalone;
        self.toolbar.update(
            is_dark,
            is_lasso,
            true,
            !is_standalone,
            has_arrow,
            is_standalone,
        )?;
        self.toolbar.set_template_active(is_template)
    }

    fn sync_project_list(
        &self,
        session: &DrawerSession,
        fragments: &[StoichiometricFragmentSummary],
    ) -> Result<(), JsValue> {
        let mut selected_mol_ids: HashSet<String> = HashSet::new();
        for a in &session.scene.atoms {
            if session.selected_atom_ids.contains(&a.id) {
                selected_mol_ids.insert(a.molecule_id.0.clone());
            }
        }
        let items = Array::new();
        for f in fragments {
            let role = session
                .molecule_roles
                .get(f.id.as_str())
                .map_or("none", String::as_str);
            let visible = !session.hidden_molecules.contains(f.id.as_str());
            items.push(&project_item_obj(
                f.id.as_str(),
                "molecule",
                &f.name,
                role,
                visible,
                &f.smiles,
            )?);
        }
        for arrow in &session.scene.arrows {
            items.push(&project_item_obj(
                &arrow.id,
                "arrow",
                "Reaction Arrow",
                "none",
                !session.hidden_molecules.contains(&arrow.id),
                "",
            )?);
        }
        for txt in &session.scene.texts {
            items.push(&project_item_obj(
                &txt.id,
                "text",
                &txt.content,
                "none",
                !session.hidden_molecules.contains(&txt.id),
                "",
            )?);
        }
        for rect in &session.scene.rects {
            let lbl = rect
                .label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Highlight Box");
            items.push(&project_item_obj(
                &rect.id,
                "rect",
                lbl,
                "none",
                !session.hidden_molecules.contains(&rect.id),
                "",
            )?);
        }
        let sel_mols_js = Array::new();
        for id in selected_mol_ids {
            sel_mols_js.push(&JsValue::from_str(&id));
        }
        for tid in &session.selected_text_ids {
            sel_mols_js.push(&JsValue::from_str(tid));
        }
        for aid in &session.selected_arrow_ids {
            sel_mols_js.push(&JsValue::from_str(aid));
        }
        for rid in &session.selected_rect_ids {
            sel_mols_js.push(&JsValue::from_str(rid));
        }
        let hovered_sidebar_id = session
            .hovered_mol_id
            .as_ref()
            .map(|m| m.0.clone())
            .or_else(|| session.hovered_canvas_mol_id().map(|m| m.0))
            .or_else(|| session.hovered_text_id.clone())
            .or_else(|| session.hovered_arrow_id.clone())
            .or_else(|| session.hovered_rect_id.clone());
        self.project_list
            .borrow_mut()
            .update(items, sel_mols_js, hovered_sidebar_id)?;
        Ok(())
    }

    fn sync_role_badges(
        &self,
        session: &DrawerSession,
        fragments: &[StoichiometricFragmentSummary],
    ) -> Result<(), JsValue> {
        self.role_badges_overlay.set_inner_html("");
        if !session.show_role_badges {
            return Ok(());
        }
        for f in fragments {
            let role_str = session
                .molecule_roles
                .get(f.id.as_str())
                .map_or("none", String::as_str);
            let Some((abbr, fg, bg)) = role_badge_style(role_str) else {
                continue;
            };
            if !f.bounds.x.is_finite() || !f.bounds.y.is_finite() {
                continue;
            }
            let wx = f.bounds.x + f.bounds.width * 0.5;
            let wy = f.bounds.y + f.bounds.height + 16.0;
            let scr = session.camera.world_to_screen(wx, wy);
            let pill = self.doc.create_element("span")?;
            pill.set_attribute("data-testid", &format!("role-badge-{}", f.id.as_str()))?;
            pill.set_text_content(Some(abbr));
            pill.set_attribute(
                "style",
                &format!(
                    "position:absolute;left:{:.1}px;top:{:.1}px;transform:translate(-50%,0);padding:1px 5px;border-radius:3px;font-family:var(--font-family-mono,ui-monospace,monospace);font-size:10px;font-weight:700;letter-spacing:0.03em;color:{fg};background:{bg};border:1px solid {fg};pointer-events:none;white-space:nowrap;",
                    scr.x, scr.y
                ),
            )?;
            let _ = self.role_badges_overlay.append_child(&pill);
        }
        Ok(())
    }

    fn sync_stereo_labels(&self, session: &DrawerSession) -> Result<(), JsValue> {
        self.stereo_labels_overlay.set_inner_html("");
        if !session.show_stereo_labels {
            return Ok(());
        }
        for ann in session.stereo_annotations() {
            let span = self.doc.create_element("span")?;
            if let Some(aid) = ann.atom_id {
                span.set_attribute("data-testid", &format!("stereo-label-atom-{}", aid.0))?;
            } else if let Some(bid) = ann.bond_id {
                span.set_attribute("data-testid", &format!("stereo-label-bond-{}", bid.0))?;
            }
            span.set_text_content(Some(&ann.label));
            let _ = self.stereo_labels_overlay.append_child(&span);
        }
        Ok(())
    }

    fn sync_transform_toolbar(&self, session: &DrawerSession) -> Result<(), JsValue> {
        let selected_atoms: Vec<&AtomNode> = session
            .scene
            .atoms
            .iter()
            .filter(|a| session.selected_atom_ids.contains(&a.id))
            .collect();
        let selected_texts: Vec<&TextNode> = session
            .scene
            .texts
            .iter()
            .filter(|t| session.selected_text_ids.contains(&t.id))
            .collect();
        let show_transform = session
            .overlay_registry
            .is_enabled(OverlayId::TransformToolbar)
            && session.has_any_selection();
        let offset_js = js_point(
            -session.camera.tx / session.camera.scale,
            -session.camera.ty / session.camera.scale,
        )?;
        let scale_js = js_point(session.camera.scale, session.camera.scale)?;
        if !show_transform {
            self.transform_toolbar.update(
                session.selection_version,
                false,
                false,
                None,
                offset_js.unchecked_ref::<CanvasPoint>(),
                scale_js.unchecked_ref::<CanvasPoint>(),
            )?;
            return Ok(());
        }
        let (min_x, max_x, min_y, max_y) =
            compute_selection_bounds(session, &selected_atoms, &selected_texts);
        let bounds_obj = Object::new();
        Reflect::set(&bounds_obj, &"y".into(), &JsValue::from_f64(min_y - 12.0))?;
        Reflect::set(
            &bounds_obj,
            &"center".into(),
            &js_point((min_x + max_x) * 0.5, (min_y + max_y) * 0.5)?,
        )?;
        let has_non_atom = !selected_texts.is_empty()
            || !session.selected_arrow_ids.is_empty()
            || !session.selected_rect_ids.is_empty();
        let can_transform = if !has_non_atom {
            let plan = session.active_transform_plan();
            if let Some(ref p) = plan {
                Reflect::set(
                    &bounds_obj,
                    &"pivot".into(),
                    &js_point(p.pivot.x, p.pivot.y)?,
                )?;
            }
            plan.is_some()
        } else {
            let total_selected = selected_atoms.len()
                + selected_texts.len()
                + session.selected_arrow_ids.len()
                + session.selected_rect_ids.len();
            total_selected >= 2
                || !session.selected_arrow_ids.is_empty()
                || session.custom_pivot.is_some()
        };
        let bounds: SelectionBounds = JsValue::from(bounds_obj).unchecked_into();
        self.transform_toolbar.update(
            session.selection_version,
            can_transform,
            can_transform,
            Some(bounds),
            offset_js.unchecked_ref::<CanvasPoint>(),
            scale_js.unchecked_ref::<CanvasPoint>(),
        )
    }

    fn sync_tuning_bars(&self, session: &DrawerSession) {
        let canvas = &session.theme_registry.active().canvas;
        let shape_state = session.selected_shape_tuning_state("#10b981", &canvas.bond);
        let text_default_color = session
            .style
            .text_color
            .as_deref()
            .unwrap_or(&canvas.atom_default);
        let text_state = session.selected_text_tuning_state(text_default_color);
        super::shape_tuning::sync_shape_tuning_bar(
            &self.doc,
            &self.shape_tuning,
            shape_state.as_ref(),
        );
        super::text_tuning::sync_text_tuning_bar(
            &self.doc,
            &self.text_tuning,
            text_state.as_ref(),
            text_default_color,
        );
        let show_stack = shape_state.is_some() || text_state.is_some();
        let _ = self
            .tuning_bars_stack
            .style()
            .set_property("display", if show_stack { "flex" } else { "none" });
    }

    fn sync_molecular_info(&mut self, session: &DrawerSession) -> Result<(), JsValue> {
        let mut active_safety: InfoGhsKey = None;
        if session
            .overlay_registry
            .is_enabled(OverlayId::MolecularInfo)
        {
            let target_ids = collect_info_target_atoms(session);
            if target_ids.is_empty() {
                self.molecular_info.update(false, "", 0.0, 0.0);
                self.lcms_overlay.update(&[])?;
            } else {
                let props = compute_component_properties(&session.scene, &target_ids);
                if !props.formula.is_empty() && props.molecular_weight > 0.0 {
                    self.molecular_info.update(
                        true,
                        &props.formula,
                        props.molecular_weight,
                        props.exact_mass,
                    );
                    if let Some(mid) = resolve_single_mol_id(session, &target_ids) {
                        let cached = session.molecule_names.get(&mid);
                        let safety = session.molecule_safety_for(
                            &mid,
                            cached.map(|c| c.smiles.as_str()),
                            Some(&props.formula),
                            cached.map(|c| c.name.as_str()),
                        );
                        if !safety.ghs_labels.is_empty() {
                            active_safety = Some((mid, safety.ghs_labels, safety.h_codes));
                        }
                    }
                } else {
                    self.molecular_info.update(false, "", 0.0, 0.0);
                }
                let selected_ids: Vec<AtomId> = session.selected_atom_ids.iter().copied().collect();
                let lcms_entries = compute_lcms_mass_entries(
                    &session.scene,
                    &selected_ids,
                    session.hovered_mol_id.as_ref().map(|m| m.as_str()),
                    &session.molecule_names,
                    &session.hidden_molecules,
                );
                self.lcms_overlay.update(&lcms_entries)?;
            }
        } else {
            self.molecular_info.update(false, "", 0.0, 0.0);
            self.lcms_overlay.update(&[])?;
        }
        self.sync_molecular_info_ghs(active_safety)
    }

    fn sync_molecular_info_ghs(&mut self, next: InfoGhsKey) -> Result<(), JsValue> {
        if self.last_info_ghs_key == next {
            return Ok(());
        }
        self.last_info_ghs_key = next.clone();
        self.molecular_info_ghs_listeners.clear();
        self.molecular_info_ghs_views.clear();
        self.molecular_info_ghs.set_inner_html("");
        if let Ok(tip_html) = self
            .molecular_info_ghs_tooltip
            .clone()
            .dyn_into::<HtmlElement>()
        {
            let _ = tip_html.style().set_property("display", "none");
            tip_html.set_text_content(None);
        }

        let Some((_, labels, h_codes)) = next else {
            if let Ok(box_html) = self.molecular_info_ghs.clone().dyn_into::<HtmlElement>() {
                let _ = box_html.style().set_property("display", "none");
            }
            return Ok(());
        };

        if let Ok(box_html) = self.molecular_info_ghs.clone().dyn_into::<HtmlElement>() {
            let _ = box_html.style().set_property("display", "flex");
        }
        for code in labels {
            let tip = ghs_tooltip(&code, &h_codes);
            let wrap = self.doc.create_element("span")?;
            wrap.set_attribute("data-ghs-code", &code)?;
            wrap.set_attribute("aria-label", &tip)?;
            wrap.set_attribute(
                "style",
                "display:inline-flex;align-items:center;cursor:default;",
            )?;
            if let Ok(view) = GhsPictogramView::new(&wrap, &code, 22) {
                self.molecular_info_ghs_views.push(view);
            }
            let tip_el = self.molecular_info_ghs_tooltip.clone();
            let tip_text = tip;
            self.molecular_info_ghs_listeners.push(Listener::attach(
                wrap.as_ref(),
                "mouseenter",
                move |_: Event| {
                    tip_el.set_text_content(Some(&tip_text));
                    if let Ok(el) = tip_el.clone().dyn_into::<HtmlElement>() {
                        let _ = el.style().set_property("display", "block");
                    }
                    Ok(())
                },
            )?);
            let tip_el_leave = self.molecular_info_ghs_tooltip.clone();
            self.molecular_info_ghs_listeners.push(Listener::attach(
                wrap.as_ref(),
                "mouseleave",
                move |_: Event| {
                    if let Ok(el) = tip_el_leave.clone().dyn_into::<HtmlElement>() {
                        let _ = el.style().set_property("display", "none");
                    }
                    Ok(())
                },
            )?);
            self.molecular_info_ghs.append_child(&wrap)?;
        }
        let tip_el_box_leave = self.molecular_info_ghs_tooltip.clone();
        self.molecular_info_ghs_listeners.push(Listener::attach(
            self.molecular_info_ghs.as_ref(),
            "mouseleave",
            move |_: Event| {
                if let Ok(el) = tip_el_box_leave.clone().dyn_into::<HtmlElement>() {
                    let _ = el.style().set_property("display", "none");
                }
                Ok(())
            },
        )?);
        Ok(())
    }

    fn viewport_width_or(&self, fallback: f64) -> f64 {
        self.win
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(fallback)
    }

    fn viewport_height_or(&self, fallback: f64) -> f64 {
        self.win
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(fallback)
    }
}

fn project_item_obj(
    id: &str,
    item_type: &str,
    label: &str,
    role: &str,
    visible: bool,
    smiles: &str,
) -> Result<JsValue, JsValue> {
    let obj = Object::new();
    Reflect::set(&obj, &"id".into(), &JsValue::from_str(id))?;
    Reflect::set(&obj, &"type".into(), &JsValue::from_str(item_type))?;
    Reflect::set(&obj, &"label".into(), &JsValue::from_str(label))?;
    Reflect::set(&obj, &"role".into(), &JsValue::from_str(role))?;
    Reflect::set(&obj, &"visible".into(), &JsValue::from_bool(visible))?;
    Reflect::set(&obj, &"renderAsText".into(), &JsValue::from_bool(false))?;
    Reflect::set(&obj, &"smiles".into(), &JsValue::from_str(smiles))?;
    Ok(obj.into())
}

fn role_badge_style(role: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match role {
        "starting" => Some(("SM", "#1d4ed8", "rgba(219,234,254,0.92)")),
        "product" => Some(("PDT", "#047857", "rgba(209,250,229,0.92)")),
        "reagent" => Some(("RGT", "#b45309", "rgba(254,243,199,0.92)")),
        "catalyst" => Some(("CAT", "#6d28d9", "rgba(237,233,254,0.92)")),
        "solvent" => Some(("SOLV", "#0e7490", "rgba(207,250,254,0.92)")),
        _ => None,
    }
}

fn compute_selection_bounds(
    session: &DrawerSession,
    selected_atoms: &[&AtomNode],
    selected_texts: &[&TextNode],
) -> (f64, f64, f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for a in selected_atoms {
        min_x = min_x.min(a.x);
        max_x = max_x.max(a.x);
        min_y = min_y.min(a.y);
        max_y = max_y.max(a.y);
    }
    for t in selected_texts {
        let [tx, ty, tw, th] = session.text_bounds(t);
        min_x = min_x.min(tx);
        max_x = max_x.max(tx + tw);
        min_y = min_y.min(ty);
        max_y = max_y.max(ty + th);
    }
    for arr in &session.scene.arrows {
        if session.selected_arrow_ids.contains(&arr.id) {
            min_x = min_x.min(arr.x1.min(arr.x2));
            max_x = max_x.max(arr.x1.max(arr.x2));
            min_y = min_y.min(arr.y1.min(arr.y2));
            max_y = max_y.max(arr.y1.max(arr.y2));
        }
    }
    for r in &session.scene.rects {
        if session.selected_rect_ids.contains(&r.id) {
            let rx0 = r.x.min(r.x + r.width);
            let rx1 = r.x.max(r.x + r.width);
            let ry0 = r.y.min(r.y + r.height);
            let ry1 = r.y.max(r.y + r.height);
            min_x = min_x.min(rx0);
            max_x = max_x.max(rx1);
            min_y = min_y.min(ry0);
            max_y = max_y.max(ry1);
        }
    }
    (min_x, max_x, min_y, max_y)
}

fn collect_info_target_atoms(session: &DrawerSession) -> Vec<AtomId> {
    if let Some(mid) = &session.hovered_mol_id {
        session
            .scene
            .atoms
            .iter()
            .filter(|a| &a.molecule_id == mid)
            .map(|a| a.id)
            .collect()
    } else if !session.selected_atom_ids.is_empty() {
        session.selected_atom_ids.iter().copied().collect()
    } else {
        Vec::new()
    }
}

fn resolve_single_mol_id(session: &DrawerSession, target_ids: &[AtomId]) -> Option<String> {
    if let Some(mid) = &session.hovered_mol_id {
        return Some(mid.0.clone());
    }
    let id_set: HashSet<AtomId> = target_ids.iter().copied().collect();
    let mut mols = session
        .scene
        .atoms
        .iter()
        .filter(|a| id_set.contains(&a.id))
        .map(|a| a.molecule_id.as_str());
    let first = mols.next().map(str::to_owned)?;
    if mols.all(|other| other == first) {
        Some(first)
    } else {
        None
    }
}
