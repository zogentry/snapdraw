use super::annotations::VisualRectSpec;
use super::{BondStyleName, DrawerError, DrawerSession, OverlayRequest, ShapeStylePatch};
use crate::export::{export_scene_cdxml, export_scene_sdf};
use crate::help_tour::search_help_categories;
use serde_json::{json, Value};
use snapdraw_core::codec::ChemicalFormat;
use snapdraw_core::model::{
    scene_to_v3_json, v3_json_to_scene, AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo,
    TextNode,
};
use snapdraw_core::registries::{CommandExecutionResult, OverlayId, PanelState};
use snapdraw_core::scene::{
    apply_hover_plan, place_ring_blank, place_ring_spiro, plan_drag_grow_ring, DrawingTool,
    FlipAxis,
};
use std::collections::BTreeMap;
use std::f64::consts::PI;

impl DrawerSession {
    pub fn execute_drawer_command(
        &mut self,
        command_id: &str,
        args: &Value,
    ) -> CommandExecutionResult {
        let res = self.run_command_inner(command_id, args);
        let out = match res {
            Ok(result) => CommandExecutionResult {
                ok: true,
                command_id: command_id.to_owned(),
                result: Some(result),
                error: None,
            },
            Err(err) => CommandExecutionResult {
                ok: false,
                command_id: command_id.to_owned(),
                result: None,
                error: Some(err.to_string()),
            },
        };
        let detail = BTreeMap::from([
            ("commandId".to_owned(), json!(command_id)),
            ("args".to_owned(), args.clone()),
            ("ok".to_owned(), json!(out.ok)),
            ("error".to_owned(), json!(out.error)),
        ]);
        self.emit_event("command.executed", detail);
        out
    }

    fn run_command_inner(&mut self, command_id: &str, args: &Value) -> Result<Value, DrawerError> {
        match command_id {
            "history.undo" => {
                self.undo();
                Ok(Value::Null)
            }
            "history.redo" => {
                self.redo();
                Ok(Value::Null)
            }
            "canvas.clear" => {
                self.clear_canvas();
                Ok(Value::Null)
            }
            "tool.select" => {
                let tool = args
                    .get("tool")
                    .and_then(Value::as_str)
                    .ok_or_else(|| DrawerError::InvalidInput("Missing 'tool' parameter.".into()))?;
                self.set_tool(tool)?;
                Ok(json!({ "activeTool": self.active_tool }))
            }
            "draw.ring" => self.cmd_draw_ring(args),
            "draw.chain" => self.cmd_draw_chain(args),
            "draw.template" => self.cmd_draw_template(args),
            "draw.text" => self.cmd_draw_text(args),
            "draw.addRect" => self.cmd_draw_add_rect(args),
            "draw.clearRects" => {
                let cleared = self.clear_visual_rects();
                Ok(json!({ "cleared": cleared, "rectCount": self.scene.rects.len() }))
            }
            "shape.style" => self.cmd_shape_style(args),
            "text.style" => self.cmd_text_style(args),
            "text.update" => self.cmd_text_update(args),
            "text.delete" => self.cmd_text_delete(args),
            "text.insertStyled" => self.cmd_text_insert_styled(args),
            "molecule.setSafety" => self.cmd_molecule_set_safety(args),
            "atom.setElement" => self.cmd_atom_set_element(args),
            "atom.setLabel" => self.cmd_atom_set_label(args),
            "atom.incrementCharge" => self.cmd_atom_increment_charge(args),
            "atom.cycleCounterion" => {
                let aid = args
                    .get("atomId")
                    .and_then(Value::as_u64)
                    .map(AtomId)
                    .ok_or_else(|| {
                        DrawerError::InvalidInput("Missing 'atomId' parameter.".into())
                    })?;
                self.cycle_atom_counterion(aid)
            }
            "bond.setStyle" => self.cmd_bond_set_style(args),
            "arrow.insertDefault" | "arrow.addVisual" => self.cmd_arrow(command_id, args),
            "selection.set"
            | "transform.rotate"
            | "transform.flip"
            | "transform.nudge"
            | "transform.duplicate"
            | "transform.cleanup"
            | "edit.copy"
            | "edit.cut"
            | "edit.paste" => self.cmd_selection_transform(command_id, args),
            "theme.set"
            | "panel.set"
            | "overlay.openElementPicker"
            | "overlay.openRingTemplates"
            | "overlay.openContextMenu"
            | "overlay.closeAll"
            | "overlay.toggleHelp"
            | "overlay.toggleSettings"
            | "overlay.toggleTextPanel" => self.cmd_ui_state(command_id, args),
            "io.exportV3" | "io.importV3" | "io.exportCdxml" | "io.exportSdf" | "io.importAuto"
            | "io.importSmiles" | "io.importMol" | "io.importSdf" | "io.importCdxml" => {
                self.cmd_io(command_id, args)
            }
            "view.setStereoLabels"
            | "view.setRoleBadges"
            | "view.zoomIn"
            | "view.zoomOut"
            | "view.zoomReset"
            | "view.zoomFit"
            | "settings.get"
            | "settings.update"
            | "settings.reset"
            | "help.search"
            | "tour.start"
            | "tour.next"
            | "tour.prev"
            | "tour.close"
            | "tour.reset" => self.cmd_view_settings_tour(command_id, args),
            "search.substructure" => {
                let query = args.get("query").and_then(Value::as_str).unwrap_or("");
                Ok(self.search_substructure(query))
            }
            other => Err(DrawerError::UnknownCommand(format!(
                "Unknown drawer command \"{other}\"."
            ))),
        }
    }

    fn cmd_draw_ring(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let sides = args
            .get("sides")
            .and_then(Value::as_u64)
            .unwrap_or(6)
            .clamp(3, 8) as u8;
        let aromatic = args
            .get("aromatic")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let tool = DrawingTool::Ring { sides, aromatic };
        let bond_len = self.effective_bond_length();

        if let Some(aid) = args.get("anchorAtomId").and_then(Value::as_u64) {
            let atom_id = AtomId(aid);
            if !self.scene.atoms.iter().any(|a| a.id == atom_id) {
                return Err(DrawerError::NotFound(format!("Atom {aid} not found")));
            }
            self.clear_selection();
            self.commit_mutation(|draft| {
                place_ring_spiro(draft, atom_id, usize::from(sides), aromatic, None, bond_len)
            })?;
        } else if let Some(bid) = args.get("anchorBondId").and_then(Value::as_u64) {
            self.place_fused_ring_cmd(BondId(bid), sides, aromatic, bond_len, args, &tool)?;
        } else {
            let x = args.get("x").and_then(Value::as_f64).unwrap_or(260.0);
            let y = args.get("y").and_then(Value::as_f64).unwrap_or(200.0);
            self.clear_selection();
            self.commit_mutation(|draft| {
                place_ring_blank(draft, x, y, usize::from(sides), aromatic, bond_len)
            })?;
        }
        Ok(json!({
            "atomCount": self.scene.atoms.len(),
            "bondCount": self.scene.bonds.len(),
        }))
    }

    fn place_fused_ring_cmd(
        &mut self,
        bond_id: BondId,
        sides: u8,
        aromatic: bool,
        bond_len: f64,
        args: &Value,
        tool: &DrawingTool,
    ) -> Result<(), DrawerError> {
        let bond = self
            .scene
            .bonds
            .iter()
            .find(|b| b.id == bond_id)
            .ok_or_else(|| DrawerError::NotFound(format!("Bond {} not found", bond_id.0)))?
            .clone();
        let a1 = self
            .scene
            .atoms
            .iter()
            .find(|a| a.id == bond.a)
            .ok_or_else(|| DrawerError::NotFound("Missing endpoint".into()))?;
        let a2 = self
            .scene
            .atoms
            .iter()
            .find(|a| a.id == bond.b)
            .ok_or_else(|| DrawerError::NotFound("Missing endpoint".into()))?;
        let hx = args
            .get("x")
            .and_then(Value::as_f64)
            .unwrap_or((a1.x + a2.x) * 0.5);
        let hy = args
            .get("y")
            .and_then(Value::as_f64)
            .unwrap_or((a1.y + a2.y) * 0.5 - 20.0);
        let plan = plan_drag_grow_ring(
            &self.scene,
            sides,
            aromatic,
            hx,
            hy,
            None,
            Some(bond_id),
            hx,
            hy,
            bond_len,
        );
        self.clear_selection();
        self.commit_mutation(|draft| apply_hover_plan(draft, &plan, tool))?;
        Ok(())
    }

    fn cmd_draw_chain(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let count = args
            .get("length")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 24) as usize;
        let order = match args.get("order").and_then(Value::as_u64) {
            Some(2) => BondOrder::Double,
            Some(3) => BondOrder::Triple,
            _ => BondOrder::Single,
        };
        let axis = args
            .get("angleDeg")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            .to_radians();
        let from_atom = args.get("fromAtomId").and_then(Value::as_u64).map(AtomId);
        if let Some(aid) = from_atom {
            if !self.scene.atoms.iter().any(|a| a.id == aid) {
                return Err(DrawerError::NotFound(format!("Atom {} not found", aid.0)));
            }
        }
        let start_x = args.get("x").and_then(Value::as_f64).unwrap_or(200.0);
        let start_y = args.get("y").and_then(Value::as_f64).unwrap_or(200.0);
        let bond_len = self.effective_bond_length();

        self.clear_selection();
        let created = self.commit_mutation(|draft| {
            let mut created_ids = Vec::new();
            let (mut prev_id, mut px, mut py, mol_id) = if let Some(aid) = from_atom {
                let parent = draft.atoms.iter().find(|a| a.id == aid).expect("checked");
                (parent.id, parent.x, parent.y, parent.molecule_id.clone())
            } else {
                let mol_id = draft.allocate_molecule_id();
                let id = draft.allocate_atom_id();
                draft
                    .atoms
                    .push(AtomNode::carbon(id, start_x, start_y, mol_id.clone()));
                created_ids.push(id.0);
                (id, start_x, start_y, mol_id)
            };
            for i in 0..count {
                let ang = if count == 1 {
                    axis
                } else {
                    axis + if i % 2 == 0 { -PI / 6.0 } else { PI / 6.0 }
                };
                px += bond_len * ang.cos();
                py += bond_len * ang.sin();
                let id = draft.allocate_atom_id();
                draft
                    .atoms
                    .push(AtomNode::carbon(id, px, py, mol_id.clone()));
                let bid = draft.allocate_bond_id();
                draft.bonds.push(BondEdge::new(
                    bid,
                    prev_id,
                    id,
                    if i == 0 { order } else { BondOrder::Single },
                    BondStereo::None,
                    None,
                ));
                created_ids.push(id.0);
                prev_id = id;
            }
            created_ids
        });
        Ok(json!({ "createdAtomIds": created }))
    }

    fn cmd_draw_template(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'name' parameter.".into()))?;
        let x = args.get("x").and_then(Value::as_f64);
        let y = args.get("y").and_then(Value::as_f64);
        let ids = self.place_ring_template(name, x, y)?;
        let raw_ids: Vec<u64> = ids.into_iter().map(|id| id.0).collect();
        Ok(json!({ "name": name, "createdAtomIds": raw_ids }))
    }

    fn cmd_draw_text(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let id_arg = args.get("id").and_then(Value::as_str).map(str::trim);
        if args.get("delete").and_then(Value::as_bool) == Some(true) {
            let target = id_arg
                .ok_or_else(|| DrawerError::InvalidInput("Missing 'id' for delete.".into()))?;
            if !self.delete_text(target) {
                return Err(DrawerError::NotFound(format!(
                    "Text annotation \"{target}\" not found."
                )));
            }
            return Ok(json!({ "deleted": target, "textCount": self.scene.texts.len() }));
        }
        let patch = parse_text_patch(args);
        if let Some(existing_id) =
            id_arg.filter(|id| !id.is_empty() && self.scene.texts.iter().any(|t| t.id == *id))
        {
            return self.update_existing_text_cmd(existing_id, patch);
        }
        let content = patch
            .content
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'content' parameter.".into()))?;
        let x = patch.x.unwrap_or(260.0);
        let y = patch.y.unwrap_or(200.0);
        let created_id = match id_arg.filter(|s| !s.is_empty()) {
            Some(custom_id) => {
                if content.is_empty() {
                    return Err(DrawerError::InvalidInput(
                        "Text annotation content cannot be empty.".into(),
                    ));
                }
                let cid = custom_id.to_owned();
                let node = TextNode {
                    id: cid.clone(),
                    x,
                    y,
                    content: content.clone(),
                    font_size: patch.font_size,
                    font_family: patch.font_family,
                    fill: patch.fill,
                    bold: patch.bold.unwrap_or(false),
                    italic: patch.italic.unwrap_or(false),
                    underline: patch.underline.unwrap_or(false),
                };
                self.clear_selection();
                self.commit_mutation(|draft| draft.texts.push(node));
                cid
            }
            None => self.commit_new_text_styled(
                x,
                y,
                &content,
                patch.font_size,
                patch.font_family,
                patch.fill,
                patch.bold.unwrap_or(false),
                patch.italic.unwrap_or(false),
                patch.underline.unwrap_or(false),
            )?,
        };
        Ok(json!({
            "id": created_id,
            "content": content,
            "x": x,
            "y": y,
            "textCount": self.scene.texts.len(),
        }))
    }

    fn update_existing_text_cmd(
        &mut self,
        existing_id: &str,
        patch: TextPatch,
    ) -> Result<Value, DrawerError> {
        if let Some(c) = &patch.content {
            if c.is_empty() {
                return Err(DrawerError::InvalidInput(
                    "Text annotation content cannot be empty.".into(),
                ));
            }
        }
        self.clear_selection();
        let target = existing_id.to_owned();
        self.commit_mutation(|draft| {
            if let Some(t) = draft.texts.iter_mut().find(|t| t.id == target) {
                apply_text_patch(t, patch);
            }
        });
        let updated = self
            .scene
            .texts
            .iter()
            .find(|t| t.id == existing_id)
            .expect("exists");
        Ok(json!({
            "id": updated.id,
            "content": updated.content,
            "x": updated.x,
            "y": updated.y,
            "textCount": self.scene.texts.len(),
        }))
    }

    fn cmd_text_update(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let id = args
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'id'.".into()))?;
        if !self.scene.texts.iter().any(|t| t.id == id) {
            return Err(DrawerError::NotFound(format!(
                "Text annotation \"{id}\" not found."
            )));
        }
        let mut patch = parse_text_patch(args);
        patch.font_family = None;
        if let Some(c) = &patch.content {
            if c.is_empty() {
                return Err(DrawerError::InvalidInput(
                    "Text annotation content cannot be empty.".into(),
                ));
            }
        }
        self.clear_selection();
        let target = id.to_owned();
        self.commit_mutation(|draft| {
            if let Some(t) = draft.texts.iter_mut().find(|t| t.id == target) {
                apply_text_patch(t, patch);
            }
        });
        let updated = self
            .scene
            .texts
            .iter()
            .find(|t| t.id == id)
            .expect("exists");
        Ok(json!({
            "id": updated.id,
            "content": updated.content,
            "x": updated.x,
            "y": updated.y,
        }))
    }

    fn cmd_text_delete(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let id = args
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'id'.".into()))?;
        if !self.delete_text(id) {
            return Err(DrawerError::NotFound(format!(
                "Text annotation \"{id}\" not found."
            )));
        }
        Ok(json!({ "deleted": id, "textCount": self.scene.texts.len() }))
    }

    fn cmd_text_insert_styled(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let content = args
            .get("content")
            .or_else(|| args.get("text"))
            .and_then(Value::as_str)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'content' parameter.".into()))?;
        let wx = args.get("x").and_then(Value::as_f64);
        let wy = args.get("y").and_then(Value::as_f64);
        let id = self.insert_styled_text(wx, wy, content)?;
        let bold = args.get("bold").and_then(Value::as_bool);
        let italic = args.get("italic").and_then(Value::as_bool);
        let underline = args.get("underline").and_then(Value::as_bool);
        if bold.is_some() || italic.is_some() || underline.is_some() {
            let tid = id.clone();
            self.commit_mutation(|draft| {
                if let Some(t) = draft.texts.iter_mut().find(|t| t.id == tid) {
                    if let Some(b) = bold {
                        t.bold = b;
                    }
                    if let Some(it) = italic {
                        t.italic = it;
                    }
                    if let Some(ul) = underline {
                        t.underline = ul;
                    }
                }
            });
        }
        Ok(json!({
            "textId": id,
            "textCount": self.scene.texts.len(),
        }))
    }

    fn cmd_draw_add_rect(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let (def_x, def_y, def_w, def_h) = self.default_rect_box();
        let x = args
            .get("x")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(def_x);
        let y = args
            .get("y")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(def_y);
        let width = args
            .get("width")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(def_w);
        let height = args
            .get("height")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(def_h);
        let spec = VisualRectSpec {
            x,
            y,
            width,
            height,
            dashed: args.get("dashed").and_then(Value::as_bool).unwrap_or(true),
            label: args.get("label").and_then(Value::as_str).map(str::to_owned),
            stroke: args
                .get("stroke")
                .and_then(Value::as_str)
                .map(str::to_owned),
            fill: args.get("fill").and_then(Value::as_str).map(str::to_owned),
            stroke_width: args.get("strokeWidth").and_then(Value::as_f64),
        };
        let id = self.add_visual_rect_with_spec(spec);
        Ok(json!({
            "id": id,
            "rectCount": self.scene.rects.len(),
        }))
    }

    fn cmd_shape_style(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let mut patch = ShapeStylePatch::default();
        if let Some(stroke) = args.get("stroke").and_then(Value::as_str) {
            patch.stroke = Some(Some(stroke.to_owned()));
        }
        if args.get("clearFill").and_then(Value::as_bool) == Some(true) {
            patch.fill = Some(None);
        } else if let Some(v) = args.get("fill") {
            if v.is_null() {
                patch.fill = Some(None);
            } else if let Some(s) = v.as_str() {
                patch.fill = Some(Some(s.to_owned()));
            }
        }
        if let Some(sw) = args.get("strokeWidth").and_then(Value::as_f64) {
            patch.stroke_width = Some(sw);
        }
        if let Some(dashed) = args.get("dashed").and_then(Value::as_bool) {
            patch.dashed = Some(dashed);
        }
        if let Some(w) = args.get("width").and_then(Value::as_f64) {
            patch.width = Some(w);
        }
        if let Some(h) = args.get("height").and_then(Value::as_f64) {
            patch.height = Some(h);
        }
        if let Some(l) = args.get("arrowLength").and_then(Value::as_f64) {
            patch.arrow_length = Some(l);
        }
        let changed = self.update_selected_shapes(patch);
        let sel_rects: Vec<&str> = self.selected_rect_ids.iter().map(String::as_str).collect();
        let sel_arrows: Vec<&str> = self.selected_arrow_ids.iter().map(String::as_str).collect();
        Ok(json!({
            "changed": changed,
            "selectedRectIds": sel_rects,
            "selectedArrowIds": sel_arrows,
        }))
    }

    fn cmd_text_style(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let mut patch = super::TextStylePatch::default();
        if args.get("clearFill").and_then(Value::as_bool) == Some(true) {
            patch.fill = Some(None);
        } else if let Some(v) = args.get("fill") {
            if v.is_null() {
                patch.fill = Some(None);
            } else if let Some(s) = v.as_str() {
                patch.fill = Some(Some(s.to_owned()));
            }
        }
        if let Some(fs) = args.get("fontSize").and_then(Value::as_f64) {
            patch.font_size = Some(fs);
        }
        if let Some(ff) = args.get("fontFamily").and_then(Value::as_str) {
            patch.font_family = Some(ff.to_owned());
        }
        if let Some(b) = args.get("bold").and_then(Value::as_bool) {
            patch.bold = Some(b);
        }
        if let Some(i) = args.get("italic").and_then(Value::as_bool) {
            patch.italic = Some(i);
        }
        if let Some(u) = args.get("underline").and_then(Value::as_bool) {
            patch.underline = Some(u);
        }
        let changed = self.update_selected_texts(patch);
        let sel_texts: Vec<&str> = self.selected_text_ids.iter().map(String::as_str).collect();
        Ok(json!({
            "changed": changed,
            "selectedTextIds": sel_texts,
        }))
    }

    fn cmd_molecule_set_safety(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let mol_id = args
            .get("moleculeId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'moleculeId'.".into()))?;
        let h_codes: Vec<String> = args
            .get("hCodes")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let ghs_labels: Option<Vec<String>> =
            args.get("ghsLabels").and_then(Value::as_array).map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
        let signal_word = args
            .get("signalWord")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let data = self.set_molecule_safety(mol_id, h_codes, ghs_labels, signal_word)?;
        Ok(json!({
            "moleculeId": mol_id,
            "ghsLabels": data.ghs_labels,
            "hCodes": data.h_codes,
            "signalWord": data.signal_word,
        }))
    }

    fn cmd_atom_set_element(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let aid = args
            .get("atomId")
            .and_then(Value::as_u64)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'atomId'.".into()))?;
        let el = args
            .get("element")
            .and_then(Value::as_str)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'element'.".into()))?;
        let charge = args.get("charge").and_then(Value::as_i64).map(|c| c as i32);
        let atom_id = AtomId(aid);
        if !self.scene.atoms.iter().any(|a| a.id == atom_id) {
            return Err(DrawerError::NotFound(format!("Atom {aid} not found")));
        }
        self.clear_selection();
        self.commit_mutation(|draft| {
            if let Some(a) = draft.atoms.iter_mut().find(|a| a.id == atom_id) {
                a.element = el.to_owned();
                a.label = None;
                if let Some(ch) = charge {
                    a.charge = ch.clamp(-4, 4);
                }
            }
        });
        Ok(json!({ "atomId": aid, "element": el }))
    }

    fn cmd_atom_set_label(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let aid = args
            .get("atomId")
            .and_then(Value::as_u64)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'atomId'.".into()))?;
        let label = args
            .get("label")
            .and_then(Value::as_str)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'label'.".into()))?;
        let atom_id = AtomId(aid);
        self.apply_atom_label(atom_id, label)?;
        let atom = self.scene.atoms.iter().find(|a| a.id == atom_id);
        Ok(json!({
            "atomId": aid,
            "element": atom.map(|a| a.element.as_str()),
            "label": atom.and_then(|a| a.label.as_deref()),
        }))
    }

    fn cmd_atom_increment_charge(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let aid = args
            .get("atomId")
            .and_then(Value::as_u64)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'atomId'.".into()))?;
        let delta = args
            .get("delta")
            .and_then(Value::as_i64)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'delta'.".into()))?
            as i32;
        let charge = self.increment_atom_charge(AtomId(aid), delta)?;
        Ok(json!({ "atomId": aid, "charge": charge }))
    }

    fn cmd_bond_set_style(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let bid = args
            .get("bondId")
            .and_then(Value::as_u64)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'bondId'.".into()))?;
        let style_str = args
            .get("style")
            .and_then(Value::as_str)
            .ok_or_else(|| DrawerError::InvalidInput("Missing 'style'.".into()))?;
        let style = BondStyleName::parse(style_str)?;
        self.set_bond_style(BondId(bid), style)?;
        Ok(json!({ "bondId": bid, "style": style.as_str() }))
    }

    fn cmd_arrow(&mut self, command_id: &str, args: &Value) -> Result<Value, DrawerError> {
        let wx = args.get("x").and_then(Value::as_f64);
        let wy = args.get("y").and_then(Value::as_f64);
        if command_id == "arrow.insertDefault" {
            let created = self.create_default_reaction_arrow(wx, wy)?;
            Ok(json!({
                "createdArrowId": created,
                "arrowCount": self.scene.arrows.len(),
            }))
        } else {
            let created = self.create_visual_arrow(wx, wy)?;
            Ok(json!({
                "createdArrowId": created,
                "arrowCount": self.scene.arrows.len(),
            }))
        }
    }

    fn cmd_selection_transform(
        &mut self,
        command_id: &str,
        args: &Value,
    ) -> Result<Value, DrawerError> {
        match command_id {
            "selection.set" => {
                if args.get("clear").and_then(Value::as_bool) == Some(true) {
                    self.clear_selection();
                } else if args.get("all").and_then(Value::as_bool) == Some(true) {
                    self.select_all();
                } else {
                    let atom_ids = args.get("atomIds").and_then(Value::as_array).map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_u64)
                            .map(AtomId)
                            .collect::<Vec<_>>()
                    });
                    let text_ids = args.get("textIds").and_then(Value::as_array).map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect::<Vec<_>>()
                    });
                    let rect_ids = args.get("rectIds").and_then(Value::as_array).map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect::<Vec<_>>()
                    });
                    let arrow_ids = args.get("arrowIds").and_then(Value::as_array).map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect::<Vec<_>>()
                    });
                    if atom_ids.is_some()
                        || text_ids.is_some()
                        || rect_ids.is_some()
                        || arrow_ids.is_some()
                    {
                        self.clear_selection();
                        if let Some(ids) = atom_ids {
                            self.selected_atom_ids = ids.into_iter().collect();
                        }
                        if let Some(ids) = text_ids {
                            let valid: std::collections::HashSet<&str> =
                                self.scene.texts.iter().map(|t| t.id.as_str()).collect();
                            self.selected_text_ids = ids
                                .into_iter()
                                .filter(|id| valid.contains(id.as_str()))
                                .collect();
                        }
                        if let Some(ids) = rect_ids {
                            let valid: std::collections::HashSet<&str> =
                                self.scene.rects.iter().map(|r| r.id.as_str()).collect();
                            self.selected_rect_ids = ids
                                .into_iter()
                                .filter(|id| valid.contains(id.as_str()))
                                .collect();
                        }
                        if let Some(ids) = arrow_ids {
                            let valid: std::collections::HashSet<&str> =
                                self.scene.arrows.iter().map(|a| a.id.as_str()).collect();
                            self.selected_arrow_ids = ids
                                .into_iter()
                                .filter(|id| valid.contains(id.as_str()))
                                .collect();
                        }
                        self.selection_version = self.selection_version.wrapping_add(1);
                    }
                }
                let selected: Vec<u64> = self.selected_atom_ids.iter().map(|id| id.0).collect();
                let selected_texts: Vec<&str> =
                    self.selected_text_ids.iter().map(String::as_str).collect();
                Ok(json!({ "selectedAtomIds": selected, "selectedTextIds": selected_texts }))
            }
            "transform.rotate" => {
                let degrees = args
                    .get("degrees")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| DrawerError::InvalidInput("Missing 'degrees'.".into()))?;
                self.rotate_selected(degrees);
                Ok(Value::Null)
            }
            "transform.flip" => {
                let axis_str = args
                    .get("axis")
                    .and_then(Value::as_str)
                    .ok_or_else(|| DrawerError::InvalidInput("Missing 'axis'.".into()))?;
                let axis = match axis_str {
                    "horizontal" => FlipAxis::Horizontal,
                    "vertical" => FlipAxis::Vertical,
                    other => {
                        return Err(DrawerError::InvalidInput(format!(
                            "Invalid flip axis \"{other}\"."
                        )))
                    }
                };
                self.flip_selected(axis);
                Ok(Value::Null)
            }
            "transform.nudge" => {
                let dx = args.get("dx").and_then(Value::as_f64).unwrap_or(0.0);
                let dy = args.get("dy").and_then(Value::as_f64).unwrap_or(0.0);
                self.nudge_selected(dx, dy);
                Ok(Value::Null)
            }
            "transform.duplicate" => {
                self.duplicate_selected();
                Ok(Value::Null)
            }
            "transform.cleanup" => {
                let cleaned = self.clean_selection_or_all()?;
                Ok(json!({ "cleaned": cleaned }))
            }
            "edit.copy" => Ok(json!({ "copied": self.copy_selection() })),
            "edit.cut" => Ok(json!({ "cut": self.cut_selection() })),
            "edit.paste" => {
                let pasted = self.paste_clipboard()?;
                let ids: Vec<u64> = pasted.into_iter().map(|a| a.0).collect();
                Ok(json!({ "pastedAtomIds": ids }))
            }
            _ => unreachable!(),
        }
    }

    fn cmd_ui_state(&mut self, command_id: &str, args: &Value) -> Result<Value, DrawerError> {
        match command_id {
            "theme.set" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| DrawerError::InvalidInput("Missing theme 'id'.".into()))?;
                let active = self.theme_registry.set_active(id)?.clone();
                self.pending_theme_notify = true;
                self.emit_event(
                    "theme.changed",
                    BTreeMap::from([
                        ("id".to_owned(), json!(active.id)),
                        ("isDark".to_owned(), json!(active.is_dark)),
                    ]),
                );
                Ok(json!({ "id": active.id, "isDark": active.is_dark }))
            }
            "panel.set" => self.cmd_panel_set(args),
            "overlay.openElementPicker" => {
                if self.overlay_registry.is_enabled(OverlayId::ElementPicker) {
                    self.overlay_registry
                        .set_open(OverlayId::ElementPicker, true);
                    self.pending_overlay = OverlayRequest::ElementPicker { atom_id: None };
                }
                Ok(json!({ "overlays": self.overlay_registry.list() }))
            }
            "overlay.openRingTemplates" => {
                if self
                    .overlay_registry
                    .is_enabled(OverlayId::RingTemplatePicker)
                {
                    self.overlay_registry
                        .set_open(OverlayId::RingTemplatePicker, true);
                    self.pending_overlay = OverlayRequest::RingTemplates {
                        x: args.get("x").and_then(Value::as_f64),
                        y: args.get("y").and_then(Value::as_f64),
                    };
                }
                Ok(json!({ "overlays": self.overlay_registry.list() }))
            }
            "overlay.openContextMenu" => self.cmd_open_context_menu(args),
            "overlay.closeAll" => {
                self.close_all_overlays();
                Ok(json!({ "overlays": self.overlay_registry.list() }))
            }
            "overlay.toggleHelp" => {
                let next = args
                    .get("open")
                    .and_then(Value::as_bool)
                    .unwrap_or(!self.help_open);
                self.set_help_open(next);
                Ok(json!({ "helpOpen": self.help_open }))
            }
            "overlay.toggleSettings" => {
                let next = args
                    .get("open")
                    .and_then(Value::as_bool)
                    .unwrap_or(!self.settings_open);
                self.set_settings_open(next);
                Ok(json!({ "settingsOpen": self.settings_open }))
            }
            "overlay.toggleTextPanel" => {
                let next = args
                    .get("open")
                    .and_then(Value::as_bool)
                    .unwrap_or(!self.text_panel_open);
                self.set_text_panel_open(next);
                Ok(json!({ "textPanelOpen": self.text_panel_open }))
            }
            _ => unreachable!(),
        }
    }

    fn cmd_panel_set(&mut self, args: &Value) -> Result<Value, DrawerError> {
        let id = args
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| DrawerError::InvalidInput("Missing panel 'id'.".into()))?;
        if let Some(enabled) = args.get("enabled").and_then(Value::as_bool) {
            self.panel_registry.set_enabled(id, enabled);
        }
        if let Some(open) = args.get("open").and_then(Value::as_bool) {
            self.panel_registry.set_open(id, open);
        }
        let list: Vec<PanelState> = self.panel_registry.list().to_vec();
        self.emit_event(
            "panels.changed",
            BTreeMap::from([("panels".to_owned(), json!(list))]),
        );
        Ok(json!({
            "id": id,
            "open": self.panel_registry.is_open(id),
            "enabled": self.panel_registry.is_enabled(id),
        }))
    }

    fn cmd_open_context_menu(&mut self, args: &Value) -> Result<Value, DrawerError> {
        if self.overlay_registry.is_enabled(OverlayId::ContextMenu) {
            let atom_id = args.get("atomId").and_then(Value::as_u64).map(AtomId);
            let bond_id = if atom_id.is_none() {
                args.get("bondId").and_then(Value::as_u64).map(BondId)
            } else {
                None
            };
            let (wx, wy) = self.resolve_context_menu_pos(atom_id, bond_id, args);
            let scr = self.camera.world_to_screen(wx, wy);
            self.overlay_registry.set_open(OverlayId::ContextMenu, true);
            self.pending_overlay = OverlayRequest::ContextMenu {
                atom_id,
                bond_id,
                wx,
                wy,
                client_x: scr.x,
                client_y: scr.y,
            };
        }
        Ok(json!({ "overlays": self.overlay_registry.list() }))
    }

    fn resolve_context_menu_pos(
        &self,
        atom_id: Option<AtomId>,
        bond_id: Option<BondId>,
        args: &Value,
    ) -> (f64, f64) {
        if let Some(aid) = atom_id {
            if let Some(a) = self.scene.atoms.iter().find(|a| a.id == aid) {
                return (a.x, a.y);
            }
        } else if let Some(bid) = bond_id {
            if let Some(b) = self.scene.bonds.iter().find(|b| b.id == bid) {
                if let (Some(a1), Some(a2)) = (
                    self.scene.atoms.iter().find(|a| a.id == b.a),
                    self.scene.atoms.iter().find(|a| a.id == b.b),
                ) {
                    return ((a1.x + a2.x) * 0.5, (a1.y + a2.y) * 0.5);
                }
            }
        }
        (
            args.get("x").and_then(Value::as_f64).unwrap_or(220.0),
            args.get("y").and_then(Value::as_f64).unwrap_or(180.0),
        )
    }

    fn cmd_io(&mut self, command_id: &str, args: &Value) -> Result<Value, DrawerError> {
        match command_id {
            "io.exportV3" => Ok(Value::String(scene_to_v3_json(&self.scene)?)),
            "io.importV3" => {
                let raw = args
                    .get("json")
                    .and_then(Value::as_str)
                    .ok_or_else(|| DrawerError::InvalidInput("Missing 'json' string.".into()))?;
                let parsed = v3_json_to_scene(raw)?;
                self.clear_selection();
                self.commit_mutation(|draft| {
                    *draft = parsed;
                });
                Ok(json!({
                    "atomCount": self.scene.atoms.len(),
                    "bondCount": self.scene.bonds.len(),
                }))
            }
            "io.exportCdxml" => {
                let mol_id = args.get("moleculeId").and_then(Value::as_str);
                let cdxml =
                    export_scene_cdxml(&self.scene, mol_id).map_err(DrawerError::InvalidInput)?;
                Ok(Value::String(cdxml))
            }
            "io.exportSdf" => {
                let mol_id = args.get("moleculeId").and_then(Value::as_str);
                Ok(Value::String(export_scene_sdf(&self.scene, mol_id)))
            }
            "io.importAuto" => {
                let text = args
                    .get("content")
                    .or_else(|| args.get("text"))
                    .or_else(|| args.get("input"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        DrawerError::InvalidInput("Missing 'content' parameter.".into())
                    })?;
                let hint = args.get("filename").and_then(Value::as_str);
                let replace = args
                    .get("replace")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let (fmt, ids) = self.import_text_auto(text, hint, replace)?;
                let atom_ids: Vec<u64> = ids.into_iter().map(|a| a.0).collect();
                Ok(json!({
                    "format": format!("{fmt:?}"),
                    "atomIds": atom_ids,
                    "atomCount": atom_ids.len(),
                }))
            }
            "io.importSmiles" => self.cmd_import_format(args, "smiles", ChemicalFormat::Smiles),
            "io.importMol" => self.cmd_import_format(args, "mol", ChemicalFormat::MolV2000),
            "io.importSdf" => self.cmd_import_format(args, "sdf", ChemicalFormat::Sdf),
            "io.importCdxml" => self.cmd_import_format(args, "cdxml", ChemicalFormat::Cdxml),
            _ => unreachable!(),
        }
    }

    fn cmd_import_format(
        &mut self,
        args: &Value,
        key: &str,
        fmt: ChemicalFormat,
    ) -> Result<Value, DrawerError> {
        let raw = args
            .get(key)
            .or_else(|| args.get("content"))
            .or_else(|| args.get("text"))
            .and_then(Value::as_str)
            .ok_or_else(|| DrawerError::InvalidInput(format!("Missing '{key}' parameter.")))?;
        let replace = args
            .get("replace")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let scene = self.codec_registry.decode(fmt, raw)?;
        let ids = self.import_fragment(scene, replace)?;
        let atom_ids: Vec<u64> = ids.into_iter().map(|a| a.0).collect();
        Ok(json!({ "atomIds": atom_ids, "atomCount": atom_ids.len() }))
    }

    fn cmd_view_settings_tour(
        &mut self,
        command_id: &str,
        args: &Value,
    ) -> Result<Value, DrawerError> {
        match command_id {
            "view.setStereoLabels" => {
                let next = args
                    .get("enabled")
                    .or_else(|| args.get("show"))
                    .and_then(Value::as_bool)
                    .unwrap_or(!self.show_stereo_labels);
                self.set_show_stereo_labels(next);
                Ok(json!({
                    "showStereoLabels": self.show_stereo_labels,
                    "annotations": self.stereo_annotations(),
                }))
            }
            "view.setRoleBadges" => {
                let next = args
                    .get("enabled")
                    .or_else(|| args.get("show"))
                    .and_then(Value::as_bool)
                    .unwrap_or(!self.show_role_badges);
                self.set_show_role_badges(next);
                Ok(json!({ "showRoleBadges": self.show_role_badges }))
            }
            "view.zoomIn" => {
                self.zoom_in();
                Ok(json!({ "zoomPercent": self.zoom_percent(), "scale": self.camera.scale }))
            }
            "view.zoomOut" => {
                self.zoom_out();
                Ok(json!({ "zoomPercent": self.zoom_percent(), "scale": self.camera.scale }))
            }
            "view.zoomReset" => {
                self.zoom_reset();
                Ok(json!({ "zoomPercent": self.zoom_percent(), "scale": self.camera.scale }))
            }
            "view.zoomFit" => {
                self.zoom_to_fit();
                Ok(json!({ "zoomPercent": self.zoom_percent(), "scale": self.camera.scale }))
            }
            "settings.get" => Ok(self.settings_payload()),
            "settings.update" => {
                self.update_style(args);
                Ok(self.settings_payload())
            }
            "settings.reset" => {
                self.reset_style();
                Ok(self.settings_payload())
            }
            "help.search" => {
                let query = args.get("query").and_then(Value::as_str).unwrap_or("");
                self.set_help_query(query);
                let categories = search_help_categories(query);
                Ok(json!({
                    "query": self.help_query,
                    "categories": categories,
                    "count": categories.len(),
                }))
            }
            "tour.start" => {
                self.tour.start();
                Ok(self.tour.to_json())
            }
            "tour.next" => {
                self.tour.next();
                Ok(self.tour.to_json())
            }
            "tour.prev" => {
                self.tour.prev();
                Ok(self.tour.to_json())
            }
            "tour.close" => {
                let completed = args
                    .get("completed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.tour.close(completed);
                Ok(self.tour.to_json())
            }
            "tour.reset" => {
                self.tour.reset();
                Ok(self.tour.to_json())
            }
            _ => unreachable!(),
        }
    }

    fn settings_payload(&self) -> Value {
        json!({
            "style": self.style,
            "showStereoLabels": self.show_stereo_labels,
            "showRoleBadges": self.show_role_badges,
        })
    }
}

struct TextPatch {
    content: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    font_size: Option<f64>,
    font_family: Option<String>,
    fill: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
}

fn parse_text_patch(args: &Value) -> TextPatch {
    TextPatch {
        content: args
            .get("content")
            .or_else(|| args.get("text"))
            .and_then(Value::as_str)
            .map(str::trim)
            .map(str::to_owned),
        x: args
            .get("x")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite()),
        y: args
            .get("y")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite()),
        font_size: args
            .get("fontSize")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.0),
        font_family: args
            .get("fontFamily")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        fill: args
            .get("fill")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        bold: args.get("bold").and_then(Value::as_bool),
        italic: args.get("italic").and_then(Value::as_bool),
        underline: args.get("underline").and_then(Value::as_bool),
    }
}

fn apply_text_patch(t: &mut TextNode, patch: TextPatch) {
    if let Some(c) = patch.content {
        t.content = c;
    }
    if let Some(nx) = patch.x {
        t.x = nx;
    }
    if let Some(ny) = patch.y {
        t.y = ny;
    }
    if let Some(fs) = patch.font_size {
        t.font_size = Some(fs);
    }
    if let Some(ff) = patch.font_family {
        t.font_family = Some(ff);
    }
    if let Some(fl) = patch.fill {
        t.fill = Some(fl);
    }
    if let Some(b) = patch.bold {
        t.bold = b;
    }
    if let Some(it) = patch.italic {
        t.italic = it;
    }
    if let Some(ul) = patch.underline {
        t.underline = ul;
    }
}
