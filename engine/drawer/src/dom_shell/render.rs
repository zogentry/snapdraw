use super::helpers::css_var;
use super::DomShell;
use crate::render_cache::{
    bond_parts_to_v3_shape, estimate_text_box_size_styled, standalone_element_preview, RenderCache,
    ATOM_FONT_FAMILY, BOND_PERIOD,
};
use crate::session::{AlignmentAxis, DrawerSession};
use snapdraw_core::elements::cpk_color;
use snapdraw_core::model::{AtomId, AtomNode, BondStereo};
use snapdraw_core::registries::{CanvasPalette, ThemeDefinition};
use snapdraw_core::scene::{HoverKind, HoverMode};
use snapdraw_web_ui::atom_label::SUPERSCRIPT_FONT_RATIO;
use std::collections::{HashMap, HashSet};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d, HtmlElement};

impl DomShell {
    pub(super) fn ensure_cache_browser(&self, session: &mut DrawerSession) -> RenderCache {
        let vp = &self.viewport;
        let ctx_opt: Option<CanvasRenderingContext2d> = vp
            .canvas()
            .get_context("2d")
            .ok()
            .flatten()
            .and_then(|obj| obj.dyn_into::<CanvasRenderingContext2d>().ok());
        let atom_font_size = session.style.atom_font_size_px;
        let label_weight = session.style.label_weight;
        let pad = atom_font_size * 0.55;
        session
            .ensure_render_cache_with_styled_text(
                move |el, text, charge, anchor_right| {
                    if let Ok(vec) = vp.measure_atom_label_anchored_weighted(
                        el,
                        text,
                        charge,
                        anchor_right,
                        atom_font_size,
                        ATOM_FONT_FAMILY,
                        label_weight,
                    ) {
                        if vec.len() == 4 {
                            return [vec[0], vec[1], vec[2], vec[3]];
                        }
                    }
                    [-pad, -pad, pad, pad]
                },
                |content, font_size, font_family, bold, italic| {
                    measure_canvas_text(&ctx_opt, content, font_size, font_family, bold, italic)
                },
            )
            .clone()
    }

    fn paint_vertex_underglow(
        &self,
        atom: &AtomNode,
        cache: &RenderCache,
        color: &str,
    ) -> Result<(), JsValue> {
        if let Some(lbl) = cache.formatted_labels.get(&atom.id) {
            let [min_x, min_y, max_x, max_y] = lbl.clip_rect;
            self.viewport.paint_underglow_rect(
                atom.x + min_x - 2.0,
                atom.y + min_y - 2.0,
                (max_x - min_x) + 4.0,
                (max_y - min_y) + 4.0,
                4.0,
                color,
            );
        } else {
            self.viewport
                .paint_atom_highlight(atom.x, atom.y, 6.0, color, "", 0.0)?;
        }
        Ok(())
    }

    pub fn render_now(&mut self, session: &mut DrawerSession) -> Result<(), JsValue> {
        let cache = self.ensure_cache_browser(session);
        let theme: ThemeDefinition = session.theme_registry.active().clone();
        let palette = &theme.canvas;
        let is_dark = theme.is_dark;

        self.update_canvas_cursor(session);
        self.viewport.begin_frame(&palette.bg)?;
        self.update_empty_crosshair(session);

        self.render_visual_rects(session, palette)?;
        let guide_color = css_var(
            &self.doc,
            &self.win,
            "--accent-info",
            &palette.bond_selected,
        );
        self.render_alignment_guides(session, &guide_color)?;

        let by_id: HashMap<AtomId, &AtomNode> =
            session.scene.atoms.iter().map(|a| (a.id, a)).collect();
        let selection_color = css_var(
            &self.doc,
            &self.win,
            "--accent-underglow",
            &palette.bond_selected,
        );
        let hover_color = css_var(&self.doc, &self.win, "--border-strong", &palette.bond_hover);
        let error_color = css_var(&self.doc, &self.win, "--accent-error", "#d20f39");

        self.render_selection_underglow(session, &cache, &by_id, &selection_color)?;
        self.render_hover_and_drag_underglow(session, &cache, &by_id, &hover_color, &error_color)?;
        self.render_valence_error_underglow(session, &cache, &error_color)?;
        self.render_styled_bonds(session, &cache, &by_id, &palette.bond)?;
        self.render_atom_labels_and_charges(session, &cache, palette, is_dark)?;
        self.render_arrows_and_texts(session, palette, &error_color)?;
        self.render_pivot_indicator(session, &palette.bond_selected)?;
        self.render_hover_ghost(session, &cache, &by_id, palette, is_dark)?;
        self.render_drag_selection_overlay(session, palette, &error_color)?;
        self.render_stereo_annotations(session, &cache, is_dark, &palette.bg)?;

        self.viewport.end_frame();
        Ok(())
    }

    fn render_valence_error_underglow(
        &self,
        session: &DrawerSession,
        cache: &RenderCache,
        error_color: &str,
    ) -> Result<(), JsValue> {
        if cache.invalid_valence_atoms.is_empty() {
            return Ok(());
        }
        for atom in &session.scene.atoms {
            if cache.invalid_valence_atoms.contains(&atom.id)
                && !session.hidden_molecules.contains(atom.molecule_id.as_str())
            {
                self.paint_vertex_underglow(atom, cache, error_color)?;
            }
        }
        Ok(())
    }

    fn update_canvas_cursor(&self, session: &DrawerSession) {
        let cursor = session.canvas_cursor();
        if let Ok(canvas_html) = self.viewport.canvas().dyn_into::<HtmlElement>() {
            let _ = canvas_html.style().set_property("cursor", cursor);
        }
    }

    fn update_empty_crosshair(&self, session: &DrawerSession) {
        let is_empty = session.scene.atoms.is_empty()
            && session.scene.arrows.is_empty()
            && session.scene.texts.is_empty()
            && session.scene.rects.is_empty();
        let _ = self
            .empty_crosshair_el
            .style()
            .set_property("display", if is_empty { "" } else { "none" });
    }

    fn render_visual_rects(
        &self,
        session: &DrawerSession,
        palette: &CanvasPalette,
    ) -> Result<(), JsValue> {
        let rect_default_stroke = css_var(
            &self.doc,
            &self.win,
            "--accent-primary",
            &palette.bond_selected,
        );
        for rect in &session.scene.rects {
            if session.hidden_molecules.contains(&rect.id) {
                continue;
            }
            self.viewport.paint_visual_rect(
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                rect.stroke.as_deref().unwrap_or(&rect_default_stroke),
                rect.fill.as_deref().unwrap_or(""),
                rect.stroke_width.unwrap_or(1.5),
                rect.dashed,
                rect.label.as_deref().unwrap_or(""),
                &session.style.text_font_family,
            )?;
        }
        Ok(())
    }

    fn render_alignment_guides(
        &self,
        session: &DrawerSession,
        guide_color: &str,
    ) -> Result<(), JsValue> {
        let guides = session.interaction.alignment_guides();
        if guides.is_empty() {
            return Ok(());
        }
        let top_left = session.camera.screen_to_world(0.0, 0.0);
        let bot_right = session.camera.screen_to_world(
            session.camera.width.max(1.0),
            session.camera.height.max(1.0),
        );
        let min_x = top_left.x.min(bot_right.x);
        let max_x = top_left.x.max(bot_right.x);
        let min_y = top_left.y.min(bot_right.y);
        let max_y = top_left.y.max(bot_right.y);
        let mut segments = Vec::with_capacity(guides.len() * 4);
        for guide in guides {
            if !guide.value.is_finite() {
                continue;
            }
            match guide.axis {
                AlignmentAxis::X => {
                    segments.extend_from_slice(&[guide.value, min_y, guide.value, max_y]);
                }
                AlignmentAxis::Y => {
                    segments.extend_from_slice(&[min_x, guide.value, max_x, guide.value]);
                }
            }
        }
        if !segments.is_empty() {
            let line_width = 1.0 / session.camera.scale.max(0.25);
            self.viewport
                .paint_ghost_segments(&segments, guide_color, line_width, true, 0.85)?;
        }
        Ok(())
    }

    fn render_selection_underglow(
        &self,
        session: &DrawerSession,
        cache: &RenderCache,
        by_id: &HashMap<AtomId, &AtomNode>,
        selection_color: &str,
    ) -> Result<(), JsValue> {
        let mut glow_atom_ids: HashSet<AtomId> =
            session.selected_atom_ids.iter().copied().collect();
        if let Some(mid) = &session.hovered_mol_id {
            for a in &session.scene.atoms {
                if &a.molecule_id == mid {
                    glow_atom_ids.insert(a.id);
                }
            }
        }
        if !glow_atom_ids.is_empty() {
            let mut segs = Vec::new();
            for b in &session.scene.bonds {
                if glow_atom_ids.contains(&b.a) && glow_atom_ids.contains(&b.b) {
                    if let (Some(&a1), Some(&a2)) = (by_id.get(&b.a), by_id.get(&b.b)) {
                        if !session.hidden_molecules.contains(a1.molecule_id.as_str()) {
                            segs.extend_from_slice(&[a1.x, a1.y, a2.x, a2.y]);
                        }
                    }
                }
            }
            if !segs.is_empty() {
                self.viewport
                    .paint_underglow_bonds(&segs, selection_color, 10.0);
            }
            for a in &session.scene.atoms {
                if glow_atom_ids.contains(&a.id)
                    && !session.hidden_molecules.contains(a.molecule_id.as_str())
                {
                    self.paint_vertex_underglow(a, cache, selection_color)?;
                }
            }
        }

        for txt in &session.scene.texts {
            if session.selected_text_ids.contains(&txt.id)
                && !session.hidden_molecules.contains(&txt.id)
                && session.active_editing_text_id.as_deref() != Some(txt.id.as_str())
            {
                self.paint_text_underglow_box(txt, cache, selection_color);
            }
        }
        for arr in &session.scene.arrows {
            if session.selected_arrow_ids.contains(&arr.id)
                && !session.hidden_molecules.contains(&arr.id)
            {
                self.viewport.paint_underglow_bonds(
                    &[arr.x1, arr.y1, arr.x2, arr.y2],
                    selection_color,
                    10.0,
                );
                self.viewport.paint_arrow_selection_handles(
                    arr.x1,
                    arr.y1,
                    arr.x2,
                    arr.y2,
                    selection_color,
                );
            }
        }
        for rect in &session.scene.rects {
            if session.selected_rect_ids.contains(&rect.id)
                && !session.hidden_molecules.contains(&rect.id)
            {
                self.viewport.paint_rect_selection_highlight(
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    selection_color,
                    true,
                );
            }
        }
        Ok(())
    }

    fn render_hover_and_drag_underglow(
        &self,
        session: &DrawerSession,
        cache: &RenderCache,
        by_id: &HashMap<AtomId, &AtomNode>,
        hover_color: &str,
        error_color: &str,
    ) -> Result<(), JsValue> {
        let active_hover_color = if session.hover.kind == HoverKind::Eraser {
            error_color
        } else {
            hover_color
        };
        if let Some(tid) = session.hover.target_atom_id {
            if let Some(a) = by_id.get(&tid) {
                self.paint_vertex_underglow(a, cache, active_hover_color)?;
            }
        }
        if let Some(bid) = session.hover.target_bond_id {
            if let Some(b) = session.scene.bonds.iter().find(|b| b.id == bid) {
                if let (Some(&a1), Some(&a2)) = (by_id.get(&b.a), by_id.get(&b.b)) {
                    self.viewport.paint_bond_highlight(
                        a1.x,
                        a1.y,
                        a2.x,
                        a2.y,
                        active_hover_color,
                        10.0,
                        1.0,
                    );
                }
            }
        }
        if let Some(tid) = &session.hovered_text_id {
            if let Some(txt) = session.scene.texts.iter().find(|t| &t.id == tid) {
                if !session.hidden_molecules.contains(&txt.id) {
                    self.paint_text_underglow_box(txt, cache, active_hover_color);
                }
            }
        }
        if let Some(aid) = &session.hovered_arrow_id {
            if let Some(arr) = session.scene.arrows.iter().find(|a| &a.id == aid) {
                if !session.hidden_molecules.contains(&arr.id) {
                    self.viewport.paint_underglow_bonds(
                        &[arr.x1, arr.y1, arr.x2, arr.y2],
                        active_hover_color,
                        10.0,
                    );
                }
            }
        }
        if let Some(rid) = &session.hovered_rect_id {
            if let Some(rect) = session.scene.rects.iter().find(|r| &r.id == rid) {
                if !session.hidden_molecules.contains(&rect.id) {
                    self.viewport.paint_rect_selection_highlight(
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                        active_hover_color,
                        false,
                    );
                }
            }
        }

        let drag_color = if session.active_tool == "eraser" {
            error_color
        } else {
            hover_color
        };
        let drag_sel = session.atoms_inside_drag_selection();
        if !drag_sel.is_empty() {
            let drag_set: HashSet<AtomId> = drag_sel.iter().copied().collect();
            let mut segs = Vec::new();
            for b in &session.scene.bonds {
                if drag_set.contains(&b.a) && drag_set.contains(&b.b) {
                    if let (Some(&a1), Some(&a2)) = (by_id.get(&b.a), by_id.get(&b.b)) {
                        segs.extend_from_slice(&[a1.x, a1.y, a2.x, a2.y]);
                    }
                }
            }
            if !segs.is_empty() {
                self.viewport.paint_underglow_bonds(&segs, drag_color, 10.0);
            }
            for aid in drag_sel {
                if let Some(a) = by_id.get(&aid) {
                    self.paint_vertex_underglow(a, cache, drag_color)?;
                }
            }
        }
        for tid in session.texts_inside_drag_selection() {
            if let Some(txt) = session.scene.texts.iter().find(|t| t.id == tid) {
                self.paint_text_underglow_box(txt, cache, drag_color);
            }
        }
        for aid in session.arrows_inside_drag_selection() {
            if let Some(arr) = session.scene.arrows.iter().find(|a| a.id == aid) {
                self.viewport.paint_underglow_bonds(
                    &[arr.x1, arr.y1, arr.x2, arr.y2],
                    drag_color,
                    10.0,
                );
            }
        }
        for rid in session.rects_inside_drag_selection() {
            if let Some(rect) = session.scene.rects.iter().find(|r| r.id == rid) {
                self.viewport.paint_rect_selection_highlight(
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    drag_color,
                    false,
                );
            }
        }
        Ok(())
    }

    fn paint_text_underglow_box(
        &self,
        txt: &snapdraw_core::model::TextNode,
        cache: &RenderCache,
        color: &str,
    ) {
        let (w, h) = cache.text_boxes.get(&txt.id).map_or_else(
            || estimate_text_box_size_styled(&txt.content, txt.font_size.unwrap_or(16.0), txt.bold),
            |tb| (tb.width, tb.height),
        );
        self.viewport
            .paint_underglow_rect(txt.x - 3.0, txt.y - 2.0, w + 6.0, h + 4.0, 4.0, color);
    }

    fn render_styled_bonds(
        &self,
        session: &DrawerSession,
        cache: &RenderCache,
        by_id: &HashMap<AtomId, &AtomNode>,
        bond_color: &str,
    ) -> Result<(), JsValue> {
        const MUTED_CYCLE_STROKE_ALPHA: f64 = 0.22;

        let cycle_target = if session.hover.mode == HoverMode::Cycle {
            session
                .hover
                .target_bond_id
                .zip(session.hover.cycle_preview)
        } else {
            None
        };

        if session.hidden_molecules.is_empty() && cycle_target.is_none() {
            if !cache.bond_shapes.is_empty() {
                self.viewport.paint_bonds_styled_batch(
                    &cache.bond_coords,
                    &cache.bond_shapes,
                    &cache.bond_orients,
                    &cache.bond_labels,
                    &cache.bond_ends,
                    &cache.bond_clips,
                    bond_color,
                    session.style.bond_thickness_px,
                    session.style.bond_spacing_px,
                    session.style.double_bond_shortening,
                    session.style.bond_wedge_px,
                    BOND_PERIOD,
                    1.0,
                )?;
            }
            return self.render_vertex_join_dots(session, cache, bond_color);
        }

        let mut coords = Vec::new();
        let mut shapes = Vec::new();
        let mut orients = Vec::new();
        let mut labels = Vec::new();
        let mut ends = Vec::new();
        let mut clips = Vec::new();
        let mut deferred_cycle_idx: Option<usize> = None;

        for (idx, bond) in session
            .scene
            .bonds
            .iter()
            .filter(|b| by_id.contains_key(&b.a) && by_id.contains_key(&b.b))
            .enumerate()
        {
            let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
                continue;
            };
            if session.hidden_molecules.contains(a1.molecule_id.as_str())
                || session.hidden_molecules.contains(a2.molecule_id.as_str())
            {
                continue;
            }
            if cycle_target.is_some_and(|(bid, _)| bid == bond.id) {
                deferred_cycle_idx = Some(idx);
                continue;
            }
            coords.extend_from_slice(&cache.bond_coords[idx * 4..(idx + 1) * 4]);
            shapes.push(cache.bond_shapes[idx]);
            orients.push(cache.bond_orients[idx]);
            labels.push(cache.bond_labels[idx]);
            ends.push(cache.bond_ends[idx]);
            clips.extend_from_slice(&cache.bond_clips[idx * 8..(idx + 1) * 8]);
        }

        if !shapes.is_empty() {
            self.viewport.paint_bonds_styled_batch(
                &coords,
                &shapes,
                &orients,
                &labels,
                &ends,
                &clips,
                bond_color,
                session.style.bond_thickness_px,
                session.style.bond_spacing_px,
                session.style.double_bond_shortening,
                session.style.bond_wedge_px,
                BOND_PERIOD,
                1.0,
            )?;
        }

        if let (Some(idx), Some((_, (next_order, next_stereo, next_double_orient)))) =
            (deferred_cycle_idx, cycle_target)
        {
            let next_shape = bond_parts_to_v3_shape(next_order, next_stereo);
            let next_orient = if next_shape == 1 {
                next_double_orient.map_or(2, |o| u32::from(o.as_u8()))
            } else {
                2
            };
            if cache.bond_shapes[idx] == next_shape
                && matches!(next_stereo, BondStereo::Wedge | BondStereo::Dash)
            {
                self.viewport.paint_bonds_styled_batch(
                    &cache.bond_coords[idx * 4..(idx + 1) * 4],
                    &[cache.bond_shapes[idx]],
                    &[cache.bond_orients[idx]],
                    &[cache.bond_labels[idx]],
                    &[cache.bond_ends[idx]],
                    &cache.bond_clips[idx * 8..(idx + 1) * 8],
                    bond_color,
                    session.style.bond_thickness_px,
                    session.style.bond_spacing_px,
                    session.style.double_bond_shortening,
                    session.style.bond_wedge_px,
                    BOND_PERIOD,
                    MUTED_CYCLE_STROKE_ALPHA,
                )?;
            } else {
                self.viewport.paint_bond_cycle_existing(
                    &cache.bond_coords[idx * 4..(idx + 1) * 4],
                    cache.bond_shapes[idx],
                    cache.bond_orients[idx],
                    next_shape,
                    next_orient,
                    cache.bond_labels[idx],
                    cache.bond_ends[idx],
                    &cache.bond_clips[idx * 8..(idx + 1) * 8],
                    bond_color,
                    session.style.bond_thickness_px,
                    session.style.bond_spacing_px,
                    session.style.double_bond_shortening,
                    session.style.bond_wedge_px,
                    BOND_PERIOD,
                    1.0,
                    MUTED_CYCLE_STROKE_ALPHA,
                )?;
            }
        }
        self.render_vertex_join_dots(session, cache, bond_color)
    }

    fn render_vertex_join_dots(
        &self,
        session: &DrawerSession,
        cache: &RenderCache,
        bond_color: &str,
    ) -> Result<(), JsValue> {
        let radius = session.style.bond_thickness_px * 0.5;
        if !radius.is_finite() || radius <= 0.0 {
            return Ok(());
        }
        let mut centers = Vec::new();
        for atom in &session.scene.atoms {
            if session.hidden_molecules.contains(atom.molecule_id.as_str())
                || cache.formatted_labels.contains_key(&atom.id)
            {
                continue;
            }
            if cache.adj.get(&atom.id).is_some_and(|nbs| nbs.len() >= 2) {
                centers.push(atom.x);
                centers.push(atom.y);
            }
        }
        self.viewport
            .paint_vertex_join_dots(&centers, radius, bond_color, 1.0)
    }

    fn render_atom_labels_and_charges(
        &self,
        session: &DrawerSession,
        cache: &RenderCache,
        palette: &CanvasPalette,
        is_dark: bool,
    ) -> Result<(), JsValue> {
        for atom in &session.scene.atoms {
            if session.hidden_molecules.contains(atom.molecule_id.as_str()) {
                continue;
            }
            let atom_color = if session.style.use_cpk_colors {
                cpk_color(&atom.element, is_dark)
            } else {
                palette.atom_default.as_str()
            };
            if let Some(lbl) = cache.formatted_labels.get(&atom.id) {
                self.viewport.paint_atom_label_anchored_weighted(
                    atom.x + lbl.dx,
                    atom.y + lbl.dy,
                    &atom.element,
                    &lbl.display_text,
                    0,
                    lbl.anchor_right,
                    atom_color,
                    session.style.atom_font_size_px,
                    ATOM_FONT_FAMILY,
                    session.style.label_weight,
                    1.0,
                )?;
            }
            if let Some(chg) = cache.placed_charges.get(&atom.id) {
                if chg.circled {
                    self.viewport.paint_formal_charge_weighted(
                        chg.x,
                        chg.y,
                        chg.charge,
                        session.style.atom_font_size_px * 0.78,
                        ATOM_FONT_FAMILY,
                        session.style.label_weight,
                        atom_color,
                    )?;
                } else {
                    let sup_size =
                        (session.style.atom_font_size_px * SUPERSCRIPT_FONT_RATIO).max(7.5);
                    self.viewport.paint_charge_glyph_weighted(
                        chg.x,
                        chg.y,
                        &chg.text,
                        sup_size,
                        ATOM_FONT_FAMILY,
                        session.style.label_weight,
                        atom_color,
                        1.0,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn render_arrows_and_texts(
        &self,
        session: &DrawerSession,
        palette: &CanvasPalette,
        error_color: &str,
    ) -> Result<(), JsValue> {
        let (def_ptr_len, def_ptr_w) = session.style.arrow_head_size.dimensions();
        for arrow in &session.scene.arrows {
            if session.hidden_molecules.contains(&arrow.id) {
                continue;
            }
            let stroke = arrow.stroke.as_deref().unwrap_or(&palette.bond);
            let fill = arrow
                .fill
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(stroke);
            self.viewport.paint_arrow_styled(
                arrow.x1,
                arrow.y1,
                arrow.x2,
                arrow.y2,
                stroke,
                fill,
                arrow.stroke_width.unwrap_or(2.0),
                arrow.pointer_length.unwrap_or(def_ptr_len),
                arrow.pointer_width.unwrap_or(def_ptr_w),
            )?;
        }
        for txt in &session.scene.texts {
            if session.hidden_molecules.contains(&txt.id)
                || session.active_editing_text_id.as_deref() == Some(txt.id.as_str())
            {
                continue;
            }
            let is_selected = session.selected_text_ids.contains(&txt.id);
            let is_hovered = session.hovered_text_id.as_deref() == Some(txt.id.as_str());
            let fill = if is_hovered && (session.active_tool == "eraser" || !is_selected) {
                if session.active_tool == "eraser" {
                    error_color
                } else {
                    "#10B981"
                }
            } else {
                txt.fill
                    .as_deref()
                    .or(session.style.text_color.as_deref())
                    .unwrap_or(&palette.atom_default)
            };
            self.viewport.paint_text_styled(
                txt.x,
                txt.y,
                &txt.content,
                txt.font_size.unwrap_or(session.style.text_font_size_px),
                txt.font_family
                    .as_deref()
                    .unwrap_or(&session.style.text_font_family),
                fill,
                txt.bold,
                txt.italic,
                txt.underline,
            )?;
        }
        Ok(())
    }

    fn render_pivot_indicator(
        &self,
        session: &DrawerSession,
        selected_color: &str,
    ) -> Result<(), JsValue> {
        if let Some(rot) = session.interaction.rotate_session() {
            self.viewport
                .paint_pivot(rot.center.x, rot.center.y, selected_color)?;
        } else if let Some(piv) = session.custom_pivot {
            self.viewport.paint_pivot(piv.x, piv.y, selected_color)?;
        }
        Ok(())
    }

    fn render_hover_ghost(
        &self,
        session: &DrawerSession,
        cache: &RenderCache,
        by_id: &HashMap<AtomId, &AtomNode>,
        palette: &CanvasPalette,
        is_dark: bool,
    ) -> Result<(), JsValue> {
        if session.hover.mode == HoverMode::Cycle {
            return self.render_cycle_hover_ghost(session, cache, by_id, palette);
        }
        if session.hover.mode == HoverMode::Blank && session.hover.kind == HoverKind::Atom {
            return self.render_element_place_hover_ghost(session, palette, is_dark);
        }
        if session.hover.mode == HoverMode::PlaceArrow {
            return self.render_arrow_place_hover_ghost(session, palette);
        }
        if session.hover.mode == HoverMode::PlaceText {
            return self.render_text_place_hover_ghost(session, palette);
        }

        let segs = &session.hover.segments;
        if segs.is_empty() {
            return Ok(());
        }
        let mut sx_sum = 0.0;
        let mut sy_sum = 0.0;
        for seg in segs {
            sx_sum += seg[0] + seg[2];
            sy_sum += seg[1] + seg[3];
        }
        let rcx = sx_sum / (segs.len() as f64 * 2.0);
        let rcy = sy_sum / (segs.len() as f64 * 2.0);

        let count = segs.len();
        let mut coords = Vec::with_capacity(count * 4);
        let mut shapes = Vec::with_capacity(count);
        let mut orients = Vec::with_capacity(count);
        let labels = vec![0u32; count];
        let ends = vec![0u32; count];

        for (idx, seg) in segs.iter().enumerate() {
            coords.extend_from_slice(seg);
            let shape = session
                .hover
                .new_bonds
                .get(idx)
                .map_or(0, |pb| bond_parts_to_v3_shape(pb.order, pb.stereo));
            shapes.push(shape);
            let orient = if shape == 1 && count >= 3 {
                let cross = (seg[2] - seg[0]) * (rcy - seg[1]) - (seg[3] - seg[1]) * (rcx - seg[0]);
                if cross >= 0.0 {
                    1
                } else {
                    0
                }
            } else {
                2
            };
            orients.push(orient);
        }
        self.viewport.paint_bonds_styled_batch(
            &coords,
            &shapes,
            &orients,
            &labels,
            &ends,
            &[],
            &palette.ghost,
            session.style.bond_thickness_px,
            session.style.bond_spacing_px,
            session.style.double_bond_shortening,
            session.style.bond_wedge_px,
            BOND_PERIOD,
            0.5,
        )?;

        let radius = session.style.bond_thickness_px * 0.5;
        if segs.len() >= 2 && radius.is_finite() && radius > 0.0 {
            let mut vertex_counts: HashMap<(i64, i64), (f64, f64, usize)> = HashMap::new();
            for seg in segs {
                for (x, y) in [(seg[0], seg[1]), (seg[2], seg[3])] {
                    let key = ((x * 100.0).round() as i64, (y * 100.0).round() as i64);
                    let entry = vertex_counts.entry(key).or_insert((x, y, 0));
                    entry.2 += 1;
                }
            }
            let mut ghost_dots = Vec::new();
            for &(x, y, deg) in vertex_counts.values() {
                if deg < 2 {
                    continue;
                }
                let hits_labeled = session.scene.atoms.iter().any(|a| {
                    !session.hidden_molecules.contains(a.molecule_id.as_str())
                        && cache.formatted_labels.contains_key(&a.id)
                        && (a.x - x).hypot(a.y - y) < 1.0
                });
                let hits_ghost_heteroatom =
                    session.hover.new_atoms.iter().enumerate().any(|(i, p)| {
                        session
                            .hover
                            .new_atom_elements
                            .get(i)
                            .is_some_and(|el| !el.is_empty() && el != "C")
                            && (p.x - x).hypot(p.y - y) < 1.0
                    });
                if !hits_labeled && !hits_ghost_heteroatom {
                    ghost_dots.push(x);
                    ghost_dots.push(y);
                }
            }
            self.viewport
                .paint_vertex_join_dots(&ghost_dots, radius, &palette.ghost, 0.5)?;
        }

        if !session.hover.new_atom_elements.is_empty() {
            let mut halo_centers = Vec::new();
            for (idx, pt) in session.hover.new_atoms.iter().enumerate() {
                if session
                    .hover
                    .new_atom_elements
                    .get(idx)
                    .is_some_and(|s| !s.is_empty() && s != "C")
                {
                    halo_centers.push(pt.x);
                    halo_centers.push(pt.y);
                }
            }
            if !halo_centers.is_empty() {
                self.viewport.paint_vertex_join_dots(
                    &halo_centers,
                    session.style.atom_font_size_px * 0.52,
                    &palette.bg,
                    1.0,
                )?;
            }
            for (idx, pt) in session.hover.new_atoms.iter().enumerate() {
                let Some(el) = session
                    .hover
                    .new_atom_elements
                    .get(idx)
                    .map(String::as_str)
                    .filter(|s| !s.is_empty() && *s != "C")
                else {
                    continue;
                };
                let atom_color = if session.style.use_cpk_colors {
                    cpk_color(el, is_dark)
                } else {
                    palette.ghost.as_str()
                };
                self.viewport.paint_atom_label_anchored_weighted(
                    pt.x,
                    pt.y,
                    el,
                    el,
                    0,
                    false,
                    atom_color,
                    session.style.atom_font_size_px,
                    ATOM_FONT_FAMILY,
                    session.style.label_weight,
                    0.55,
                )?;
            }
        }
        Ok(())
    }

    fn render_arrow_place_hover_ghost(
        &self,
        session: &DrawerSession,
        palette: &CanvasPalette,
    ) -> Result<(), JsValue> {
        let Some(seg) = session.hover.segments.first() else {
            return Ok(());
        };
        let (ptr_len, ptr_w) = session.style.arrow_head_size.dimensions();
        self.viewport.paint_arrow_styled_alpha(
            seg[0],
            seg[1],
            seg[2],
            seg[3],
            &palette.ghost,
            &palette.ghost,
            2.0,
            ptr_len,
            ptr_w,
            0.45,
        )
    }

    fn render_text_place_hover_ghost(
        &self,
        session: &DrawerSession,
        palette: &CanvasPalette,
    ) -> Result<(), JsValue> {
        let Some(pt) = session.hover.new_atoms.first() else {
            return Ok(());
        };
        self.viewport.paint_text_alpha(
            pt.x,
            pt.y,
            "Aa",
            session.style.text_font_size_px,
            &session.style.text_font_family,
            &palette.ghost,
            0.5,
        )
    }

    fn render_element_place_hover_ghost(
        &self,
        session: &DrawerSession,
        palette: &CanvasPalette,
        is_dark: bool,
    ) -> Result<(), JsValue> {
        let (Some(pt), Some(el)) = (
            session.hover.new_atoms.first(),
            session.hover.set_element.as_deref(),
        ) else {
            return Ok(());
        };
        let (label, anchor_right) = standalone_element_preview(el);
        let atom_color = if session.style.use_cpk_colors {
            cpk_color(el, is_dark)
        } else {
            palette.atom_default.as_str()
        };
        self.viewport.paint_atom_label_anchored_weighted(
            pt.x,
            pt.y,
            el,
            &label,
            0,
            anchor_right,
            atom_color,
            session.style.atom_font_size_px,
            ATOM_FONT_FAMILY,
            session.style.label_weight,
            0.55,
        )?;
        Ok(())
    }

    fn render_cycle_hover_ghost(
        &self,
        session: &DrawerSession,
        cache: &RenderCache,
        by_id: &HashMap<AtomId, &AtomNode>,
        palette: &CanvasPalette,
    ) -> Result<(), JsValue> {
        let (Some(bid), Some((next_order, next_stereo, next_double_orient))) =
            (session.hover.target_bond_id, session.hover.cycle_preview)
        else {
            return Ok(());
        };
        let Some((bond_idx, bond)) = session
            .scene
            .bonds
            .iter()
            .filter(|b| by_id.contains_key(&b.a) && by_id.contains_key(&b.b))
            .enumerate()
            .find(|(_, b)| b.id == bid)
        else {
            return Ok(());
        };
        let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
            return Ok(());
        };
        if session.hidden_molecules.contains(a1.molecule_id.as_str())
            || session.hidden_molecules.contains(a2.molecule_id.as_str())
        {
            return Ok(());
        }

        let shape = bond_parts_to_v3_shape(next_order, next_stereo);
        let orient = if shape == 1 {
            next_double_orient.map_or(2, |o| u32::from(o.as_u8()))
        } else {
            2
        };
        let d1 = cache.adj.get(&bond.a).map_or(0, Vec::len);
        let d2 = cache.adj.get(&bond.b).map_or(0, Vec::len);
        let flip_endpoints = matches!(next_stereo, BondStereo::Wedge | BondStereo::Dash)
            && ((bond.order == next_order && bond.stereo == next_stereo)
                || ((bond.order != next_order || bond.stereo != next_stereo) && d2 > d1));
        let raw_coords = cache
            .bond_coords
            .get(bond_idx * 4..(bond_idx + 1) * 4)
            .map_or_else(|| vec![a1.x, a1.y, a2.x, a2.y], <[f64]>::to_vec);
        let raw_labels = cache.bond_labels.get(bond_idx).copied().unwrap_or(0);
        let raw_ends = cache
            .bond_ends
            .get(bond_idx)
            .copied()
            .unwrap_or_else(|| u32::from(d1 <= 1) | if d2 <= 1 { 2 } else { 0 });
        let mut raw_clips = Vec::with_capacity(8);
        if let Some(slice) = cache.bond_clips.get(bond_idx * 8..(bond_idx + 1) * 8) {
            raw_clips.extend_from_slice(slice);
        } else {
            raw_clips.extend_from_slice(
                &cache
                    .atom_clip_rects
                    .get(&bond.a)
                    .copied()
                    .unwrap_or([0.0; 4]),
            );
            raw_clips.extend_from_slice(
                &cache
                    .atom_clip_rects
                    .get(&bond.b)
                    .copied()
                    .unwrap_or([0.0; 4]),
            );
        }
        let (coords, labels, ends, clips) =
            if flip_endpoints && raw_coords.len() == 4 && raw_clips.len() == 8 {
                (
                    vec![raw_coords[2], raw_coords[3], raw_coords[0], raw_coords[1]],
                    ((raw_labels & 1) << 1) | ((raw_labels >> 1) & 1),
                    ((raw_ends & 1) << 1) | ((raw_ends >> 1) & 1),
                    vec![
                        raw_clips[4],
                        raw_clips[5],
                        raw_clips[6],
                        raw_clips[7],
                        raw_clips[0],
                        raw_clips[1],
                        raw_clips[2],
                        raw_clips[3],
                    ],
                )
            } else {
                (raw_coords, raw_labels, raw_ends, raw_clips)
            };
        let preview_color = css_var(
            &self.doc,
            &self.win,
            "--accent-primary",
            &palette.bond_selected,
        );
        self.viewport.paint_bonds_styled_batch(
            &coords,
            &[shape],
            &[orient],
            &[labels],
            &[ends],
            &clips,
            &preview_color,
            session.style.bond_thickness_px,
            session.style.bond_spacing_px,
            session.style.double_bond_shortening,
            session.style.bond_wedge_px,
            BOND_PERIOD,
            0.85,
        )
    }

    fn render_drag_selection_overlay(
        &self,
        session: &DrawerSession,
        palette: &CanvasPalette,
        error_color: &str,
    ) -> Result<(), JsValue> {
        let (fill, stroke) = if session.active_tool == "eraser" {
            (error_color, error_color)
        } else {
            (
                palette.marquee_fill.as_str(),
                palette.marquee_stroke.as_str(),
            )
        };
        if let Some([x1, y1, x2, y2]) = session.interaction.marquee_rect() {
            self.viewport.paint_marquee(
                x1.min(x2),
                y1.min(y2),
                (x2 - x1).abs(),
                (y2 - y1).abs(),
                fill,
                stroke,
            )?;
        }
        if let Some(pts) = session.interaction.lasso_points() {
            if pts.len() >= 4 {
                self.viewport.paint_lasso(pts, fill, stroke)?;
            }
        }
        Ok(())
    }

    fn render_stereo_annotations(
        &self,
        session: &DrawerSession,
        cache: &RenderCache,
        is_dark: bool,
        halo_color: &str,
    ) -> Result<(), JsValue> {
        if !session.show_stereo_labels {
            return Ok(());
        }
        let stereo_color = if is_dark { "#93c5fd" } else { "#1d4ed8" };
        for st in &cache.placed_stereo_labels {
            if let Some(aid) = st.atom_id {
                if session.scene.atoms.iter().any(|a| {
                    a.id == aid && session.hidden_molecules.contains(a.molecule_id.as_str())
                }) {
                    continue;
                }
            } else if let Some(bid) = st.bond_id {
                if session.scene.bonds.iter().any(|b| {
                    b.id == bid
                        && session.scene.atoms.iter().any(|a| {
                            (a.id == b.a || a.id == b.b)
                                && session.hidden_molecules.contains(a.molecule_id.as_str())
                        })
                }) {
                    continue;
                }
            }
            self.viewport.paint_stereo_label(
                st.x,
                st.y,
                &st.label,
                ATOM_FONT_FAMILY,
                stereo_color,
                halo_color,
            )?;
        }
        Ok(())
    }
}

fn measure_canvas_text(
    ctx_opt: &Option<CanvasRenderingContext2d>,
    content: &str,
    font_size: f64,
    font_family: &str,
    bold: bool,
    italic: bool,
) -> (f64, f64) {
    if let Some(ctx) = ctx_opt {
        let style_str = if italic { "italic" } else { "normal" };
        let weight_str = if bold { "700" } else { "normal" };
        ctx.save();
        ctx.set_font(&format!(
            "{style_str} {weight_str} {font_size}px {font_family}"
        ));
        let mut lines = 0usize;
        let mut max_w = 0.0_f64;
        for line in content.split('\n') {
            lines += 1;
            if let Ok(m) = ctx.measure_text(line) {
                max_w = max_w.max(m.width());
            }
        }
        ctx.restore();
        if max_w.is_finite() && max_w > 0.0 {
            return (max_w.max(16.0), (lines.max(1) as f64) * font_size * 1.2);
        }
    }
    estimate_text_box_size_styled(content, font_size, bold)
}
