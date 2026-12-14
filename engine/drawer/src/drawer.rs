//! Public [`SnapChemDrawer`] handle composing [`DrawerSession`] and optional
//! `wasm32` [`crate::dom_shell::DomShell`] with reentrancy-safe callback dispatch.

#[cfg(target_arch = "wasm32")]
use crate::dom_shell::{DomActions, DomShell};
use crate::export::{
    export_scene_cdxml, export_scene_mol_v2000, export_scene_sdf, export_scene_smiles,
    export_scene_svg_with_shapes_stereo_and_style,
};
use crate::render_cache::PlacedAtomLabel;
use crate::session::{
    BondStyleName, DrawerError, DrawerOptions, DrawerSession, HoverSummary, PointerKind,
    StoichiometricFragmentSummary,
};
#[cfg(target_arch = "wasm32")]
use crate::session::{InteractionState, OverlayRequest, SelectionMode};
use serde_json::{json, Value};
use snapdraw_core::codec::{ChemicalCodec, ChemicalFormat, CodecDescriptor, EncodeOptions};
use snapdraw_core::experiment::ExperimentMoleculeSync;
use snapdraw_core::ghs::GhsSafetyData;
use snapdraw_core::model::{
    scene_to_v3_json, v3_json_to_scene, AtomId, BondId, MoleculeId, Point, SceneSnapshot,
};
#[cfg(target_arch = "wasm32")]
use snapdraw_core::registries::OverlayId;
use snapdraw_core::registries::{
    AgentEvent, AgentManifest, AgentSnapshot, CommandExecutionResult, PanelState, ThemeDefinition,
};
#[cfg(target_arch = "wasm32")]
use snapdraw_core::scene::{dist_to_segment, FlipAxis, HIT_ATOM_RADIUS, HIT_BOND_DISTANCE};
use snapdraw_core::stereo::StereoAnnotation;
use std::cell::RefCell;
use std::collections::BTreeMap;
#[cfg(target_arch = "wasm32")]
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

type SceneCb = Rc<dyn Fn(&SceneSnapshot)>;
type ThemeCb = Rc<dyn Fn(&ThemeDefinition)>;
type EventCb = Rc<dyn Fn(&AgentEvent)>;

#[derive(Default)]
struct Callbacks {
    scene: Vec<SceneCb>,
    theme: Vec<ThemeCb>,
    event: Vec<EventCb>,
}

struct DrawerInner {
    session: RefCell<DrawerSession>,
    callbacks: RefCell<Callbacks>,
    #[cfg(target_arch = "wasm32")]
    dom: RefCell<Option<DomShell>>,
}

/// Composable chemical structure drawer usable standalone (`#/drawer`),
/// embedded inside the ELN notebook (`#/workspace`), or headless in native Rust tests.
#[derive(Clone)]
pub struct SnapChemDrawer {
    inner: Rc<DrawerInner>,
}

impl Default for SnapChemDrawer {
    fn default() -> Self {
        Self::new(DrawerOptions::default())
    }
}

impl SnapChemDrawer {
    /// Construct a new drawer session (call [`SnapChemDrawer::mount`] on `wasm32` to render into DOM).
    #[must_use]
    pub fn new(options: DrawerOptions) -> Self {
        Self {
            inner: Rc::new(DrawerInner {
                session: RefCell::new(DrawerSession::new(options)),
                callbacks: RefCell::new(Callbacks::default()),
                #[cfg(target_arch = "wasm32")]
                dom: RefCell::new(None),
            }),
        }
    }

    fn flush_sync_and_notify(&self, redraw: bool) {
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(dom) = self.inner.dom.borrow_mut().as_mut() {
                let mut sess = self.inner.session.borrow_mut();
                let _ = dom.sync(&sess);
                let _ = dom.fulfill_pending_overlay(&mut sess);
                if redraw {
                    let _ = dom.render_now(&mut sess);
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = redraw;

        let (scene_opt, theme_opt, events) = {
            let mut sess = self.inner.session.borrow_mut();
            let s = if sess.pending_scene_notify {
                sess.pending_scene_notify = false;
                Some(sess.scene.clone())
            } else {
                None
            };
            let t = if sess.pending_theme_notify {
                sess.pending_theme_notify = false;
                Some(sess.theme_registry.active().clone())
            } else {
                None
            };
            let evs = sess.take_pending_events();
            (s, t, evs)
        };

        if scene_opt.is_some() || theme_opt.is_some() || !events.is_empty() {
            let (scene_cbs, theme_cbs, event_cbs) = {
                let cbs = self.inner.callbacks.borrow();
                (cbs.scene.clone(), cbs.theme.clone(), cbs.event.clone())
            };
            if let Some(scene) = &scene_opt {
                for cb in &scene_cbs {
                    cb(scene);
                }
            }
            if let Some(theme) = &theme_opt {
                for cb in &theme_cbs {
                    cb(theme);
                }
            }
            for ev in &events {
                for cb in &event_cbs {
                    cb(ev);
                }
            }
        }
    }

    /// Mount the full Rust DOM & Canvas2D viewport into `host`.
    #[cfg(target_arch = "wasm32")]
    pub fn mount(&self, host: &web_sys::Element) -> Result<(), DrawerError> {
        self.unmount();
        {
            let mut sess = self.inner.session.borrow_mut();
            sess.has_dom_text_editor = true;
            if let Some(mql) = web_sys::window()
                .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
            {
                sess.theme_registry.set_system_prefers_dark(mql.matches());
            }
            if !sess.minimal {
                if let Some(raw) = web_sys::window()
                    .and_then(|w| w.local_storage().ok().flatten())
                    .and_then(|ls| ls.get_item("snapdraw-settings").ok().flatten())
                {
                    if let Ok(saved) = serde_json::from_str::<Value>(&raw) {
                        sess.update_style(&saved);
                    }
                }
            }
        }
        let actions = self.build_dom_actions();
        let mut shell = {
            let sess = self.inner.session.borrow();
            DomShell::mount(host, &sess, actions).map_err(|e| DrawerError::Dom(format!("{e:?}")))?
        };
        let (w, h, dpr) = shell.stage_dimensions();
        if w > 0.0 && h > 0.0 {
            {
                let mut sess = self.inner.session.borrow_mut();
                sess.camera.width = w;
                sess.camera.height = h;
            }
            shell.resize(w, h, dpr);
        }
        *self.inner.dom.borrow_mut() = Some(shell);
        self.flush_sync_and_notify(true);
        Ok(())
    }

    /// Unmount any active DOM shell and clean up listeners/overlays.
    pub fn unmount(&self) {
        #[cfg(target_arch = "wasm32")]
        {
            self.inner.dom.borrow_mut().take();
        }
        let mut sess = self.inner.session.borrow_mut();
        sess.has_dom_text_editor = false;
        sess.close_all_overlays();
    }

    /// Alias for [`SnapChemDrawer::unmount`], releasing DOM resources and callbacks.
    pub fn destroy(&self) {
        self.unmount();
        let mut cbs = self.inner.callbacks.borrow_mut();
        cbs.scene.clear();
        cbs.theme.clear();
        cbs.event.clear();
    }

    /// Sidebar bottom slot (`ReactionSummarySidebar`) inside the unified 1152px frame.
    #[cfg(target_arch = "wasm32")]
    #[must_use]
    pub fn sidebar_bottom_slot(&self) -> Option<web_sys::Element> {
        self.inner
            .dom
            .borrow()
            .as_ref()
            .map(DomShell::sidebar_bottom_slot)
    }

    /// Show or hide the split sidebar bottom panel (`ReactionSummarySidebar` + drag divider).
    #[cfg(target_arch = "wasm32")]
    pub fn set_sidebar_bottom_visible(&self, visible: bool) {
        if let Some(dom) = self.inner.dom.borrow().as_ref() {
            dom.set_sidebar_bottom_visible(visible);
        }
    }

    /// Canvas viewport swap overlay slot (`ReagentTable` `TABLE`<->`CANVAS` swap).
    #[cfg(target_arch = "wasm32")]
    #[must_use]
    pub fn reagent_overlay_slot(&self) -> Option<web_sys::Element> {
        self.inner
            .dom
            .borrow()
            .as_ref()
            .map(DomShell::reagent_overlay_slot)
    }

    /// Update toolbar/navbar visibility when `ReagentTable` expands over the workspace.
    #[cfg(target_arch = "wasm32")]
    pub fn set_table_expanded(&self, expanded: bool) {
        if let Some(dom) = self.inner.dom.borrow().as_ref() {
            dom.set_table_expanded(expanded);
        }
    }

    /// Docked bottom `NotebookToolbar` slot inside the unified 1152px frame (Notebook mode only).
    #[cfg(target_arch = "wasm32")]
    #[must_use]
    pub fn notebook_toolbar_slot(&self) -> Option<web_sys::Element> {
        self.inner
            .dom
            .borrow()
            .as_ref()
            .map(DomShell::notebook_toolbar_slot)
    }

    /// Canvas stage wrapper element (`data-testid="rust-canvas-stage"`).
    #[cfg(target_arch = "wasm32")]
    #[must_use]
    pub fn stage_element(&self) -> Option<web_sys::Element> {
        self.inner
            .dom
            .borrow()
            .as_ref()
            .map(DomShell::stage_element)
    }

    #[must_use]
    pub fn scene(&self) -> SceneSnapshot {
        self.inner.session.borrow().scene.clone()
    }

    /// Replace the active scene cleanly (clearing undo history and not re-emitting a dirty loop).
    pub fn set_scene(&self, scene: SceneSnapshot) {
        self.load_scene(scene, true, false);
    }

    /// Replace the active scene with explicit history & change-notification control.
    pub fn load_scene(&self, scene: SceneSnapshot, clear_history: bool, notify: bool) {
        self.inner
            .session
            .borrow_mut()
            .load_scene(scene, clear_history, notify);
        self.flush_sync_and_notify(true);
    }

    pub fn export_v3(&self) -> Result<String, DrawerError> {
        let sess = self.inner.session.borrow();
        Ok(scene_to_v3_json(&sess.scene)?)
    }

    /// Import SnapDraw v3 JSON onto the canvas as one atomic undoable step.
    pub fn import_v3(&self, v3_json: &str) -> Result<(), DrawerError> {
        let parsed = v3_json_to_scene(v3_json)?;
        {
            let mut sess = self.inner.session.borrow_mut();
            sess.clear_selection();
            sess.commit_mutation(|draft| {
                *draft = parsed;
            });
        }
        self.flush_sync_and_notify(true);
        Ok(())
    }

    #[must_use]
    pub fn export_svg(&self) -> String {
        let mut sess = self.inner.session.borrow_mut();
        let is_dark = sess.theme_registry.active().is_dark;
        let show_stereo = sess.show_stereo_labels;
        let bond = sess.theme_registry.active().canvas.bond.clone();
        let bg = sess.theme_registry.active().canvas.bg.clone();
        let style = sess.style.clone();
        let cache = sess.ensure_render_cache_headless().clone();
        let empty = std::collections::HashSet::new();
        export_scene_svg_with_shapes_stereo_and_style(
            &sess.scene,
            &cache,
            is_dark,
            &bond,
            &bg,
            crate::export::ExportScope::All,
            &empty,
            &empty,
            show_stereo,
            &style,
        )
    }

    #[must_use]
    pub fn export_mol(&self) -> String {
        let sess = self.inner.session.borrow();
        export_scene_mol_v2000(&sess.scene, None)
    }

    #[must_use]
    pub fn export_sdf(&self) -> String {
        let sess = self.inner.session.borrow();
        export_scene_sdf(&sess.scene, None)
    }

    pub fn export_cdxml(&self) -> Result<String, DrawerError> {
        let sess = self.inner.session.borrow();
        export_scene_cdxml(&sess.scene, None).map_err(DrawerError::InvalidInput)
    }

    #[must_use]
    pub fn export_smiles(&self) -> String {
        let sess = self.inner.session.borrow();
        export_scene_smiles(&sess.scene, None)
    }

    #[must_use]
    pub fn codecs(&self) -> Vec<CodecDescriptor> {
        self.inner.session.borrow().codec_registry.descriptors()
    }

    pub fn register_codec(&self, codec: Arc<dyn ChemicalCodec>) {
        self.inner
            .session
            .borrow_mut()
            .codec_registry
            .register(codec);
    }

    pub fn export_format(
        &self,
        format: ChemicalFormat,
        mut options: EncodeOptions,
    ) -> Result<String, DrawerError> {
        let sess = self.inner.session.borrow();
        if options.background_hex.is_none() || options.stroke_hex.is_none() {
            let active = sess.theme_registry.active();
            if options.background_hex.is_none() {
                options.background_hex = Some(active.canvas.bg.clone());
            }
            if options.stroke_hex.is_none() {
                options.stroke_hex = Some(active.canvas.bond.clone());
            }
            options.include_theme_background = active.is_dark;
        }
        sess.codec_registry
            .encode(format, &sess.scene, &options)
            .map_err(DrawerError::from)
    }

    pub fn import_format(&self, format: ChemicalFormat, input: &str) -> Result<(), DrawerError> {
        let parsed = self
            .inner
            .session
            .borrow()
            .codec_registry
            .decode(format, input)?;
        {
            let mut sess = self.inner.session.borrow_mut();
            sess.clear_selection();
            sess.commit_mutation(|draft| {
                *draft = parsed;
            });
        }
        self.flush_sync_and_notify(true);
        Ok(())
    }

    pub fn commit_new_text(&self, wx: f64, wy: f64, content: &str) -> Result<String, DrawerError> {
        let id = self
            .inner
            .session
            .borrow_mut()
            .commit_new_text(wx, wy, content, None, None, None)?;
        self.flush_sync_and_notify(true);
        Ok(id)
    }

    pub fn commit_edit_text(&self, id: &str, content: &str) -> Result<bool, DrawerError> {
        let changed = self
            .inner
            .session
            .borrow_mut()
            .commit_edit_text(id, content)?;
        self.flush_sync_and_notify(true);
        Ok(changed)
    }

    pub fn delete_text(&self, id: &str) -> bool {
        let deleted = self.inner.session.borrow_mut().delete_text(id);
        if deleted {
            self.flush_sync_and_notify(true);
        }
        deleted
    }

    pub fn delete_molecule(&self, id: &str) -> bool {
        let mid = MoleculeId::new(id);
        let existed = self
            .inner
            .session
            .borrow()
            .scene
            .atoms
            .iter()
            .any(|a| a.molecule_id == mid);
        if existed {
            self.inner.session.borrow_mut().delete_molecule(&mid);
            self.flush_sync_and_notify(true);
        }
        existed
    }

    pub fn set_molecule_safety(
        &self,
        mol_id: &str,
        h_codes: Vec<String>,
        ghs_labels: Option<Vec<String>>,
        signal_word: Option<String>,
    ) -> Result<GhsSafetyData, DrawerError> {
        let res = self.inner.session.borrow_mut().set_molecule_safety(
            mol_id,
            h_codes,
            ghs_labels,
            signal_word,
        )?;
        self.flush_sync_and_notify(true);
        Ok(res)
    }

    #[cfg(target_arch = "wasm32")]
    #[must_use]
    pub fn export_png_data_url(&self) -> Option<String> {
        self.inner
            .dom
            .borrow()
            .as_ref()
            .and_then(DomShell::export_png_data_url)
    }

    pub fn select_atoms(&self, atom_ids: &[AtomId]) {
        self.inner.session.borrow_mut().select_atoms(atom_ids);
        self.flush_sync_and_notify(true);
    }

    #[must_use]
    pub fn selected_atom_ids(&self) -> Vec<AtomId> {
        self.inner.session.borrow().selected_atom_ids()
    }

    pub fn set_tool(&self, tool: &str) -> Result<(), DrawerError> {
        self.inner.session.borrow_mut().set_tool(tool)?;
        self.flush_sync_and_notify(true);
        Ok(())
    }

    #[must_use]
    pub fn active_tool(&self) -> String {
        self.inner.session.borrow().active_tool.clone()
    }

    pub fn set_theme(&self, theme_id: &str) -> Result<ThemeDefinition, DrawerError> {
        let active = {
            let mut sess = self.inner.session.borrow_mut();
            let active = sess.theme_registry.set_active(theme_id)?.clone();
            sess.pending_theme_notify = true;
            sess.emit_event(
                "theme.changed",
                BTreeMap::from([
                    ("id".to_owned(), json!(active.id)),
                    ("isDark".to_owned(), json!(active.is_dark)),
                ]),
            );
            active
        };
        self.flush_sync_and_notify(true);
        Ok(active)
    }

    pub fn set_system_prefers_dark(&self, prefers_dark: bool) {
        {
            let mut sess = self.inner.session.borrow_mut();
            sess.theme_registry.set_system_prefers_dark(prefers_dark);
            if sess.theme_registry.mode() == "auto" {
                sess.pending_theme_notify = true;
            }
        }
        self.flush_sync_and_notify(true);
    }

    pub fn register_theme(&self, theme: ThemeDefinition) {
        {
            let mut sess = self.inner.session.borrow_mut();
            sess.theme_registry.register(theme);
        }
        self.flush_sync_and_notify(false);
    }

    #[must_use]
    pub fn list_themes(&self) -> Vec<String> {
        self.inner
            .session
            .borrow()
            .theme_registry
            .list()
            .iter()
            .map(|t| t.id.clone())
            .collect()
    }

    #[must_use]
    pub fn active_theme(&self) -> ThemeDefinition {
        self.inner.session.borrow().theme_registry.active().clone()
    }

    #[must_use]
    pub fn theme_mode(&self) -> String {
        self.inner.session.borrow().theme_registry.mode().to_owned()
    }

    pub fn undo(&self) -> bool {
        let changed = self.inner.session.borrow_mut().undo();
        if changed {
            self.flush_sync_and_notify(true);
        }
        changed
    }

    pub fn redo(&self) -> bool {
        let changed = self.inner.session.borrow_mut().redo();
        if changed {
            self.flush_sync_and_notify(true);
        }
        changed
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.inner.session.borrow().history.can_undo()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.inner.session.borrow().history.can_redo()
    }

    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.inner.session.borrow().history.undo_depth()
    }

    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.inner.session.borrow().history.redo_depth()
    }

    pub fn clear_canvas(&self) {
        self.inner.session.borrow_mut().clear_canvas();
        self.flush_sync_and_notify(true);
    }

    pub fn place_ring_template(
        &self,
        name: &str,
        x: Option<f64>,
        y: Option<f64>,
    ) -> Result<Vec<AtomId>, DrawerError> {
        let ids = self
            .inner
            .session
            .borrow_mut()
            .place_ring_template(name, x, y)?;
        self.flush_sync_and_notify(true);
        Ok(ids)
    }

    pub fn apply_atom_label(&self, atom_id: AtomId, label: &str) -> Result<(), DrawerError> {
        self.inner
            .session
            .borrow_mut()
            .apply_atom_label(atom_id, label)?;
        self.flush_sync_and_notify(true);
        Ok(())
    }

    pub fn apply_atom_element(&self, atom_id: AtomId, element: &str) -> Result<(), DrawerError> {
        self.inner
            .session
            .borrow_mut()
            .apply_atom_element(atom_id, element)?;
        self.flush_sync_and_notify(true);
        Ok(())
    }

    pub fn increment_atom_charge(&self, atom_id: AtomId, delta: i32) -> Result<i32, DrawerError> {
        let charge = self
            .inner
            .session
            .borrow_mut()
            .increment_atom_charge(atom_id, delta)?;
        self.flush_sync_and_notify(true);
        Ok(charge)
    }

    pub fn set_bond_style(&self, bond_id: BondId, style: BondStyleName) -> Result<(), DrawerError> {
        self.inner
            .session
            .borrow_mut()
            .set_bond_style(bond_id, style)?;
        self.flush_sync_and_notify(true);
        Ok(())
    }

    pub fn open_element_picker(&self) {
        let _ = self.execute_drawer_command("overlay.openElementPicker", json!({}));
    }

    pub fn open_ring_templates(&self, x: Option<f64>, y: Option<f64>) {
        let _ = self.execute_drawer_command("overlay.openRingTemplates", json!({ "x": x, "y": y }));
    }

    pub fn open_context_menu(
        &self,
        atom_id: Option<AtomId>,
        bond_id: Option<BondId>,
        x: Option<f64>,
        y: Option<f64>,
    ) {
        let _ = self.execute_drawer_command(
            "overlay.openContextMenu",
            json!({
                "atomId": atom_id.map(|a| a.0),
                "bondId": bond_id.map(|b| b.0),
                "x": x,
                "y": y,
            }),
        );
    }

    pub fn close_all_overlays(&self) {
        let _ = self.execute_drawer_command("overlay.closeAll", json!({}));
    }

    pub fn load_benchmark_grid(&self, count: usize) {
        self.inner.session.borrow_mut().load_benchmark_grid(count);
        self.flush_sync_and_notify(true);
    }

    pub fn pan_and_render(&self, dx: f64, dy: f64) {
        self.inner.session.borrow_mut().camera.pan_by(dx, dy);
        self.flush_sync_and_notify(true);
    }

    pub fn zoom_at(&self, sx: f64, sy: f64, factor: f64) {
        self.inner
            .session
            .borrow_mut()
            .camera
            .zoom_at(sx, sy, factor);
        self.flush_sync_and_notify(true);
    }

    pub fn handle_wheel(&self, sx: f64, sy: f64, dx: f64, dy: f64, ctrl_or_meta: bool) {
        self.inner
            .session
            .borrow_mut()
            .handle_wheel(sx, sy, dx, dy, ctrl_or_meta);
        self.flush_sync_and_notify(true);
    }

    pub fn reset_view(&self) {
        self.inner.session.borrow_mut().camera.reset();
        self.flush_sync_and_notify(true);
    }

    pub fn zoom_to_fit(&self) {
        self.inner.session.borrow_mut().zoom_to_fit();
        self.flush_sync_and_notify(true);
    }

    pub fn zoom_to_fit_max(&self, max_scale: f64) {
        self.inner.session.borrow_mut().zoom_to_fit_max(max_scale);
        self.flush_sync_and_notify(true);
    }

    pub fn recenter_view(&self) {
        self.inner.session.borrow_mut().recenter_view();
        self.flush_sync_and_notify(true);
    }

    pub fn zoom_in(&self) {
        self.inner.session.borrow_mut().zoom_in();
        self.flush_sync_and_notify(true);
    }

    pub fn zoom_out(&self) {
        self.inner.session.borrow_mut().zoom_out();
        self.flush_sync_and_notify(true);
    }

    #[must_use]
    pub fn zoom_percent(&self) -> i32 {
        self.inner.session.borrow().zoom_percent()
    }

    pub fn copy_selection(&self) -> bool {
        let copied = self.inner.session.borrow_mut().copy_selection();
        if copied {
            self.flush_sync_and_notify(false);
        }
        copied
    }

    pub fn cut_selection(&self) -> bool {
        let cut = self.inner.session.borrow_mut().cut_selection();
        if cut {
            self.flush_sync_and_notify(true);
        }
        cut
    }

    pub fn paste_clipboard(&self) -> Result<Vec<AtomId>, DrawerError> {
        let ids = self.inner.session.borrow_mut().paste_clipboard()?;
        self.flush_sync_and_notify(true);
        Ok(ids)
    }

    pub fn clean_2d(&self) -> Result<bool, DrawerError> {
        let changed = self.inner.session.borrow_mut().clean_selection_or_all()?;
        if changed {
            self.flush_sync_and_notify(true);
        }
        Ok(changed)
    }

    pub fn import_text_auto(
        &self,
        text: &str,
        filename_hint: Option<&str>,
        replace: bool,
    ) -> Result<(ChemicalFormat, Vec<AtomId>), DrawerError> {
        let res = self
            .inner
            .session
            .borrow_mut()
            .import_text_auto(text, filename_hint, replace)?;
        self.flush_sync_and_notify(true);
        Ok(res)
    }

    #[must_use]
    pub fn stereo_annotations(&self) -> Vec<StereoAnnotation> {
        self.inner.session.borrow().stereo_annotations()
    }

    #[must_use]
    pub fn show_stereo_labels(&self) -> bool {
        self.inner.session.borrow().show_stereo_labels
    }

    pub fn set_show_stereo_labels(&self, show: bool) {
        self.inner.session.borrow_mut().set_show_stereo_labels(show);
        self.persist_settings_if_mounted(false);
        self.flush_sync_and_notify(true);
    }

    #[must_use]
    pub fn show_role_badges(&self) -> bool {
        self.inner.session.borrow().show_role_badges
    }

    pub fn set_show_role_badges(&self, show: bool) {
        self.inner.session.borrow_mut().set_show_role_badges(show);
        self.flush_sync_and_notify(false);
    }

    #[must_use]
    pub fn help_open(&self) -> bool {
        self.inner.session.borrow().help_open
    }

    pub fn set_help_open(&self, open: bool) {
        self.inner.session.borrow_mut().set_help_open(open);
        self.flush_sync_and_notify(false);
    }

    #[must_use]
    pub fn style(&self) -> crate::render_cache::EditorStyleSettings {
        self.inner.session.borrow().style.clone()
    }

    pub fn update_style(&self, patch: Value) {
        self.inner.session.borrow_mut().update_style(&patch);
        self.persist_settings_if_mounted(false);
        self.flush_sync_and_notify(true);
    }

    pub fn reset_style(&self) {
        self.inner.session.borrow_mut().reset_style();
        self.persist_settings_if_mounted(true);
        self.flush_sync_and_notify(true);
    }

    fn persist_settings_if_mounted(&self, reset: bool) {
        #[cfg(target_arch = "wasm32")]
        {
            if self.inner.dom.borrow().is_none() {
                return;
            }
            let sess = self.inner.session.borrow();
            if sess.minimal {
                return;
            }
            if let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
                if reset {
                    let _ = ls.remove_item("snapdraw-settings");
                } else if let Ok(mut payload) = serde_json::to_value(&sess.style) {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert(
                            "showStereoLabels".to_owned(),
                            Value::Bool(sess.show_stereo_labels),
                        );
                    }
                    let _ = ls.set_item("snapdraw-settings", &payload.to_string());
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = reset;
    }

    #[must_use]
    pub fn settings_open(&self) -> bool {
        self.inner.session.borrow().settings_open
    }

    pub fn set_settings_open(&self, open: bool) {
        self.inner.session.borrow_mut().set_settings_open(open);
        self.flush_sync_and_notify(false);
    }

    #[must_use]
    pub fn text_panel_open(&self) -> bool {
        self.inner.session.borrow().text_panel_open
    }

    pub fn set_text_panel_open(&self, open: bool) {
        self.inner.session.borrow_mut().set_text_panel_open(open);
        self.flush_sync_and_notify(false);
    }

    #[must_use]
    pub fn tour_json(&self) -> Value {
        self.inner.session.borrow().tour.to_json()
    }

    pub fn create_default_reaction_arrow(
        &self,
        wx: Option<f64>,
        wy: Option<f64>,
    ) -> Result<Option<String>, DrawerError> {
        let res = self
            .inner
            .session
            .borrow_mut()
            .create_default_reaction_arrow(wx, wy)?;
        self.flush_sync_and_notify(true);
        Ok(res)
    }

    pub fn create_visual_arrow(
        &self,
        wx: Option<f64>,
        wy: Option<f64>,
    ) -> Result<String, DrawerError> {
        let res = self
            .inner
            .session
            .borrow_mut()
            .create_visual_arrow(wx, wy)?;
        self.flush_sync_and_notify(true);
        Ok(res)
    }

    pub fn cycle_atom_counterion(&self, atom_id: AtomId) -> Result<Value, DrawerError> {
        let res = self
            .inner
            .session
            .borrow_mut()
            .cycle_atom_counterion(atom_id)?;
        self.flush_sync_and_notify(true);
        Ok(res)
    }

    pub fn insert_styled_text(
        &self,
        wx: Option<f64>,
        wy: Option<f64>,
        content: &str,
    ) -> Result<String, DrawerError> {
        let id = self
            .inner
            .session
            .borrow_mut()
            .insert_styled_text(wx, wy, content)?;
        self.flush_sync_and_notify(true);
        Ok(id)
    }

    pub fn render_now(&self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(dom) = self.inner.dom.borrow_mut().as_mut() {
            let mut sess = self.inner.session.borrow_mut();
            let _ = dom.render_now(&mut sess);
            return;
        }
        let mut sess = self.inner.session.borrow_mut();
        let _ = sess.ensure_render_cache_headless();
    }

    /// Show a transient bottom-center confirmation toast when mounted in a browser DOM.
    pub fn show_toast(&self, message: &str) {
        #[cfg(target_arch = "wasm32")]
        if let Some(dom) = self.inner.dom.borrow().as_ref() {
            dom.show_toast(message);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = message;
    }

    pub fn execute_drawer_command(&self, command_id: &str, args: Value) -> CommandExecutionResult {
        let result = self
            .inner
            .session
            .borrow_mut()
            .execute_drawer_command(command_id, &args);
        if result.ok {
            match command_id {
                "settings.update" | "view.setStereoLabels" => {
                    self.persist_settings_if_mounted(false)
                }
                "settings.reset" => self.persist_settings_if_mounted(true),
                _ => {}
            }
        }
        self.flush_sync_and_notify(true);
        result
    }

    #[must_use]
    pub fn drawer_snapshot(&self) -> AgentSnapshot {
        #[cfg(target_arch = "wasm32")]
        let offset = self
            .inner
            .dom
            .borrow()
            .as_ref()
            .map_or((0.0, 0.0), DomShell::stage_offset);
        #[cfg(not(target_arch = "wasm32"))]
        let offset = (0.0, 0.0);
        self.inner.session.borrow().drawer_snapshot(offset)
    }

    pub fn add_visual_rect(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        dashed: bool,
        label: Option<String>,
    ) -> String {
        let id = self
            .inner
            .session
            .borrow_mut()
            .add_visual_rect(x, y, width, height, dashed, label);
        self.flush_sync_and_notify(true);
        id
    }

    pub fn clear_visual_rects(&self) -> usize {
        let cleared = self.inner.session.borrow_mut().clear_visual_rects();
        if cleared > 0 {
            self.flush_sync_and_notify(true);
        }
        cleared
    }

    pub fn search_substructure(&self, query: &str) -> Value {
        let res = self.inner.session.borrow_mut().search_substructure(query);
        self.flush_sync_and_notify(true);
        res
    }

    #[must_use]
    pub fn snapshot_json(&self) -> Value {
        #[cfg(target_arch = "wasm32")]
        let offset = self
            .inner
            .dom
            .borrow()
            .as_ref()
            .map_or((0.0, 0.0), DomShell::stage_offset);
        #[cfg(not(target_arch = "wasm32"))]
        let offset = (0.0, 0.0);
        self.inner.session.borrow().snapshot_json(offset)
    }

    #[must_use]
    pub fn drawer_manifest(&self) -> AgentManifest {
        self.inner.session.borrow().drawer_manifest()
    }

    #[must_use]
    pub fn hover_summary(&self) -> HoverSummary {
        self.inner.session.borrow().hover_summary()
    }

    #[must_use]
    pub fn label_telemetry(&self) -> Vec<PlacedAtomLabel> {
        self.inner.session.borrow_mut().label_telemetry()
    }

    #[must_use]
    pub fn invalid_valence_atom_ids(&self) -> Vec<u64> {
        self.inner.session.borrow().invalid_valence_atom_ids()
    }

    #[must_use]
    pub fn event_log(&self, limit: usize) -> Vec<AgentEvent> {
        self.inner.session.borrow().event_log(limit)
    }

    #[must_use]
    pub fn fragment_summaries(&self) -> Vec<StoichiometricFragmentSummary> {
        self.inner.session.borrow().fragment_summaries()
    }

    #[must_use]
    pub fn experiment_molecule_syncs(&self) -> Vec<ExperimentMoleculeSync> {
        self.inner
            .session
            .borrow()
            .fragment_summaries()
            .into_iter()
            .map(|f| f.to_experiment_sync())
            .collect()
    }

    pub fn set_molecule_roles(&self, roles: BTreeMap<String, String>) {
        self.inner.session.borrow_mut().molecule_roles = roles;
        self.flush_sync_and_notify(false);
    }

    pub fn set_panel_state(
        &self,
        panel_id: &str,
        open: Option<bool>,
        enabled: Option<bool>,
    ) -> PanelState {
        let state = {
            let mut sess = self.inner.session.borrow_mut();
            if let Some(en) = enabled {
                sess.panel_registry.set_enabled(panel_id, en);
            }
            if let Some(op) = open {
                sess.panel_registry.set_open(panel_id, op);
            }
            sess.panel_registry
                .list()
                .iter()
                .find(|p| p.id == panel_id)
                .cloned()
                .unwrap_or(PanelState {
                    id: panel_id.to_owned(),
                    title: panel_id.to_owned(),
                    slot: snapdraw_core::PanelSlot::RightSidebar,
                    default_open: false,
                    open: false,
                    enabled: false,
                })
        };
        self.flush_sync_and_notify(false);
        state
    }

    pub fn set_rotation_pivot(&self, pivot: Option<Point>) {
        self.inner.session.borrow_mut().custom_pivot = pivot;
        self.flush_sync_and_notify(true);
    }

    #[must_use]
    pub fn rotation_pivot(&self) -> Option<Point> {
        self.inner.session.borrow().custom_pivot
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer(
        &self,
        kind: PointerKind,
        sx: f64,
        sy: f64,
        wx: f64,
        wy: f64,
        button: i32,
        shift: bool,
        ctrl_or_meta: bool,
    ) {
        self.handle_pointer_with_modifiers(
            kind,
            sx,
            sy,
            wx,
            wy,
            button,
            shift,
            ctrl_or_meta,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_with_modifiers(
        &self,
        kind: PointerKind,
        sx: f64,
        sy: f64,
        wx: f64,
        wy: f64,
        button: i32,
        shift: bool,
        ctrl_or_meta: bool,
        alt: bool,
    ) {
        self.inner
            .session
            .borrow_mut()
            .handle_pointer_with_modifiers(kind, sx, sy, wx, wy, button, shift, ctrl_or_meta, alt);
        self.flush_sync_and_notify(true);
    }

    pub fn handle_key_down(&self, key: &str, ctrl_or_meta: bool, shift: bool, alt: bool) -> bool {
        let handled =
            self.inner
                .session
                .borrow_mut()
                .handle_key_down(key, ctrl_or_meta, shift, alt);
        self.flush_sync_and_notify(true);
        handled
    }

    pub fn handle_key_up(&self, key: &str, shift: bool) {
        self.inner.session.borrow_mut().handle_key_up(key, shift);
        self.flush_sync_and_notify(true);
    }

    pub fn on_scene_change(&self, callback: impl Fn(&SceneSnapshot) + 'static) {
        self.inner
            .callbacks
            .borrow_mut()
            .scene
            .push(Rc::new(callback));
    }

    pub fn on_theme_change(&self, callback: impl Fn(&ThemeDefinition) + 'static) {
        self.inner
            .callbacks
            .borrow_mut()
            .theme
            .push(Rc::new(callback));
    }

    pub fn on_event(&self, callback: impl Fn(&AgentEvent) + 'static) {
        self.inner
            .callbacks
            .borrow_mut()
            .event
            .push(Rc::new(callback));
    }

    #[cfg(target_arch = "wasm32")]
    fn build_dom_actions(&self) -> DomActions {
        let d_ptr = self.clone();
        let d_dbl = self.clone();
        let d_tcom = self.clone();
        let d_tcan = self.clone();
        let d_wheel = self.clone();
        let d_ctx = self.clone();
        let d_kd = self.clone();
        let d_ku = self.clone();
        let d_res = self.clone();
        let d_tool = self.clone();
        let d_act = self.clone();
        let d_theme = self.clone();
        let d_imp = self.clone();
        let d_exp = self.clone();
        let d_undo = self.clone();
        let d_redo = self.clone();
        let d_clr = self.clone();
        let d_rec = self.clone();
        let d_zoom = self.clone();
        let d_side = self.clone();
        let d_tf = self.clone();
        let d_psel = self.clone();
        let d_phov = self.clone();
        let d_pvis = self.clone();
        let d_pdel = self.clone();
        let d_pclr = self.clone();
        let d_esel = self.clone();
        let d_tsel = self.clone();
        let d_actx = self.clone();
        let d_lcom = self.clone();
        let d_bstyle = self.clone();
        let d_cctx = self.clone();
        let d_close = self.clone();
        let d_dark = self.clone();
        let d_imp_auto = self.clone();
        let d_paste = self.clone();
        let d_copy_cut = self.clone();
        let d_clean = self.clone();
        let d_st = self.clone();
        let d_help = self.clone();
        let d_zin = self.clone();
        let d_zout = self.clone();
        let d_zrst = self.clone();
        let d_zfit = self.clone();
        let d_set_tgl = self.clone();
        let d_set_upd = self.clone();
        let d_set_rst = self.clone();
        let d_ins_arr = self.clone();
        let d_ins_varr = self.clone();
        let d_add_rect = self.clone();
        let d_sh_sty = self.clone();
        let d_txt_sty = self.clone();
        let d_sub_src = self.clone();
        let d_txt_tgl = self.clone();
        let d_ins_txt = self.clone();
        let d_hsrc = self.clone();
        let d_tour = self.clone();

        DomActions {
            on_pointer: Rc::new(move |kind_str, sx, sy, wx, wy, btn, shift, ctrl, alt| {
                if let Some(kind) = PointerKind::parse(kind_str) {
                    d_ptr
                        .handle_pointer_with_modifiers(kind, sx, sy, wx, wy, btn, shift, ctrl, alt);
                }
            }),
            on_double_click: Rc::new(move |sx, sy| {
                let opened = {
                    let mut sess = d_dbl.inner.session.borrow_mut();
                    let world = sess.camera.screen_to_world(sx, sy);
                    sess.handle_double_click(world.x, world.y)
                };
                if opened {
                    d_dbl.flush_sync_and_notify(true);
                }
            }),
            on_text_commit: Rc::new(move |text_id, wx, wy, content| {
                {
                    let mut sess = d_tcom.inner.session.borrow_mut();
                    sess.text_editor_open = false;
                    sess.active_editing_text_id = None;
                    if let Some(tid) = text_id {
                        let _ = sess.commit_edit_text(&tid, &content);
                    } else if !content.trim().is_empty() {
                        let _ = sess.commit_new_text(wx, wy, &content, None, None, None);
                    }
                }
                if let Some(dom) = d_tcom.inner.dom.borrow_mut().as_mut() {
                    dom.close_text_editor();
                }
                d_tcom.flush_sync_and_notify(true);
            }),
            on_text_cancel: Rc::new(move || {
                {
                    let mut sess = d_tcan.inner.session.borrow_mut();
                    sess.text_editor_open = false;
                    sess.active_editing_text_id = None;
                    if matches!(sess.interaction, InteractionState::PendingTextCreate { .. }) {
                        sess.interaction = InteractionState::Idle;
                    }
                }
                if let Some(dom) = d_tcan.inner.dom.borrow_mut().as_mut() {
                    dom.close_text_editor();
                }
                d_tcan.flush_sync_and_notify(true);
            }),
            on_wheel: Rc::new(move |sx, sy, dx, dy, ctrl| {
                d_wheel.handle_wheel(sx, sy, dx, dy, ctrl);
            }),
            on_context_menu: Rc::new(move |sx, sy, client_x, client_y| {
                let mut sess = d_ctx.inner.session.borrow_mut();
                let world = sess.camera.screen_to_world(sx, sy);
                let atom_id = {
                    let mut best: Option<AtomId> = None;
                    let mut best_dist = HIT_ATOM_RADIUS;
                    for atom in &sess.scene.atoms {
                        if sess.hidden_molecules.contains(atom.molecule_id.as_str()) {
                            continue;
                        }
                        let d = (atom.x - world.x).hypot(atom.y - world.y);
                        if d <= best_dist {
                            best_dist = d;
                            best = Some(atom.id);
                        }
                    }
                    best
                };
                let bond_id = if atom_id.is_some() {
                    None
                } else {
                    let by_id: HashMap<AtomId, &snapdraw_core::model::AtomNode> =
                        sess.scene.atoms.iter().map(|a| (a.id, a)).collect();
                    let mut best: Option<BondId> = None;
                    let mut best_dist = HIT_BOND_DISTANCE;
                    for bond in &sess.scene.bonds {
                        let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b))
                        else {
                            continue;
                        };
                        if sess.hidden_molecules.contains(a1.molecule_id.as_str())
                            || sess.hidden_molecules.contains(a2.molecule_id.as_str())
                        {
                            continue;
                        }
                        let d = dist_to_segment(world.x, world.y, a1.x, a1.y, a2.x, a2.y);
                        if d <= best_dist {
                            best_dist = d;
                            best = Some(bond.id);
                        }
                    }
                    best
                };
                if sess.overlay_registry.is_enabled(OverlayId::ContextMenu) {
                    sess.overlay_registry.set_open(OverlayId::ContextMenu, true);
                    let (ox, oy) = d_ctx
                        .inner
                        .dom
                        .borrow()
                        .as_ref()
                        .map_or((0.0, 0.0), DomShell::stage_offset);
                    if let Some(dom) = d_ctx.inner.dom.borrow_mut().as_mut() {
                        let _ = dom.open_context_menu(
                            &sess,
                            atom_id,
                            bond_id,
                            world.x,
                            world.y,
                            if client_x.is_finite() {
                                client_x
                            } else {
                                ox + sx
                            },
                            if client_y.is_finite() {
                                client_y
                            } else {
                                oy + sy
                            },
                        );
                    }
                }
            }),
            on_key_down: Rc::new(move |ke| {
                if let Some(target) = ke
                    .target()
                    .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let tag = target.tag_name();
                    if matches!(tag.as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                        || target.is_content_editable()
                    {
                        return;
                    }
                }
                let key = ke.key();
                if key == "Escape" {
                    let any_open = {
                        let sess = d_kd.inner.session.borrow();
                        sess.help_open
                            || sess.settings_open
                            || sess.text_panel_open
                            || sess.tour.active
                            || sess.overlay_registry.is_open(OverlayId::ContextMenu)
                            || sess.overlay_registry.is_open(OverlayId::ElementPicker)
                            || sess.overlay_registry.is_open(OverlayId::RingTemplatePicker)
                    };
                    if any_open {
                        ke.prevent_default();
                        {
                            let mut sess = d_kd.inner.session.borrow_mut();
                            if sess.tour.active {
                                sess.tour.close(false);
                            }
                        }
                        d_kd.close_all_overlays();
                        return;
                    }
                }
                let ctrl_meta = ke.ctrl_key() || ke.meta_key();
                if ctrl_meta
                    && matches!(key.to_ascii_lowercase().as_str(), "c" | "x" | "v")
                    && ke.is_trusted()
                {
                    // Let the browser's native `copy`/`cut`/`paste` events fire on `window` so
                    // `clipboardData` reads and writes synchronously without permission races.
                    return;
                }
                if d_kd.handle_key_down(&key, ctrl_meta, ke.shift_key(), ke.alt_key()) {
                    ke.prevent_default();
                }
            }),
            on_key_up: Rc::new(move |ke| {
                d_ku.handle_key_up(&ke.key(), ke.shift_key());
            }),
            on_resize: Rc::new(move |w, h, dpr| {
                {
                    let mut sess = d_res.inner.session.borrow_mut();
                    sess.camera.width = w;
                    sess.camera.height = h;
                }
                if let Some(dom) = d_res.inner.dom.borrow_mut().as_mut() {
                    dom.resize(w, h, dpr);
                }
                d_res.render_now();
            }),
            on_choose_tool: Rc::new(move |tool| {
                let _ = d_tool.set_tool(tool);
            }),
            on_toolbar_action: Rc::new(move |act| match act {
                "periodic-table" => d_act.open_element_picker(),
                "ring-templates" => d_act.open_ring_templates(None, None),
                "select-box" => {
                    let mut sess = d_act.inner.session.borrow_mut();
                    sess.selection_mode = SelectionMode::Box;
                    let _ = sess.set_tool("select");
                    drop(sess);
                    d_act.flush_sync_and_notify(true);
                }
                "select-lasso" => {
                    let mut sess = d_act.inner.session.borrow_mut();
                    sess.selection_mode = SelectionMode::Lasso;
                    let _ = sess.set_tool("lasso");
                    drop(sess);
                    d_act.flush_sync_and_notify(true);
                }
                "create-arrow" => {
                    let _ = d_act.create_default_reaction_arrow(None, None);
                }
                "create-visual-arrow" => {
                    if let Ok(id) = d_act.create_visual_arrow(None, None) {
                        d_act.inner.session.borrow_mut().select_arrows(&[id]);
                        d_act.flush_sync_and_notify(true);
                    }
                }
                "create-visual-rect" => {
                    let res = d_act.execute_drawer_command("draw.addRect", json!({}));
                    if let Some(id) = res
                        .result
                        .as_ref()
                        .and_then(|v| v.get("id"))
                        .and_then(Value::as_str)
                    {
                        d_act
                            .inner
                            .session
                            .borrow_mut()
                            .select_rects(&[id.to_owned()]);
                        d_act.flush_sync_and_notify(true);
                    }
                }
                _ => {}
            }),
            on_theme_cycle: Rc::new(move || {
                {
                    let mut sess = d_theme.inner.session.borrow_mut();
                    let next = sess.theme_registry.cycle(false).clone();
                    sess.pending_theme_notify = true;
                    sess.emit_event(
                        "theme.changed",
                        BTreeMap::from([
                            ("id".to_owned(), json!(next.id)),
                            ("isDark".to_owned(), json!(next.is_dark)),
                        ]),
                    );
                }
                d_theme.flush_sync_and_notify(true);
            }),
            on_import_v3: Rc::new(move |raw| {
                let _ = d_imp.import_v3(raw);
            }),
            on_export: Rc::new(move |mol_id, fmt, act| {
                let exported = if let Some(dom) = d_exp.inner.dom.borrow().as_ref() {
                    let mut sess = d_exp.inner.session.borrow_mut();
                    dom.handle_export(&mut sess, mol_id, fmt, act)
                } else {
                    false
                };
                if exported {
                    if let Some(win) = web_sys::window() {
                        let d_clear_fb = d_exp.clone();
                        let cb = wasm_bindgen::closure::Closure::once(move || {
                            if let Some(dom) = d_clear_fb.inner.dom.borrow().as_ref() {
                                dom.set_export_feedback(None, None);
                            }
                        });
                        let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                            cb.as_ref().unchecked_ref(),
                            1200,
                        );
                        cb.forget();
                    }
                }
                exported
            }),
            on_undo: Rc::new(move || {
                d_undo.undo();
            }),
            on_redo: Rc::new(move || {
                d_redo.redo();
            }),
            on_clear: Rc::new(move || {
                d_clr.clear_canvas();
            }),
            on_recenter: Rc::new(move || {
                d_rec.recenter_view();
            }),
            on_zoom_slider: Rc::new(move |target_scale| {
                {
                    let mut sess = d_zoom.inner.session.borrow_mut();
                    let cx = sess.camera.width * 0.5;
                    let cy = sess.camera.height * 0.5;
                    let factor = target_scale / sess.camera.scale.max(0.05);
                    sess.camera.zoom_at(cx, cy, factor);
                }
                d_zoom.flush_sync_and_notify(true);
            }),
            on_import_auto: Rc::new(move |content, filename_hint, replace| {
                match d_imp_auto.import_text_auto(content, filename_hint, replace) {
                    Ok((fmt, ids)) => Ok(format!("Imported {fmt:?} ({} atoms)", ids.len())),
                    Err(e) => Err(e.to_string()),
                }
            }),
            on_paste_text: Rc::new(move |text_opt| {
                let format_internal_toast = |ids: &[AtomId]| -> String {
                    let n = ids.len();
                    if n == 0 {
                        "Pasted selection".to_owned()
                    } else if n == 1 {
                        "Pasted 1 atom".to_owned()
                    } else {
                        format!("Pasted {n} atoms")
                    }
                };
                if let Some(raw) = text_opt {
                    let trimmed = raw.trim();
                    let matches_internal = {
                        let sess = d_paste.inner.session.borrow();
                        sess.clipboard.is_some()
                            && sess.last_copied_text.as_deref().map(str::trim) == Some(trimmed)
                    };
                    if matches_internal {
                        if let Ok(ids) = d_paste.paste_clipboard() {
                            let msg = format_internal_toast(&ids);
                            if let Some(dom) = d_paste.inner.dom.borrow().as_ref() {
                                dom.show_toast(&msg);
                            }
                            return Ok(msg);
                        }
                    }
                    let pasted_res = {
                        let res = d_paste.inner.session.borrow_mut().paste_text_auto(raw);
                        if res.is_ok() {
                            d_paste.flush_sync_and_notify(true);
                        }
                        res
                    };
                    match pasted_res {
                        Ok((fmt, ids)) => {
                            let n = ids.len();
                            let noun = if n == 1 { "atom" } else { "atoms" };
                            let msg = format!("Pasted {fmt:?} ({n} {noun})");
                            if let Some(dom) = d_paste.inner.dom.borrow().as_ref() {
                                dom.show_toast(&msg);
                            }
                            return Ok(msg);
                        }
                        Err(e) => return Err(e.to_string()),
                    }
                }
                match d_paste.paste_clipboard() {
                    Ok(ids) => {
                        let msg = format_internal_toast(&ids);
                        if let Some(dom) = d_paste.inner.dom.borrow().as_ref() {
                            dom.show_toast(&msg);
                        }
                        Ok(msg)
                    }
                    Err(e) => Err(e.to_string()),
                }
            }),
            on_copy_or_cut: Rc::new(move |is_cut| {
                let changed = if is_cut {
                    d_copy_cut.cut_selection()
                } else {
                    d_copy_cut.copy_selection()
                };
                if !changed {
                    return None;
                }
                let (clip_text, summary) = {
                    let mut sess = d_copy_cut.inner.session.borrow_mut();
                    let verb = if is_cut { "Cut" } else { "Copied" };
                    let (txt, msg) = if let Some(clip) = sess.clipboard.as_ref() {
                        let (atoms, mols, annots) =
                            crate::export::count_scene_scope(clip, crate::export::ExportScope::All);
                        if atoms > 0 {
                            let smi = export_scene_smiles(clip, None);
                            let fmt = if !smi.is_empty() {
                                "SMILES"
                            } else {
                                "SnapDraw"
                            };
                            (
                                (!smi.is_empty()).then_some(smi),
                                Some(crate::export::format_copy_toast(
                                    verb, atoms, mols, annots, fmt,
                                )),
                            )
                        } else if !clip.texts.is_empty() {
                            let joined = clip
                                .texts
                                .iter()
                                .map(|t| t.content.as_str())
                                .collect::<Vec<_>>()
                                .join("\n");
                            (
                                (!joined.is_empty()).then_some(joined),
                                Some(crate::export::format_copy_toast(
                                    verb, 0, 0, annots, "SnapDraw",
                                )),
                            )
                        } else if annots > 0 {
                            (
                                None,
                                Some(crate::export::format_copy_toast(
                                    verb, 0, 0, annots, "SnapDraw",
                                )),
                            )
                        } else if !clip.arrows.is_empty() || !clip.rects.is_empty() {
                            let n = clip.arrows.len() + clip.rects.len();
                            let noun = if n == 1 { "shape" } else { "shapes" };
                            (None, Some(format!("{verb} {n} {noun}")))
                        } else {
                            (None, None)
                        }
                    } else {
                        (None, None)
                    };
                    sess.last_copied_text.clone_from(&txt);
                    (txt, msg)
                };
                if let (Some(msg), Some(dom)) =
                    (summary.as_deref(), d_copy_cut.inner.dom.borrow().as_ref())
                {
                    dom.show_toast(msg);
                }
                clip_text
            }),
            on_cleanup_2d: Rc::new(move || {
                let _ = d_clean.clean_2d();
            }),
            on_toggle_stereo: Rc::new(move || {
                let next = !d_st.show_stereo_labels();
                d_st.set_show_stereo_labels(next);
            }),
            on_toggle_help: Rc::new(move |open_opt| {
                let next = open_opt.unwrap_or_else(|| !d_help.help_open());
                d_help.set_help_open(next);
            }),
            on_zoom_in: Rc::new(move || {
                d_zin.zoom_in();
            }),
            on_zoom_out: Rc::new(move || {
                d_zout.zoom_out();
            }),
            on_zoom_reset: Rc::new(move || {
                d_zrst.reset_view();
            }),
            on_zoom_fit: Rc::new(move || {
                d_zfit.zoom_to_fit();
            }),
            on_toggle_sidebar: Rc::new(move || {
                {
                    let mut sess = d_side.inner.session.borrow_mut();
                    sess.panel_registry.toggle("project-list");
                }
                d_side.flush_sync_and_notify(false);
            }),
            on_transform: Rc::new(move |action_code, degrees| match action_code {
                0 => {
                    d_tf.inner.session.borrow_mut().start_rotate_session();
                }
                1 => {
                    d_tf.inner.session.borrow_mut().step_rotate_session(degrees);
                    d_tf.flush_sync_and_notify(true);
                }
                2 => {
                    d_tf.inner.session.borrow_mut().complete_rotate_session();
                    d_tf.flush_sync_and_notify(true);
                }
                3 => {
                    d_tf.inner
                        .session
                        .borrow_mut()
                        .flip_selected(FlipAxis::Horizontal);
                    d_tf.flush_sync_and_notify(true);
                }
                4 => {
                    d_tf.inner
                        .session
                        .borrow_mut()
                        .flip_selected(FlipAxis::Vertical);
                    d_tf.flush_sync_and_notify(true);
                }
                5 => {
                    d_tf.inner.session.borrow_mut().delete_selected_atoms();
                    d_tf.flush_sync_and_notify(true);
                }
                _ => {}
            }),
            on_project_select: Rc::new(move |id, shift, ctrl_or_meta| {
                d_psel
                    .inner
                    .session
                    .borrow_mut()
                    .select_sidebar_item(id, shift, ctrl_or_meta);
                d_psel.flush_sync_and_notify(true);
            }),
            on_project_hover: Rc::new(move |id| {
                let changed = {
                    let mut sess = d_phov.inner.session.borrow_mut();
                    let (next_mol, next_text, next_arrow, next_rect) = match id {
                        Some(s) if sess.scene.texts.iter().any(|t| t.id == s) => {
                            (None, Some(s), None, None)
                        }
                        Some(s) if sess.scene.arrows.iter().any(|a| a.id == s) => {
                            (None, None, Some(s), None)
                        }
                        Some(s) if sess.scene.rects.iter().any(|r| r.id == s) => {
                            (None, None, None, Some(s))
                        }
                        Some(s) => (Some(MoleculeId(s)), None, None, None),
                        None => (None, None, None, None),
                    };
                    if sess.hovered_mol_id == next_mol
                        && sess.hovered_text_id == next_text
                        && sess.hovered_arrow_id == next_arrow
                        && sess.hovered_rect_id == next_rect
                    {
                        false
                    } else {
                        sess.hovered_mol_id = next_mol;
                        sess.hovered_text_id = next_text;
                        sess.hovered_arrow_id = next_arrow;
                        sess.hovered_rect_id = next_rect;
                        true
                    }
                };
                if changed {
                    d_phov.flush_sync_and_notify(true);
                }
            }),
            on_project_toggle_vis: Rc::new(move |id| {
                {
                    let mut sess = d_pvis.inner.session.borrow_mut();
                    if !sess.hidden_molecules.remove(id) {
                        sess.hidden_molecules.insert(id.to_owned());
                    }
                }
                d_pvis.flush_sync_and_notify(true);
            }),
            on_project_delete: Rc::new(move |id| {
                d_pdel
                    .inner
                    .session
                    .borrow_mut()
                    .delete_molecule(&MoleculeId::new(id));
                d_pdel.flush_sync_and_notify(true);
            }),
            on_project_clear: Rc::new(move || {
                d_pclr.inner.session.borrow_mut().clear_selection();
                d_pclr.flush_sync_and_notify(true);
            }),
            on_element_select: Rc::new(move |sym, atom_opt| {
                if let Some(aid) = atom_opt {
                    let _ = d_esel.apply_atom_element(aid, sym);
                } else {
                    let _ = d_esel.set_tool(&format!("atom-{sym}"));
                }
            }),
            on_template_select: Rc::new(move |name, _x, _y| {
                d_tsel.close_all_overlays();
                let _ = d_tsel.set_tool(&format!("template:{name}"));
                {
                    let mut sess = d_tsel.inner.session.borrow_mut();
                    if let Some(p) = sess.last_pointer_world {
                        sess.hover = sess.compute_hover_at(p.x, p.y);
                    }
                }
                d_tsel.flush_sync_and_notify(false);
            }),
            on_atom_context_action: Rc::new(move |aid, act| {
                d_actx.close_all_overlays();
                if act == "charge+" {
                    let _ = d_actx.increment_atom_charge(aid, 1);
                } else if act == "charge-" {
                    let _ = d_actx.increment_atom_charge(aid, -1);
                } else if act == "periodic" {
                    {
                        let mut sess = d_actx.inner.session.borrow_mut();
                        if sess.overlay_registry.is_enabled(OverlayId::ElementPicker) {
                            sess.overlay_registry
                                .set_open(OverlayId::ElementPicker, true);
                            sess.pending_overlay =
                                OverlayRequest::ElementPicker { atom_id: Some(aid) };
                        }
                    }
                    d_actx.flush_sync_and_notify(false);
                } else if act == "counterion" {
                    let _ = d_actx.cycle_atom_counterion(aid);
                } else if let Some(el) = act.strip_prefix("el:") {
                    let _ = d_actx.apply_atom_element(aid, el);
                }
            }),
            on_label_commit: Rc::new(move |aid, lbl| {
                d_lcom.close_all_overlays();
                let _ = d_lcom.apply_atom_label(aid, &lbl);
            }),
            on_bond_style: Rc::new(move |bid, style| {
                d_bstyle.close_all_overlays();
                let _ = d_bstyle.set_bond_style(bid, style);
            }),
            on_canvas_context_action: Rc::new(move |act, wx, wy| {
                d_cctx.close_all_overlays();
                match act {
                    "ring-templates" => d_cctx.open_ring_templates(Some(wx), Some(wy)),
                    "periodic-table" => d_cctx.open_element_picker(),
                    "select-all" => {
                        d_cctx.inner.session.borrow_mut().select_all();
                        d_cctx.flush_sync_and_notify(true);
                    }
                    "recenter" => d_cctx.recenter_view(),
                    "zoom-fit" => d_cctx.zoom_to_fit(),
                    "clean-2d" => {
                        let _ = d_cctx.clean_2d();
                    }
                    "edit-text" => {
                        let opened = {
                            let mut sess = d_cctx.inner.session.borrow_mut();
                            if let Some(tid) = sess.hit_text(wx, wy) {
                                sess.open_text_editor_for(&tid)
                            } else {
                                false
                            }
                        };
                        if opened {
                            d_cctx.flush_sync_and_notify(false);
                        }
                    }
                    "delete-target" => {
                        let deleted = {
                            let mut sess = d_cctx.inner.session.borrow_mut();
                            if let Some(tid) = sess.hit_text(wx, wy) {
                                sess.delete_text(&tid)
                            } else if let Some(aid) = sess.hit_arrow_visible(wx, wy) {
                                sess.delete_molecule(&MoleculeId::new(&aid));
                                true
                            } else if let Some(rid) = sess.hit_rect_border_visible(wx, wy) {
                                sess.delete_molecule(&MoleculeId::new(&rid));
                                true
                            } else {
                                false
                            }
                        };
                        if deleted {
                            d_cctx.flush_sync_and_notify(true);
                        }
                    }
                    "clear" => d_cctx.clear_canvas(),
                    _ => {}
                }
            }),
            on_close_overlays: Rc::new(move || {
                d_close.close_all_overlays();
            }),
            on_system_prefers_dark: Rc::new(move |prefers_dark| {
                {
                    let mut sess = d_dark.inner.session.borrow_mut();
                    sess.theme_registry.set_system_prefers_dark(prefers_dark);
                    if sess.theme_registry.mode() == "auto" {
                        sess.pending_theme_notify = true;
                    }
                }
                d_dark.flush_sync_and_notify(true);
            }),
            on_toggle_settings: Rc::new(move |open_opt| {
                let next = open_opt.unwrap_or_else(|| !d_set_tgl.settings_open());
                d_set_tgl.set_settings_open(next);
            }),
            on_update_style: Rc::new(move |patch| {
                d_set_upd.update_style(patch);
            }),
            on_reset_style: Rc::new(move || {
                d_set_rst.reset_style();
            }),
            on_insert_arrow: Rc::new(move || {
                let _ = d_ins_arr.create_default_reaction_arrow(None, None);
            }),
            on_insert_visual_arrow: Rc::new(move || {
                if let Ok(id) = d_ins_varr.create_visual_arrow(None, None) {
                    d_ins_varr.inner.session.borrow_mut().select_arrows(&[id]);
                    d_ins_varr.flush_sync_and_notify(true);
                }
            }),
            on_add_rect: Rc::new(move || {
                let res = d_add_rect.execute_drawer_command("draw.addRect", json!({}));
                if let Some(id) = res
                    .result
                    .as_ref()
                    .and_then(|v| v.get("id"))
                    .and_then(Value::as_str)
                {
                    d_add_rect
                        .inner
                        .session
                        .borrow_mut()
                        .select_rects(&[id.to_owned()]);
                    d_add_rect.flush_sync_and_notify(true);
                }
            }),
            on_shape_style_patch: Rc::new(move |patch| {
                let changed = d_sh_sty
                    .inner
                    .session
                    .borrow_mut()
                    .update_selected_shapes(patch);
                if changed {
                    d_sh_sty.flush_sync_and_notify(true);
                }
            }),
            on_text_style_patch: Rc::new(move |patch| {
                let changed = d_txt_sty
                    .inner
                    .session
                    .borrow_mut()
                    .update_selected_texts(patch);
                if changed {
                    d_txt_sty.flush_sync_and_notify(true);
                }
            }),
            on_search_substructure: Rc::new(move |query| {
                d_sub_src
                    .execute_drawer_command("search.substructure", json!({ "query": query }))
                    .result
                    .unwrap_or_else(|| {
                        json!({
                            "query": query,
                            "matchCount": 0,
                            "moleculeIds": [],
                            "atomIds": [],
                            "matches": [],
                        })
                    })
            }),
            on_toggle_text_panel: Rc::new(move |open_opt| {
                let next = open_opt.unwrap_or_else(|| !d_txt_tgl.text_panel_open());
                d_txt_tgl.set_text_panel_open(next);
            }),
            on_insert_styled_text: Rc::new(move |content| {
                let _ = d_ins_txt.insert_styled_text(None, None, &content);
            }),
            on_help_search: Rc::new(move |query| {
                d_hsrc.inner.session.borrow_mut().set_help_query(&query);
                d_hsrc.flush_sync_and_notify(false);
            }),
            on_tour_action: Rc::new(move |act| {
                {
                    let mut sess = d_tour.inner.session.borrow_mut();
                    match act {
                        "start" => sess.tour.start(),
                        "next" => sess.tour.next(),
                        "prev" => sess.tour.prev(),
                        "skip" => sess.tour.close(true),
                        "close" => sess.tour.close(false),
                        "complete" => sess.tour.close(true),
                        "reset" => sess.tour.reset(),
                        _ => {}
                    }
                }
                d_tour.flush_sync_and_notify(false);
            }),
        }
    }
}
