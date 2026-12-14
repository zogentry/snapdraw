//! Pure-Rust composable registries (`ThemeRegistry`, `PanelRegistry`, `OverlayRegistry`,
//! `CommandDescriptor`, `KeymapRegistry`, and `AgentManifest` / `AgentSnapshot` DTOs)
//! matching `src/theme/ThemeRegistry.ts` and `src/registries/*.ts`.

use crate::model::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

// ---------- ThemeRegistry ----------

/// Canvas2D stroke, fill, and selection palette for a SnapChem color theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasPalette {
    pub bg: String,
    pub bond: String,
    pub bond_hover: String,
    pub bond_selected: String,
    pub atom_default: String,
    pub ghost: String,
    pub marquee_stroke: String,
    pub marquee_fill: String,
    pub crosshair: String,
}

/// System color-scheme classification for CSS `color-scheme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColorScheme {
    Light,
    Dark,
}

/// Complete dashboard + canvas theme definition matching `ThemeRegistry.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDefinition {
    pub id: String,
    pub label: String,
    pub color_scheme: ColorScheme,
    pub is_dark: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_class: Option<String>,
    pub canvas: CanvasPalette,
    pub css_vars: BTreeMap<String, String>,
}

fn build_vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|&(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

/// Built-in SnapChem 0.33.1 Light theme.
#[must_use]
pub fn light_theme() -> ThemeDefinition {
    ThemeDefinition {
        id: "light".to_owned(),
        label: "Light".to_owned(),
        color_scheme: ColorScheme::Light,
        is_dark: false,
        root_class: None,
        canvas: CanvasPalette {
            bg: "#ffffff".to_owned(),
            bond: "#111827".to_owned(),
            bond_hover: "#6c7086".to_owned(),
            bond_selected: "#10b981".to_owned(),
            atom_default: "#111827".to_owned(),
            ghost: "#6c7086".to_owned(),
            marquee_stroke: "#6c7086".to_owned(),
            marquee_fill: "rgba(108, 112, 134, 0.15)".to_owned(),
            crosshair: "rgba(15, 23, 42, 0.10)".to_owned(),
        },
        css_vars: build_vars(&[
            ("--app-backdrop", "#e8f0ed"),
            ("--background", "#e8f0ed"),
            ("--grid-pattern", "#d8e8e4"),
            ("--app-grid-line", "#d8e8e4"),
            ("--app-card-bg", "#ffffff"),
            ("--app-card-border", "#7a8a86"),
            ("--app-chrome-bg", "#f4f9f7"),
            ("--app-chrome-border", "#d8e8e4"),
            ("--app-chrome-text", "#111827"),
            ("--app-sidebar-bg", "#ffffff"),
            ("--app-sidebar-toggle-bg", "rgba(255, 255, 255, 0.92)"),
            ("--app-sidebar-toggle-border", "#7a8a86"),
            ("--color-molecule-canvas", "#ffffff"),
            ("--color-canvas-stroke", "#111827"),
            ("--color-canvas-grid", "#d8e8e4"),
            ("--surface", "#ffffff"),
            ("--surface-elevated", "#f4f9f7"),
            ("--elevated", "#f4f9f7"),
            ("--bg-elevated", "#f4f9f7"),
            ("--header", "#ffffff"),
            ("--input-bg", "#ffffff"),
            ("--input-border", "#b8ccc6"),
            ("--foreground", "#111827"),
            ("--foreground-subtle", "#6b7280"),
            ("--foreground-muted", "#4b5563"),
            ("--foreground-inverse", "#ffffff"),
            ("--text-primary", "#111827"),
            ("--text-secondary", "#4b5563"),
            ("--text-muted", "#6b7280"),
            ("--frame-border", "#7a8a86"),
            (
                "--frame-inset-shadow",
                "inset 0 1px 2px rgba(0, 0, 0, 0.06)",
            ),
            ("--border", "#d8e8e4"),
            ("--border-default", "#d8e8e4"),
            ("--border-strong", "#8aa09a"),
            ("--border-focus", "#059669"),
            ("--hover", "#eef6f4"),
            ("--active", "#e0f0ec"),
            ("--selected", "#d1fae5"),
            ("--accent-primary", "#059669"),
            ("--accent-primary-hover", "#047857"),
            ("--accent-primary-active", "#065f46"),
            ("--accent-primary-soft", "#d1fae5"),
            ("--accent-primary-text", "#ffffff"),
            ("--accent-on-soft", "#065f46"),
            ("--accent-muted", "#d1fae5"),
            ("--accent-underglow", "#10b981"),
            ("--accent-error", "#dc2626"),
            ("--success", "#0d9488"),
            ("--warning", "#d97706"),
            ("--overlay-backdrop", "rgba(15, 23, 42, 0.35)"),
        ]),
    }
}

/// Built-in SnapChem 0.33.1 Dark theme.
#[must_use]
pub fn dark_theme() -> ThemeDefinition {
    ThemeDefinition {
        id: "dark".to_owned(),
        label: "Dark".to_owned(),
        color_scheme: ColorScheme::Dark,
        is_dark: true,
        root_class: None,
        canvas: CanvasPalette {
            bg: "#292929".to_owned(),
            bond: "#fafafa".to_owned(),
            bond_hover: "#6c7086".to_owned(),
            bond_selected: "#10b981".to_owned(),
            atom_default: "#fafafa".to_owned(),
            ghost: "#6c7086".to_owned(),
            marquee_stroke: "#6c7086".to_owned(),
            marquee_fill: "rgba(108, 112, 134, 0.15)".to_owned(),
            crosshair: "rgba(255, 255, 255, 0.12)".to_owned(),
        },
        css_vars: build_vars(&[
            ("--app-backdrop", "#161616"),
            ("--background", "#161616"),
            ("--grid-pattern", "#1e1e1e"),
            ("--app-grid-line", "#1e1e1e"),
            ("--app-card-bg", "#292929"),
            ("--app-card-border", "#b8b8c0"),
            ("--app-chrome-bg", "#1e1e1e"),
            ("--app-chrome-border", "#3f3f46"),
            ("--app-chrome-text", "#fafafa"),
            ("--app-sidebar-bg", "#1e1e1e"),
            ("--app-sidebar-toggle-bg", "rgba(30, 30, 30, 0.92)"),
            ("--app-sidebar-toggle-border", "#b8b8c0"),
            ("--color-molecule-canvas", "#292929"),
            ("--color-canvas-stroke", "#fafafa"),
            ("--color-canvas-grid", "#52525b"),
            ("--surface", "#292929"),
            ("--surface-elevated", "#1e1e1e"),
            ("--elevated", "#1e1e1e"),
            ("--bg-elevated", "#1e1e1e"),
            ("--header", "#292929"),
            ("--input-bg", "#292929"),
            ("--input-border", "#52525b"),
            ("--foreground", "#fafafa"),
            ("--foreground-subtle", "#71717a"),
            ("--foreground-muted", "#a1a1aa"),
            ("--foreground-inverse", "#18181b"),
            ("--text-primary", "#fafafa"),
            ("--text-secondary", "#a1a1aa"),
            ("--text-muted", "#71717a"),
            ("--frame-border", "#b8b8c0"),
            (
                "--frame-inset-shadow",
                "inset 0 1px 2px rgba(0, 0, 0, 0.25)",
            ),
            ("--border", "#3f3f46"),
            ("--border-default", "#3f3f46"),
            ("--border-strong", "#6b6b75"),
            ("--border-focus", "#34d399"),
            ("--hover", "#323238"),
            ("--active", "#4a4a52"),
            ("--selected", "#064e3b"),
            ("--accent-primary", "#10b981"),
            ("--accent-primary-hover", "#34d399"),
            ("--accent-primary-active", "#6ee7b7"),
            ("--accent-primary-soft", "#064e3b"),
            ("--accent-primary-text", "#18181b"),
            ("--accent-on-soft", "#6ee7b7"),
            ("--accent-muted", "#064e3b"),
            ("--accent-underglow", "#34d399"),
            ("--accent-error", "#ef4444"),
            ("--success", "#14b8a6"),
            ("--warning", "#f59e0b"),
            ("--overlay-backdrop", "rgba(0, 0, 0, 0.6)"),
        ]),
    }
}

/// Built-in Catppuccin Mocha theme.
#[must_use]
pub fn mocha_theme() -> ThemeDefinition {
    ThemeDefinition {
        id: "mocha".to_owned(),
        label: "Catppuccin Mocha".to_owned(),
        color_scheme: ColorScheme::Dark,
        is_dark: true,
        root_class: Some("mocha".to_owned()),
        canvas: CanvasPalette {
            bg: "#1e1e2e".to_owned(),
            bond: "#cdd6f4".to_owned(),
            bond_hover: "#6c7086".to_owned(),
            bond_selected: "#4c518d".to_owned(),
            atom_default: "#cdd6f4".to_owned(),
            ghost: "#6c7086".to_owned(),
            marquee_stroke: "#6c7086".to_owned(),
            marquee_fill: "rgba(180, 190, 254, 0.18)".to_owned(),
            crosshair: "rgba(205, 214, 244, 0.12)".to_owned(),
        },
        css_vars: build_vars(&[
            ("--app-backdrop", "#11111b"),
            ("--background", "#11111b"),
            ("--grid-pattern", "#181825"),
            ("--app-grid-line", "#181825"),
            ("--app-card-bg", "#1e1e2e"),
            ("--app-card-border", "#b5b5bd"),
            ("--app-chrome-bg", "#181825"),
            ("--app-chrome-border", "#45475a"),
            ("--app-chrome-text", "#cdd6f4"),
            ("--app-sidebar-bg", "#181825"),
            ("--app-sidebar-toggle-bg", "rgba(24, 24, 37, 0.92)"),
            ("--app-sidebar-toggle-border", "#b5b5bd"),
            ("--color-molecule-canvas", "#1e1e2e"),
            ("--color-canvas-stroke", "#cdd6f4"),
            ("--color-canvas-grid", "#585b70"),
            ("--surface", "#1e1e2e"),
            ("--surface-elevated", "#181825"),
            ("--elevated", "#181825"),
            ("--bg-elevated", "#181825"),
            ("--header", "#1e1e2e"),
            ("--input-bg", "#1e1e2e"),
            ("--input-border", "#6c7086"),
            ("--foreground", "#cdd6f4"),
            ("--foreground-subtle", "#a6adc8"),
            ("--foreground-muted", "#bac2de"),
            ("--foreground-inverse", "#1e1e2e"),
            ("--text-primary", "#cdd6f4"),
            ("--text-secondary", "#bac2de"),
            ("--text-muted", "#a6adc8"),
            ("--frame-border", "#b5b5bd"),
            (
                "--frame-inset-shadow",
                "inset 0 1px 2px rgba(0, 0, 0, 0.25)",
            ),
            ("--border", "#45475a"),
            ("--border-default", "#45475a"),
            ("--border-strong", "#7f849c"),
            ("--border-focus", "#b4befe"),
            ("--hover", "#3b3d4f"),
            ("--active", "#4a4c5e"),
            ("--selected", "#3b3d52"),
            ("--accent-primary", "#b4befe"),
            ("--accent-primary-hover", "#c4cbff"),
            ("--accent-primary-active", "#a0a8e8"),
            ("--accent-primary-soft", "#3b3d52"),
            ("--accent-primary-text", "#1e1e2e"),
            ("--accent-on-soft", "#cdd6f4"),
            ("--accent-muted", "#3b3d52"),
            ("--accent-underglow", "#4c518d"),
            ("--accent-error", "#f38ba8"),
            ("--success", "#94e2d5"),
            ("--warning", "#f9e2af"),
            ("--overlay-backdrop", "rgba(17, 17, 27, 0.65)"),
        ]),
    }
}

/// Built-in Nord theme.
#[must_use]
pub fn nord_theme() -> ThemeDefinition {
    ThemeDefinition {
        id: "nord".to_owned(),
        label: "Nord".to_owned(),
        color_scheme: ColorScheme::Dark,
        is_dark: true,
        root_class: Some("nord".to_owned()),
        canvas: CanvasPalette {
            bg: "#3b4252".to_owned(),
            bond: "#eceff4".to_owned(),
            bond_hover: "#6c7086".to_owned(),
            bond_selected: "#88c0d0".to_owned(),
            atom_default: "#eceff4".to_owned(),
            ghost: "#6c7086".to_owned(),
            marquee_stroke: "#88c0d0".to_owned(),
            marquee_fill: "rgba(136, 192, 208, 0.15)".to_owned(),
            crosshair: "rgba(236, 239, 244, 0.12)".to_owned(),
        },
        css_vars: build_vars(&[
            ("--app-backdrop", "#2e3440"),
            ("--background", "#2e3440"),
            ("--grid-pattern", "#343b47"),
            ("--app-grid-line", "#343b47"),
            ("--app-card-bg", "#3b4252"),
            ("--app-card-border", "#b5c2d2"),
            ("--app-chrome-bg", "#3b4252"),
            ("--app-chrome-border", "#4c566a"),
            ("--app-chrome-text", "#eceff4"),
            ("--app-sidebar-bg", "#3b4252"),
            ("--app-sidebar-toggle-bg", "rgba(59, 66, 82, 0.92)"),
            ("--app-sidebar-toggle-border", "#b5c2d2"),
            ("--color-molecule-canvas", "#3b4252"),
            ("--color-canvas-stroke", "#eceff4"),
            ("--color-canvas-grid", "#4c566a"),
            ("--surface", "#3b4252"),
            ("--surface-elevated", "#3b4252"),
            ("--elevated", "#3b4252"),
            ("--bg-elevated", "#3b4252"),
            ("--header", "#3b4252"),
            ("--input-bg", "#3b4252"),
            ("--input-border", "#5c667a"),
            ("--foreground", "#eceff4"),
            ("--foreground-subtle", "#d8dee9"),
            ("--foreground-muted", "#e5e9f0"),
            ("--foreground-inverse", "#2e3440"),
            ("--text-primary", "#eceff4"),
            ("--text-secondary", "#e5e9f0"),
            ("--text-muted", "#d8dee9"),
            ("--frame-border", "#b5c2d2"),
            (
                "--frame-inset-shadow",
                "inset 0 1px 2px rgba(0, 0, 0, 0.25)",
            ),
            ("--border", "#4c566a"),
            ("--border-default", "#4c566a"),
            ("--border-strong", "#6a768c"),
            ("--border-focus", "#88c0d0"),
            ("--hover", "#3e4656"),
            ("--active", "#4a5568"),
            ("--selected", "#384859"),
            ("--accent-primary", "#88c0d0"),
            ("--accent-primary-hover", "#8fbcbb"),
            ("--accent-primary-active", "#6ba3b3"),
            ("--accent-primary-soft", "#2e3e45"),
            ("--accent-primary-text", "#2e3440"),
            ("--accent-on-soft", "#a3d5e3"),
            ("--accent-muted", "#2e3e45"),
            ("--accent-underglow", "#88c0d0"),
            ("--accent-error", "#bf616a"),
            ("--success", "#a3be8c"),
            ("--warning", "#ebcb8b"),
            ("--overlay-backdrop", "rgba(36, 41, 51, 0.65)"),
        ]),
    }
}

/// Pure-Rust registry managing built-in (`light`, `dark`, `mocha`, `nord`) and custom themes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeRegistry {
    themes: Vec<ThemeDefinition>,
    mode: String,
    prefers_dark: bool,
}

impl Default for ThemeRegistry {
    fn default() -> Self {
        Self::new_default()
    }
}

impl ThemeRegistry {
    #[must_use]
    pub fn new_default() -> Self {
        Self {
            themes: vec![light_theme(), dark_theme(), mocha_theme(), nord_theme()],
            mode: "light".to_owned(),
            prefers_dark: false,
        }
    }

    pub fn with_themes(
        initial_themes: Vec<ThemeDefinition>,
        default_mode: &str,
    ) -> Result<Self, CoreError> {
        if initial_themes.is_empty() {
            return Err(CoreError::InvalidInput(
                "ThemeRegistry requires at least one ThemeDefinition.".to_owned(),
            ));
        }
        let mode = if default_mode == "auto" || initial_themes.iter().any(|t| t.id == default_mode)
        {
            default_mode.to_owned()
        } else {
            initial_themes[0].id.clone()
        };
        Ok(Self {
            themes: initial_themes,
            mode,
            prefers_dark: false,
        })
    }

    pub fn register(&mut self, theme: ThemeDefinition) {
        if let Some(slot) = self.themes.iter_mut().find(|t| t.id == theme.id) {
            *slot = theme;
        } else {
            self.themes.push(theme);
        }
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&ThemeDefinition> {
        self.themes.iter().find(|t| t.id == id)
    }

    #[must_use]
    pub fn list(&self) -> &[ThemeDefinition] {
        &self.themes
    }

    #[must_use]
    pub fn mode(&self) -> &str {
        &self.mode
    }

    pub fn set_system_prefers_dark(&mut self, prefers_dark: bool) {
        self.prefers_dark = prefers_dark;
    }

    #[must_use]
    pub fn active(&self) -> &ThemeDefinition {
        if self.mode == "auto" {
            let resolved = if self.prefers_dark { "dark" } else { "light" };
            return self.get(resolved).unwrap_or(&self.themes[0]);
        }
        self.get(&self.mode).unwrap_or(&self.themes[0])
    }

    pub fn set_active(&mut self, id: &str) -> Result<&ThemeDefinition, CoreError> {
        if id != "auto" && self.get(id).is_none() {
            let names: Vec<&str> = self.themes.iter().map(|t| t.id.as_str()).collect();
            return Err(CoreError::NotFound(format!(
                "Unknown theme id \"{id}\" (registered: auto, {}).",
                names.join(", ")
            )));
        }
        self.mode = id.to_owned();
        Ok(self.active())
    }

    /// Toggle between `light` and `dark`, or cycle through all registered themes when `all == true`.
    pub fn cycle(&mut self, all: bool) -> &ThemeDefinition {
        if !all && self.get("light").is_some() && self.get("dark").is_some() {
            let target = if self.active().is_dark {
                "light"
            } else {
                "dark"
            };
            self.mode = target.to_owned();
            return self.active();
        }
        let active_id = self.active().id.clone();
        let idx = self
            .themes
            .iter()
            .position(|t| t.id == active_id)
            .unwrap_or(0);
        let next_id = self.themes[(idx + 1) % self.themes.len()].id.clone();
        self.mode = next_id;
        self.active()
    }
}

// ---------- PanelRegistry ----------

/// Application embedding mode (`standalone` drawer vs full `notebook` ELN).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppMode {
    #[default]
    Standalone,
    Notebook,
}

/// Mounting slot for composable workspace panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PanelSlot {
    Header,
    RightSidebar,
    BottomDock,
}

/// Panel descriptor and live visibility/enabled state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelState {
    pub id: String,
    pub title: String,
    pub slot: PanelSlot,
    pub default_open: bool,
    pub open: bool,
    pub enabled: bool,
}

/// Composable registry of workspace panels (`page-nav`, `project-list`, `reagent-table`, etc.).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelRegistry {
    panels: Vec<PanelState>,
}

impl PanelRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn create_default(mode: AppMode, enabled_ids: Option<&[&str]>) -> Self {
        let mut reg = Self::new();
        let is_included = |id: &str, fallback: bool| -> bool {
            enabled_ids.map_or(fallback, |ids| ids.contains(&id))
        };
        reg.register(
            "page-nav",
            "Page Navigation",
            PanelSlot::Header,
            true,
            is_included("page-nav", mode == AppMode::Notebook),
        );
        reg.register(
            "project-list",
            "Project Items Sidebar",
            PanelSlot::RightSidebar,
            true,
            is_included("project-list", true),
        );
        reg.register(
            "reagent-table",
            "Reagent Table",
            PanelSlot::BottomDock,
            true,
            is_included("reagent-table", mode == AppMode::Notebook),
        );
        reg
    }

    pub fn register(
        &mut self,
        id: impl Into<String>,
        title: impl Into<String>,
        slot: PanelSlot,
        default_open: bool,
        enabled: bool,
    ) {
        let id = id.into();
        let state = PanelState {
            id: id.clone(),
            title: title.into(),
            slot,
            default_open,
            open: default_open,
            enabled,
        };
        if let Some(existing) = self.panels.iter_mut().find(|p| p.id == id) {
            *existing = state;
        } else {
            self.panels.push(state);
        }
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        if let Some(p) = self.panels.iter_mut().find(|p| p.id == id) {
            p.enabled = enabled;
        }
    }

    pub fn set_open(&mut self, id: &str, open: bool) -> bool {
        let Some(p) = self.panels.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        if !p.enabled {
            return false;
        }
        p.open = open;
        true
    }

    pub fn toggle(&mut self, id: &str) -> bool {
        let Some(p) = self.panels.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        if !p.enabled {
            return false;
        }
        p.open = !p.open;
        p.open
    }

    #[must_use]
    pub fn is_open(&self, id: &str) -> bool {
        self.panels
            .iter()
            .find(|p| p.id == id)
            .is_some_and(|p| p.enabled && p.open)
    }

    #[must_use]
    pub fn is_enabled(&self, id: &str) -> bool {
        self.panels
            .iter()
            .find(|p| p.id == id)
            .is_some_and(|p| p.enabled)
    }

    #[must_use]
    pub fn list(&self) -> &[PanelState] {
        &self.panels
    }
}

// ---------- OverlayRegistry ----------

/// Floating canvas overlay identifiers matching `src/registries/OverlayRegistry.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OverlayId {
    #[serde(rename = "transform-toolbar")]
    TransformToolbar,
    #[serde(rename = "context-menu")]
    ContextMenu,
    #[serde(rename = "element-picker")]
    ElementPicker,
    #[serde(rename = "ring-template-picker")]
    RingTemplatePicker,
    #[serde(rename = "molecular-info")]
    MolecularInfo,
}

/// State of one registered floating overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayState {
    pub id: OverlayId,
    pub title: String,
    pub enabled: bool,
    pub open: bool,
}

/// Composable registry of floating canvas overlays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayRegistry {
    overlays: Vec<OverlayState>,
}

impl OverlayRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn create_default(enabled_ids: Option<&[OverlayId]>) -> Self {
        let mut reg = Self::new();
        let has = |id: OverlayId| enabled_ids.is_none_or(|ids| ids.contains(&id));
        reg.register(
            OverlayId::TransformToolbar,
            "Selection Transform Toolbar & Rotation Dial",
            has(OverlayId::TransformToolbar),
            false,
        );
        reg.register(
            OverlayId::ContextMenu,
            "Context Menu & Inline Label Editor",
            has(OverlayId::ContextMenu),
            false,
        );
        reg.register(
            OverlayId::ElementPicker,
            "Periodic Table Element Picker",
            has(OverlayId::ElementPicker),
            false,
        );
        reg.register(
            OverlayId::RingTemplatePicker,
            "Ring Template Picker Dialog",
            has(OverlayId::RingTemplatePicker),
            false,
        );
        reg.register(
            OverlayId::MolecularInfo,
            "Molecular Formula & Mass Overlay",
            has(OverlayId::MolecularInfo),
            false,
        );
        reg
    }

    pub fn register(&mut self, id: OverlayId, title: impl Into<String>, enabled: bool, open: bool) {
        let state = OverlayState {
            id,
            title: title.into(),
            enabled,
            open,
        };
        if let Some(existing) = self.overlays.iter_mut().find(|o| o.id == id) {
            *existing = state;
        } else {
            self.overlays.push(state);
        }
    }

    pub fn set_enabled(&mut self, id: OverlayId, enabled: bool) {
        if let Some(o) = self.overlays.iter_mut().find(|o| o.id == id) {
            o.enabled = enabled;
            if !enabled {
                o.open = false;
            }
        }
    }

    pub fn set_open(&mut self, id: OverlayId, open: bool) -> bool {
        let Some(o) = self.overlays.iter_mut().find(|o| o.id == id) else {
            return false;
        };
        if !o.enabled {
            return false;
        }
        o.open = open;
        true
    }

    #[must_use]
    pub fn is_open(&self, id: OverlayId) -> bool {
        self.overlays
            .iter()
            .find(|o| o.id == id)
            .is_some_and(|o| o.enabled && o.open)
    }

    #[must_use]
    pub fn is_enabled(&self, id: OverlayId) -> bool {
        self.overlays
            .iter()
            .find(|o| o.id == id)
            .is_some_and(|o| o.enabled)
    }

    #[must_use]
    pub fn list(&self) -> &[OverlayState] {
        &self.overlays
    }
}

// ---------- CommandDescriptor & KeymapRegistry ----------

/// Logical category of a command in `CommandRegistry` / `AgentManifest`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandCategory {
    History,
    Tool,
    Draw,
    Edit,
    Selection,
    Transform,
    View,
    Theme,
    Notebook,
    Reagent,
    Io,
    Panel,
    Overlay,
}

/// JSON Schema primitive type for command parameter metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamType {
    String,
    Number,
    Boolean,
    Object,
    Array,
}

/// Parameter descriptor for self-describing commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandParamSchema {
    #[serde(rename = "type")]
    pub param_type: ParamType,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(default, rename = "enum", skip_serializing_if = "Option::is_none")]
    pub allowed_values: Option<Vec<Value>>,
}

/// Self-describing command metadata exposed to UI palettes and `window.snapchem.describe()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandDescriptor {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: CommandCategory,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<BTreeMap<String, CommandParamSchema>>,
    pub enabled: bool,
}

/// Structured command execution response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandExecutionResult {
    pub ok: bool,
    pub command_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Portable keybinding mapping a normalized chord to a command ID and arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyBinding {
    pub chord: String,
    pub command_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<BTreeMap<String, Value>>,
}

/// Platform-agnostic keyboard event descriptor for [`normalize_key_chord`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEventInput {
    pub key: String,
    pub meta_key: bool,
    pub ctrl_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
}

/// Normalize a keyboard event into a portable chord string like `"Mod+Shift+z"`,
/// `"ArrowUp"`, or `"."` (matching `normalizeKeyChord` in `CommandRegistry.ts`).
#[must_use]
pub fn normalize_key_chord(event: &KeyEventInput) -> String {
    let mut parts: Vec<String> = Vec::new();
    let is_single_char = event.key.chars().count() == 1;
    if event.meta_key || event.ctrl_key {
        parts.push("Mod".to_owned());
    }
    if event.alt_key {
        parts.push("Alt".to_owned());
    }
    if event.shift_key && !is_single_char {
        parts.push("Shift".to_owned());
    }
    let key = if is_single_char {
        event.key.to_lowercase()
    } else {
        event.key.clone()
    };
    if event.shift_key && (event.meta_key || event.ctrl_key) && is_single_char {
        parts.push("Shift".to_owned());
    }
    parts.push(key);
    parts.join("+")
}

/// Pure-Rust keyboard shortcut registry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapRegistry {
    bindings: Vec<KeyBinding>,
}

impl KeymapRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn create_default() -> Self {
        let mut reg = Self::new();
        reg.bind("Mod+z", "history.undo", None);
        reg.bind("Mod+Shift+z", "history.redo", None);
        reg.bind(
            "Mod+a",
            "selection.set",
            Some(BTreeMap::from([("all".to_owned(), Value::Bool(true))])),
        );
        reg.bind("Mod+d", "transform.duplicate", None);
        reg.bind(
            ".",
            "transform.rotate",
            Some(BTreeMap::from([("degrees".to_owned(), Value::from(15))])),
        );
        reg.bind(
            ",",
            "transform.rotate",
            Some(BTreeMap::from([("degrees".to_owned(), Value::from(-15))])),
        );
        reg.bind(
            "h",
            "transform.flip",
            Some(BTreeMap::from([(
                "axis".to_owned(),
                Value::String("horizontal".to_owned()),
            )])),
        );
        reg.bind(
            "v",
            "transform.flip",
            Some(BTreeMap::from([(
                "axis".to_owned(),
                Value::String("vertical".to_owned()),
            )])),
        );
        reg.bind(
            "1",
            "tool.select",
            Some(BTreeMap::from([(
                "tool".to_owned(),
                Value::String("single".to_owned()),
            )])),
        );
        reg.bind(
            "2",
            "tool.select",
            Some(BTreeMap::from([(
                "tool".to_owned(),
                Value::String("double".to_owned()),
            )])),
        );
        reg.bind(
            "0",
            "tool.select",
            Some(BTreeMap::from([(
                "tool".to_owned(),
                Value::String("phenyl".to_owned()),
            )])),
        );
        reg.bind(
            "e",
            "tool.select",
            Some(BTreeMap::from([(
                "tool".to_owned(),
                Value::String("eraser".to_owned()),
            )])),
        );
        reg.bind(
            "t",
            "tool.select",
            Some(BTreeMap::from([(
                "tool".to_owned(),
                Value::String("text".to_owned()),
            )])),
        );
        reg
    }

    pub fn bind(
        &mut self,
        chord: impl Into<String>,
        command_id: impl Into<String>,
        args: Option<BTreeMap<String, Value>>,
    ) {
        let chord = chord.into();
        let entry = KeyBinding {
            chord: chord.clone(),
            command_id: command_id.into(),
            args,
        };
        if let Some(existing) = self.bindings.iter_mut().find(|b| b.chord == chord) {
            *existing = entry;
        } else {
            self.bindings.push(entry);
        }
    }

    pub fn unbind(&mut self, chord: &str) -> bool {
        let before = self.bindings.len();
        self.bindings.retain(|b| b.chord != chord);
        self.bindings.len() != before
    }

    #[must_use]
    pub fn list(&self) -> &[KeyBinding] {
        &self.bindings
    }

    #[must_use]
    pub fn resolve_chord(&self, chord: &str) -> Option<&KeyBinding> {
        self.bindings.iter().find(|b| b.chord == chord)
    }

    #[must_use]
    pub fn resolve(&self, event: &KeyEventInput) -> Option<&KeyBinding> {
        let chord = normalize_key_chord(event);
        self.resolve_chord(&chord)
    }
}

// ---------- AgentBridge Serde DTOs ----------

/// Structured event streamed by `window.snapchem.subscribe()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEvent {
    pub seq: u64,
    #[serde(rename = "type")]
    pub event_type: String,
    pub timestamp: u64,
    pub detail: BTreeMap<String, Value>,
}

/// Active theme summary in [`AgentSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentThemeInfo {
    pub id: String,
    pub mode: String,
    pub is_dark: bool,
    pub registered: Vec<String>,
}

/// Viewport transform summary in [`AgentSnapshot`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentViewportInfo {
    pub scale: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub width: f64,
    pub height: f64,
}

/// Page entry summary in [`AgentSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentPageInfo {
    pub id: String,
    pub title: String,
}

/// World-space axis-aligned bounding box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Molecule component summary in [`AgentSnapshot`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentMoleculeInfo {
    pub id: String,
    pub name: String,
    pub formula: String,
    pub molecular_weight: f64,
    pub smiles: String,
    pub atom_ids: Vec<u64>,
    pub bond_ids: Vec<u64>,
    pub bounds: AgentBounds,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ghs_labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub h_codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ghs_signal_word: Option<String>,
}

/// Free-text annotation entry in [`AgentSnapshot`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTextInfo {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub screen_x: f64,
    pub screen_y: f64,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
}

/// Atom entry in [`AgentSnapshot`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAtomInfo {
    pub id: u64,
    pub element: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub charge: i32,
    pub molecule_id: String,
    pub x: f64,
    pub y: f64,
    pub screen_x: f64,
    pub screen_y: f64,
}

/// Bond entry in [`AgentSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentBondInfo {
    pub id: u64,
    pub a: u64,
    pub b: u64,
    pub order: u8,
    pub stereo: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double_orient: Option<u8>,
}

/// Complete deterministic JSON state snapshot returned by `window.snapchem.snapshot()`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSnapshot {
    pub version: String,
    pub mode: AppMode,
    pub theme: AgentThemeInfo,
    pub active_tool: String,
    pub viewport: AgentViewportInfo,
    pub pages: Vec<AgentPageInfo>,
    pub active_page_id: String,
    pub selected_atom_ids: Vec<u64>,
    #[serde(default)]
    pub invalid_valence_atom_ids: Vec<u64>,
    pub molecules: Vec<AgentMoleculeInfo>,
    pub atoms: Vec<AgentAtomInfo>,
    pub bonds: Vec<AgentBondInfo>,
    #[serde(default)]
    pub texts: Vec<AgentTextInfo>,
    pub reagent_rows: Vec<Value>,
    pub panels: Vec<PanelState>,
    pub overlays: Vec<OverlayState>,
}

/// Registered theme descriptor inside [`AgentManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentThemeSummary {
    pub id: String,
    pub label: String,
    pub is_dark: bool,
}

/// Ring template descriptor inside [`AgentManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTemplateSummary {
    pub name: String,
    pub category: String,
}

/// Self-describing capability manifest returned by `window.snapchem.describe()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentManifest {
    pub api_version: String,
    pub app: String,
    pub commands: Vec<CommandDescriptor>,
    pub keybindings: Vec<KeyBinding>,
    pub themes: Vec<AgentThemeSummary>,
    pub panels: Vec<PanelState>,
    pub overlays: Vec<OverlayState>,
    pub templates: Vec<AgentTemplateSummary>,
}
