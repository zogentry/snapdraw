//! Shared pure-Rust UI components mirroring SnapChem `0.33.1` (`ui/button.tsx`,
//! `ui/input.tsx`, `ui/spinner.tsx`, framed cards, action pills, modals, and dividers).
//!
//! Class-string builders compile on all targets and can be unit-tested natively; DOM
//! helpers under [`web`] construct elements directly without intermediate wrapper spans.

/// Button style variant matching TS `buttonVariants`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    #[default]
    Filled,
    Outlined,
    Soft,
    Minimal,
    Ghost,
}

/// Button semantic intent matching TS `buttonVariants`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonIntent {
    #[default]
    None,
    Primary,
    Success,
    Warning,
    Danger,
    Accent,
}

/// Button size preset matching TS `buttonVariants`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonSize {
    Small,
    #[default]
    Default,
    Large,
    Icon,
}

/// Input semantic intent matching TS `inputVariants`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputIntent {
    #[default]
    None,
    Primary,
    Success,
    Warning,
    Danger,
}

/// Input size preset matching TS `inputVariants`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputSize {
    Small,
    #[default]
    Default,
    Large,
}

/// Spinner size preset matching TS `spinner.tsx`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpinnerSize {
    Small,
    #[default]
    Default,
    Large,
}

pub const FRAME_BORDER_STYLE: &str = "border: 1px solid var(--frame-border);";

pub const SOFT_ACTION_BTN_CLASS: &str = "w-full h-10 flex items-center justify-center gap-2 bg-accent-muted text-accent-on-soft cursor-pointer font-semibold text-sm rounded-xl shadow-sm hover:shadow-accent-glow active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] transition-all";
pub const SOFT_ACTION_BTN_STYLE: &str = "border: 1px solid var(--accent-on-soft);";
pub const DISABLED_ACTION_BTN_CLASS: &str = "w-full h-10 flex items-center justify-center gap-2 bg-muted/30 text-muted cursor-not-allowed font-semibold text-sm rounded-xl border border-default opacity-60";
pub const OAUTH_ACTION_BTN_CLASS: &str = "w-full h-10 flex items-center justify-center gap-2 bg-surface rounded-xl hover:bg-[var(--hover)] active:bg-[var(--active)] disabled:opacity-50 disabled:cursor-not-allowed transition-colors cursor-pointer text-foreground text-sm font-medium";

pub const TOP_ACTION_LINK_CLASS: &str = "text-sm text-muted-foreground hover:text-foreground transition-colors cursor-pointer bg-transparent border-none px-0 py-2 mb-2 flex items-center gap-1 disabled:opacity-50 disabled:cursor-not-allowed";

pub const ERROR_BANNER_CLASS: &str =
    "mb-4 p-3 bg-red-50 dark:bg-red-900/20 border border-red-200 dark:border-red-800 rounded-md";
pub const ERROR_TEXT_CLASS: &str = "text-sm text-red-600 dark:text-red-400";

const BUTTON_BASE_CLASS: &str = "inline-flex items-center justify-center rounded-[3px] text-sm font-normal leading-[1.42857] transition-[background-color,box-shadow,color,border-color] duration-200 ease-in-out focus-visible:outline-none disabled:pointer-events-none disabled:opacity-50 cursor-pointer";
const INPUT_BASE_CLASS: &str = "focus-custom flex w-full rounded-[3px] bg-surface text-foreground text-sm shadow-none placeholder:text-foreground-muted placeholder:font-normal focus:outline-none disabled:cursor-not-allowed disabled:opacity-50 file:border-0 file:bg-transparent file:text-sm file:font-medium transition-colors";

fn has_bare_border_color_override(extra: &str) -> bool {
    extra.split_whitespace().any(|tok| {
        if tok.contains(':') {
            return false;
        }
        let Some(rest) = tok.strip_prefix("border-") else {
            return false;
        };
        if matches!(
            rest,
            "0" | "2"
                | "4"
                | "8"
                | "t"
                | "b"
                | "l"
                | "r"
                | "x"
                | "y"
                | "solid"
                | "dashed"
                | "dotted"
                | "double"
                | "hidden"
                | "none"
                | "collapse"
                | "separate"
        ) {
            return false;
        }
        if rest.starts_with("t-")
            || rest.starts_with("b-")
            || rest.starts_with("l-")
            || rest.starts_with("r-")
            || rest.starts_with("x-")
            || rest.starts_with("y-")
        {
            return false;
        }
        true
    })
}

/// Builds Tailwind class list matching TS `ui/button.tsx` (`buttonVariants`).
#[must_use]
pub fn button_classes(
    variant: ButtonVariant,
    intent: ButtonIntent,
    size: ButtonSize,
    left_icon: bool,
    right_icon: bool,
    extra: &str,
) -> String {
    let mut parts: Vec<&str> = vec![BUTTON_BASE_CLASS];

    let intent_cls = match intent {
        ButtonIntent::None => {
            if has_bare_border_color_override(extra) {
                "bg-surface text-foreground border hover:bg-[var(--hover)] hover:border-default active:bg-[var(--active)] active:border-default active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] focus-visible:ring-2 focus-visible:ring-component-focus-ring focus-visible:ring-offset-1 shadow-sm hover:shadow active:shadow-sm"
            } else {
                "bg-surface text-foreground border border-default hover:bg-[var(--hover)] hover:border-default active:bg-[var(--active)] active:border-default active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] focus-visible:ring-2 focus-visible:ring-component-focus-ring focus-visible:ring-offset-1 shadow-sm hover:shadow active:shadow-sm"
            }
        }
        ButtonIntent::Primary => "bg-intent-primary text-on-primary border border-intent-primary-active hover:bg-intent-primary-hover hover:border-intent-primary-active active:bg-intent-primary-active active:border-intent-primary-active active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] focus-visible:ring-2 focus-visible:ring-intent-primary focus-visible:ring-offset-1 shadow-sm hover:shadow active:shadow-sm",
        ButtonIntent::Success => "bg-intent-success text-on-success border border-intent-success-active hover:bg-intent-success-hover hover:border-intent-success-active active:bg-intent-success-active active:border-intent-success-active active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] focus-visible:ring-2 focus-visible:ring-intent-success focus-visible:ring-offset-1 shadow-sm hover:shadow active:shadow-sm",
        ButtonIntent::Warning => "bg-intent-warning text-on-warning border border-intent-warning-active hover:bg-intent-warning-hover hover:border-intent-warning-active active:bg-intent-warning-active active:border-intent-warning-active active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] focus-visible:ring-2 focus-visible:ring-intent-warning focus-visible:ring-offset-1 shadow-sm hover:shadow active:shadow-sm",
        ButtonIntent::Danger => "bg-intent-danger text-on-error border border-intent-danger-active hover:bg-intent-danger-hover hover:border-intent-danger-active active:bg-intent-danger-active active:border-intent-danger-active active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] focus-visible:ring-2 focus-visible:ring-intent-danger focus-visible:ring-offset-1 shadow-sm hover:shadow active:shadow-sm",
        ButtonIntent::Accent => "bg-accent text-on-accent border border-accent hover:bg-accent-hover hover:border-accent-hover active:bg-accent-active active:border-accent-active active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-1 shadow-sm hover:shadow-accent-glow active:shadow-sm",
    };
    parts.push(intent_cls);

    match variant {
        ButtonVariant::Filled => {}
        ButtonVariant::Outlined => {
            parts.push("bg-transparent !shadow-none border");
            let outlined_intent = match intent {
                ButtonIntent::None => "!border-frame !text-foreground hover:!bg-[var(--hover)] hover:!border-frame active:!bg-[var(--active)] active:!border-frame",
                ButtonIntent::Primary => "!border-intent-primary !text-intent-primary hover:!bg-primary-50 hover:!border-intent-primary hover:!text-intent-primary active:!bg-primary-100 active:!border-intent-primary active:!text-intent-primary",
                ButtonIntent::Success => "!border-intent-success !text-intent-success hover:!bg-success-50 hover:!border-intent-success hover:!text-intent-success active:!bg-success-100 active:!border-intent-success active:!text-intent-success",
                ButtonIntent::Warning => "!border-intent-warning !text-intent-warning hover:!bg-warning-50 hover:!border-intent-warning hover:!text-intent-warning active:!bg-warning-100 active:!border-intent-warning active:!text-intent-warning",
                ButtonIntent::Danger => "!border-intent-danger !text-intent-danger hover:!bg-danger-50 hover:!border-intent-danger hover:!text-intent-danger active:!bg-danger-100 active:!border-intent-danger active:!text-intent-danger",
                ButtonIntent::Accent => "!border-accent !text-accent hover:!bg-accent-muted hover:!border-accent hover:!text-accent active:!bg-accent-muted active:!border-accent-active active:!text-accent",
            };
            parts.push(outlined_intent);
        }
        ButtonVariant::Soft => {
            parts.push("border");
            match intent {
                ButtonIntent::Accent => parts.push("!bg-accent-muted !text-accent-on-soft !border-[var(--accent-on-soft)] !font-semibold shadow-sm hover:!bg-accent-muted hover:!text-accent-on-soft hover:!shadow-accent-glow active:!bg-accent-muted active:!text-accent-on-soft active:!shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] focus-visible:!ring-2 focus-visible:!ring-accent focus-visible:!ring-offset-1"),
                ButtonIntent::None => parts.push("!bg-[var(--hover)] !text-foreground !border-default shadow-sm hover:!shadow active:!shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)]"),
                _ => {}
            }
        }
        ButtonVariant::Minimal => {
            parts.push("bg-transparent !border-none !shadow-none active:shadow-none focus-visible:!shadow-none focus-visible:!ring-0");
            let minimal_intent = match intent {
                ButtonIntent::None => {
                    "!text-foreground hover:!bg-[var(--hover)] active:!bg-[var(--active)]"
                }
                ButtonIntent::Primary => {
                    "!text-intent-primary hover:!bg-primary-50 active:!bg-primary-100"
                }
                ButtonIntent::Success => {
                    "!text-intent-success hover:!bg-success-50 active:!bg-success-100"
                }
                ButtonIntent::Warning => {
                    "!text-intent-warning hover:!bg-warning-50 active:!bg-warning-100"
                }
                ButtonIntent::Danger => {
                    "!text-intent-danger hover:!bg-danger-50 active:!bg-danger-100"
                }
                ButtonIntent::Accent => {
                    "!text-accent hover:!bg-accent-muted active:!bg-accent-muted hover:!text-accent"
                }
            };
            parts.push(minimal_intent);
        }
        ButtonVariant::Ghost => {
            parts.push("bg-transparent !border-none !shadow-none hover:bg-[var(--hover)] active:bg-[var(--active)] active:shadow-none focus-visible:!shadow-none focus-visible:!ring-0");
        }
    }

    match size {
        ButtonSize::Small => {
            parts.push("h-[24px] px-[7px] text-xs leading-[24px]");
            if right_icon {
                parts.push("pr-[4px]");
            }
            if left_icon {
                parts.push("pl-[4px]");
            }
        }
        ButtonSize::Default => {
            parts.push("h-[30px] px-[10px] text-sm leading-[30px]");
            if right_icon {
                parts.push("pr-[7px]");
            }
            if left_icon {
                parts.push("pl-[7px]");
            }
        }
        ButtonSize::Large => {
            parts.push("h-[40px] px-[15px] text-base leading-[40px]");
            if right_icon {
                parts.push("pr-[10px]");
            }
            if left_icon {
                parts.push("pl-[10px]");
            }
        }
        ButtonSize::Icon => {
            if right_icon {
                parts.push("pr-[7px]");
            }
            if left_icon {
                parts.push("pl-[7px]");
            }
        }
    }

    let trimmed = extra.trim();
    if !trimmed.is_empty() {
        parts.push(trimmed);
    }
    parts.join(" ")
}

/// Builds Tailwind class list matching TS `ui/input.tsx` (`inputVariants`).
#[must_use]
pub fn input_classes(intent: InputIntent, size: InputSize, extra: &str) -> String {
    let intent_cls = match intent {
        InputIntent::None => "border border-default hover:border-default focus:border-[var(--accent-primary)]",
        InputIntent::Primary => "border border-intent-primary hover:border-intent-primary-hover focus:border-intent-primary-active",
        InputIntent::Success => "border border-intent-success hover:border-intent-success-hover focus:border-intent-success-active",
        InputIntent::Warning => "border border-intent-warning hover:border-intent-warning-hover focus:border-intent-warning-active",
        InputIntent::Danger => "border border-intent-danger hover:border-intent-danger-hover focus:border-intent-danger-active",
    };
    let size_cls = match size {
        InputSize::Small => "h-[24px] px-[8px] py-[2px] text-xs",
        InputSize::Default => "h-[30px] px-[10px] py-[5px] text-sm",
        InputSize::Large => "h-[40px] px-[12px] py-[8px] text-base",
    };
    let trimmed = extra.trim();
    if trimmed.is_empty() {
        format!("{INPUT_BASE_CLASS} {intent_cls} {size_cls}")
    } else {
        format!("{INPUT_BASE_CLASS} {intent_cls} {size_cls} {trimmed}")
    }
}

/// Builds Tailwind class list matching TS `ui/spinner.tsx`.
#[must_use]
pub fn spinner_classes(size: SpinnerSize, extra: &str) -> String {
    let size_cls = match size {
        SpinnerSize::Small => "h-3 w-3",
        SpinnerSize::Default => "h-4 w-4",
        SpinnerSize::Large => "h-6 w-6",
    };
    let trimmed = extra.trim();
    if trimmed.is_empty() {
        format!("animate-spin rounded-full border-2 border-transparent border-t-muted border-r-muted {size_cls}")
    } else {
        format!("animate-spin rounded-full border-2 border-transparent border-t-muted border-r-muted {size_cls} {trimmed}")
    }
}

/// Tailwind class string for compact segmented pill buttons (`Current`/`All`, `Page #`/`Modified`).
#[must_use]
pub const fn segmented_pill_btn_classes(active: bool) -> &'static str {
    if active {
        "h-6 px-2 flex items-center gap-1 rounded-[3px] transition-colors cursor-pointer text-xs font-medium bg-accent/20 text-accent"
    } else {
        "h-6 px-2 flex items-center gap-1 rounded-[3px] transition-colors cursor-pointer text-xs font-medium text-muted-foreground hover:text-foreground hover:bg-[var(--hover)]"
    }
}

/// Uppercase settings section header matching TS `SectionHeader` (`settings-primitives.tsx`).
pub const SETTINGS_SECTION_HEADER_CLASS: &str =
    "text-[12px] font-semibold text-muted-foreground uppercase tracking-wide mb-3";
/// Elevated bordered card matching TS `SettingsCard` (`settings-primitives.tsx`).
pub const SETTINGS_CARD_CLASS: &str = "p-3 bg-elevated rounded-lg border border-default";
/// Bottom-bordered row matching TS `InfoRow` (`settings-primitives.tsx`).
pub const SETTINGS_INFO_ROW_CLASS: &str =
    "flex items-center justify-between py-2 border-b border-default/50";
/// Page heading matching TS `Dashboard.tsx` section `<h1>`.
pub const SETTINGS_PAGE_TITLE_CLASS: &str =
    "text-lg font-semibold mb-5 border-b border-default pb-2.5";
/// Soft accent "Launch App" button matching TS `Dashboard.tsx:2234`.
pub const SOFT_LAUNCH_BTN_CLASS: &str = "block w-full px-3 py-2.5 bg-accent-muted text-accent-on-soft cursor-pointer font-semibold text-sm rounded-xl shadow-sm hover:shadow-accent-glow active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] transition-all";
/// Dropdown menu item matching TS 0.33.1 `UserAccountDropdown` menu buttons.
pub const DROPDOWN_MENU_ITEM_CLASS: &str = "w-full flex items-center gap-3 px-3 py-2 text-left text-sm text-foreground bg-transparent hover:bg-[var(--hover)] active:bg-[var(--active)] transition-colors duration-200 cursor-pointer border-none";
/// Square 32x32 toolbar icon button matching TS 0.33.1 `NotebookToolbar` / `CloudSyncStatus` / `AttachmentsMenu` / `ExportMenu`.
pub const TOOLBAR_ICON_BTN_CLASS: &str = "w-8 h-8 flex items-center justify-center rounded-[3px] border border-transparent bg-transparent hover:bg-[var(--hover)] active:bg-[var(--active)] text-foreground cursor-pointer";
/// Floating bottom-right `TABLE` / `CANVAS` toggle pill matching TS 0.33.1 `SnapDraw.tsx`.
pub const TABLE_TOGGLE_BTN_CLASS: &str = "h-6 px-2 flex items-center justify-center gap-1 bg-accent-muted text-accent-on-soft hover:bg-accent-muted/80 active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] transition-all cursor-pointer text-xs font-semibold font-mono rounded-[3px] border border-[var(--accent-on-soft)]";
/// Menu item row inside upward toolbar popovers (e.g. `AttachmentsMenu` add buttons).
pub const TOOLBAR_POPOVER_ITEM_CLASS: &str = "w-full flex items-center gap-2 px-2 py-1.5 rounded hover:bg-[var(--hover)] active:bg-[var(--active)] text-foreground cursor-pointer text-sm";

/// Form label base classes matching TS `ui/label.tsx`.
pub const UI_LABEL_CLASS: &str =
    "text-sm font-medium leading-none peer-disabled:cursor-not-allowed peer-disabled:opacity-70";
/// Form label with explicit `text-sm` matching TS `cn(labelVariants(), "text-sm")` (strips `leading-none`).
pub const UI_LABEL_TEXT_SM_CLASS: &str =
    "text-sm font-medium peer-disabled:cursor-not-allowed peer-disabled:opacity-70";
/// Segmented control wrapper matching TS `ui/segment-control.tsx` (`FRAME_BORDER_STYLE` border).
pub const SEGMENT_CONTROL_CLASS: &str = "flex rounded-[3px] shadow-sm overflow-hidden";

/// Computes button classes matching TS `ui/segment-control.tsx`.
#[must_use]
pub fn segment_control_btn_classes(active: bool, is_last: bool, disabled: bool) -> String {
    let mut parts = vec![
        "flex-1 px-3 py-2 text-sm font-semibold font-sans transition-all duration-200 focus:outline-none focus:ring-2 focus:ring-accent/50 focus:z-10",
    ];
    if active {
        parts.push("bg-accent-muted text-accent-on-soft cursor-default");
    } else {
        parts.push("bg-surface hover:bg-[var(--hover)] active:bg-[var(--active)] active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] text-foreground cursor-pointer");
    }
    if !is_last {
        parts.push("border-r border-frame");
    }
    if disabled {
        parts.push("opacity-40 cursor-not-allowed");
    }
    parts.join(" ")
}

/// Toggle switch classes matching TS `ui/switch.tsx`.
pub const SWITCH_LABEL_CLASS: &str = "inline-flex items-center cursor-pointer";
pub const SWITCH_INPUT_CLASS: &str = "sr-only peer";
pub const SWITCH_TRACK_CLASS: &str = "block w-10 h-6 rounded-full transition-all duration-200 border-2 border-[var(--border-strong)] bg-[var(--hover)] peer-checked:bg-accent peer-checked:border-accent peer-focus-visible:ring-2 peer-focus-visible:ring-accent peer-focus-visible:ring-offset-1 peer-focus-visible:ring-offset-surface pointer-events-none";
pub const SWITCH_HANDLE_CLASS: &str = "absolute left-1 top-1 w-4 h-4 rounded-full transition-all duration-200 bg-[var(--foreground-muted)] shadow-sm peer-checked:bg-white peer-checked:shadow-md peer-checked:translate-x-4 pointer-events-none";

/// 32x32 minimal navbar icon button matching TS `MoleculeEditorNavbar.tsx`.
#[must_use]
pub fn navbar_icon_btn_classes() -> String {
    button_classes(
        ButtonVariant::Minimal,
        ButtonIntent::None,
        ButtonSize::Icon,
        false,
        false,
        "h-8 w-8 p-0 text-xs",
    )
}

/// Copy format dropdown button matching TS `MoleculeEditorNavbar.tsx` `CopyDropdown`.
#[must_use]
pub fn copy_dropdown_btn_classes(disabled: bool) -> String {
    button_classes(
        ButtonVariant::Minimal,
        ButtonIntent::None,
        ButtonSize::Icon,
        false,
        false,
        if disabled {
            "h-8 px-1.5 gap-0.5 text-xs opacity-50 cursor-not-allowed"
        } else {
            "h-8 px-1.5 gap-0.5 text-xs"
        },
    )
}

/// Gear trigger button matching TS `SettingsPanel.tsx`.
#[must_use]
pub const fn settings_trigger_btn_classes(open: bool) -> &'static str {
    if open {
        "w-8 h-8 flex items-center justify-center rounded-[3px] border border-transparent transition-all cursor-pointer bg-accent/20 text-accent hover:bg-accent/30"
    } else {
        "w-8 h-8 flex items-center justify-center rounded-[3px] border border-transparent transition-all cursor-pointer bg-transparent hover:bg-[var(--hover)] active:bg-[var(--active)] text-foreground"
    }
}

pub const SETTINGS_POPOVER_CLASS: &str =
    "settings-panel-dropdown fixed w-72 p-4 bg-elevated rounded-lg shadow-md z-[9999] animate-fade-in";
pub const POPOVER_SURFACE_CLASS: &str =
    "fixed z-[100] bg-surface border rounded-xl shadow-md transition-opacity duration-150 animate-in fade-in-0 zoom-in-95";
pub const COPY_MENU_CLASS: &str =
    "absolute top-full right-0 mt-1 bg-surface border border-frame rounded-md shadow-lg z-50 py-1 min-w-[100px]";
pub const COPY_MENU_ITEM_CLASS: &str =
    "w-full px-3 py-1.5 text-left text-xs hover:bg-muted/50 flex items-center justify-between cursor-pointer";
pub const ZOOM_SLIDER_CLASS: &str = "w-32 h-1 appearance-none cursor-pointer rounded-full bg-[var(--slider-rail-color)] [&::-webkit-slider-runnable-track]:h-1 [&::-webkit-slider-runnable-track]:rounded-full [&::-webkit-slider-runnable-track]:bg-[var(--slider-rail-color)] [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-white [&::-webkit-slider-thumb]:border-[2px] [&::-webkit-slider-thumb]:border-[var(--slider-thumb-border)] [&::-webkit-slider-thumb]:shadow-md [&::-webkit-slider-thumb]:cursor-pointer [&::-webkit-slider-thumb]:-mt-1 [&::-moz-range-track]:h-1 [&::-moz-range-track]:rounded-full [&::-moz-range-track]:bg-[var(--slider-rail-color)] [&::-moz-range-thumb]:w-3 [&::-moz-range-thumb]:h-3 [&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:bg-white [&::-moz-range-thumb]:border-[2px] [&::-moz-range-thumb]:border-[var(--slider-thumb-border)] [&::-moz-range-thumb]:shadow-md [&::-moz-range-thumb]:cursor-pointer";
pub const ZOOM_SLIDER_STYLE: &str =
    "--slider-thumb-border: var(--foreground-muted); --slider-rail-color: var(--border-strong);";
pub const SIDEBAR_TOGGLE_BTN_CLASS: &str = "absolute top-2 right-2 w-6 h-6 flex items-center justify-center rounded bg-surface/80 hover:bg-muted/80 active:bg-muted transition-colors text-muted-foreground hover:text-foreground cursor-pointer z-[100] border border-frame";

/// Formats the centered `NotebookToolbar` page badge (`Williamson-001`, unpadded above 999).
#[must_use]
pub fn format_toolbar_page_badge(notebook_name: &str, page_num: u16) -> String {
    let trimmed = notebook_name.trim();
    let label = if trimmed.is_empty() {
        "Notebook"
    } else {
        trimmed
    };
    let num = page_num.max(1);
    if num < 1000 {
        format!("{label}-{num:03}")
    } else {
        format!("{label}-{num}")
    }
}

/// Intent variant matching TS `StatusMessage` (`settings-primitives.tsx`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusMessageIntent {
    Success,
    Error,
    Warning,
    Info,
}

/// Computes class list matching TS `StatusMessage` (`settings-primitives.tsx`).
#[must_use]
pub fn status_message_classes(intent: StatusMessageIntent, extra: &str) -> String {
    let intent_cls = match intent {
        StatusMessageIntent::Success => {
            "bg-green-50 dark:bg-green-900/20 border-green-200 dark:border-green-800 text-green-600 dark:text-green-400"
        }
        StatusMessageIntent::Error => {
            "bg-red-50 dark:bg-red-900/20 border-red-200 dark:border-red-800 text-red-600 dark:text-red-400"
        }
        StatusMessageIntent::Warning => {
            "bg-yellow-50 dark:bg-yellow-900/20 border-yellow-200 dark:border-yellow-800 text-yellow-600 dark:text-yellow-400"
        }
        StatusMessageIntent::Info => {
            "bg-blue-50 dark:bg-blue-900/20 border-blue-200 dark:border-blue-800 text-blue-600 dark:text-blue-400"
        }
    };
    let trimmed = extra.trim();
    if trimmed.is_empty() {
        format!("p-3 rounded-md border flex items-center gap-2 text-[12px] {intent_cls}")
    } else {
        format!("p-3 rounded-md border flex items-center gap-2 text-[12px] {intent_cls} {trimmed}")
    }
}

/// Computes class list matching TS `NavLink` (`Dashboard.tsx:3839-3844`).
#[must_use]
pub const fn sidebar_nav_link_classes(active: bool) -> &'static str {
    if active {
        "flex items-center justify-between w-full text-left px-3 py-2 cursor-pointer text-sm whitespace-nowrap rounded-r transition-colors text-primary border-l-2 border-primary bg-primary/10 font-medium"
    } else {
        "flex items-center justify-between w-full text-left px-3 py-2 cursor-pointer text-sm whitespace-nowrap rounded-r transition-colors text-muted border-l-2 border-transparent hover:text-foreground hover:bg-elevated"
    }
}

/// Draggable 16px horizontal split resize handle between `ProjectTable` and `ReactionSummary` (`SnapDraw.tsx:3312`).
pub const SIDEBAR_SPLIT_HANDLE_CLASS: &str =
    "h-4 flex-shrink-0 relative z-10 flex items-center justify-center";

/// `ReactionSummary` compact monospace table (`ReactionSummary.tsx:618`).
pub const REACTION_SUMMARY_TABLE_CLASS: &str =
    "w-full text-xs border-collapse font-mono bg-surface border border-frame";
pub const REACTION_SUMMARY_TH_COMPOUND_CLASS: &str =
    "text-left py-1 px-1.5 font-semibold border-b border-r border-frame";
pub const REACTION_SUMMARY_TH_EQUIV_CLASS: &str =
    "text-right py-1 px-1 font-semibold border-b border-r border-frame whitespace-nowrap";
pub const REACTION_SUMMARY_TH_AMOUNT_CLASS: &str =
    "text-right py-1 px-1 font-semibold border-b border-frame whitespace-nowrap cursor-pointer hover:text-accent transition-colors";
pub const REACTION_SUMMARY_TD_COMPOUND_CLASS: &str =
    "text-foreground font-medium py-0.5 align-middle border-t border-r border-frame px-1.5 max-w-0";
pub const REACTION_SUMMARY_TD_EQUIV_CLASS: &str =
    "text-muted-foreground font-mono font-medium text-xs align-middle py-0.5 text-right border-t border-r border-frame whitespace-nowrap px-1";
pub const REACTION_SUMMARY_TD_AMOUNT_CLASS: &str =
    "text-muted-foreground font-mono font-medium text-xs align-middle py-0.5 text-right border-t border-frame whitespace-nowrap px-1";

/// `CanvasReagentTable` & `Reaction Conditions` classes (`CanvasReagentTable.tsx:982-1567`).
pub const REAGENT_TABLE_HEADING_CLASS: &str = "text-sm font-semibold text-muted-foreground";
pub const REAGENT_ADD_BTN_CLASS: &str =
    "relative z-10 px-2 py-1 text-xs text-muted-foreground hover:text-foreground border border-dashed border-muted rounded transition-colors hover:border-accent cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed";
pub const REAGENT_TABLE_CLASS: &str =
    "w-full table-fixed border-collapse border-l border-r border-frame bg-surface";
pub const REAGENT_TH_CENTER_CLASS: &str =
    "px-1 py-1.5 text-center text-xs font-semibold border-t border-r border-b border-frame";
pub const REAGENT_TH_LEFT_CLASS: &str =
    "px-2 py-1.5 text-left text-xs font-semibold border-t border-r border-b border-frame";
pub const REAGENT_TH_RIGHT_CLASS: &str =
    "px-2 py-1.5 text-right text-xs font-semibold border-t border-r border-b border-frame";
pub const REAGENT_TH_UNIT_RIGHT_CLASS: &str =
    "px-2 py-1.5 text-right text-xs font-semibold border-t border-r border-b border-frame cursor-pointer hover:bg-muted/30 transition-colors select-none";
pub const REAGENT_TH_UNIT_LAST_CLASS: &str =
    "px-2 py-1.5 text-right text-xs font-semibold border-t border-b border-frame cursor-pointer hover:bg-muted/30 transition-colors select-none";
pub const REAGENT_CELL_RIGHT_CLASS: &str = "px-1 py-0.5 text-right border-r border-b border-frame";
pub const REAGENT_CELL_LEFT_CLASS: &str = "px-1 py-0.5 text-left border-r border-b border-frame";
pub const REAGENT_CELL_CENTER_CLASS: &str =
    "px-1 py-0.5 text-center border-r border-b border-frame";
pub const REAGENT_CELL_LAST_CLASS: &str = "px-1 py-0.5 text-right border-b border-frame";
pub const REAGENT_INPUT_RIGHT_CLASS: &str =
    "focus-custom w-full bg-transparent text-xs font-mono font-medium px-2 py-1 border border-transparent rounded cursor-text hover:bg-hover/30 focus:placeholder-transparent transition-colors text-right";
pub const REAGENT_INPUT_LEFT_CLASS: &str =
    "focus-custom w-full bg-transparent text-xs font-mono font-medium px-2 py-1 border border-transparent rounded cursor-text hover:bg-hover/30 focus:placeholder-transparent transition-colors text-left";
pub const REAGENT_CHECKBOX_CLASS: &str =
    "w-3.5 h-3.5 cursor-pointer rounded transition-opacity disabled:cursor-not-allowed disabled:opacity-30";
pub const CONDITIONS_TABLE_CLASS: &str = "table-fixed border border-frame bg-surface";
pub const COMPOUND_SOURCE_INPUT_CLASS: &str =
    "focus-custom w-full h-7 text-xs px-2 py-1 rounded-[3px] border border-default bg-surface focus:border-[var(--accent-primary)] transition-colors";
pub const REAGENT_HOVER_DELETE_BTN_CLASS: &str =
    "fixed z-[9999] w-6 h-6 flex items-center justify-center rounded bg-error text-white shadow-lg hover:bg-error/80 transition-colors cursor-pointer";

/// Format monoisotopic exact mass to 2 decimal places matching TS `CompoundViewer.tsx`.
#[must_use]
pub fn format_exact_mass_2dp(val: f64) -> String {
    if val.is_finite() {
        format!("{val:.2}")
    } else {
        "—".to_owned()
    }
}

/// Format solvent name with atmospheric boiling point suffix matching TS `CanvasReagentTable.tsx`.
#[must_use]
pub fn format_solvent_with_bp(solvent: &str, bp_c: Option<i32>) -> String {
    let trimmed = solvent.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains("(bp=") {
        return trimmed.to_owned();
    }
    match bp_c {
        Some(bp) => format!("{trimmed} (bp={bp}°C)"),
        None => trimmed.to_owned(),
    }
}

#[cfg(target_arch = "wasm32")]
pub mod web {
    use wasm_bindgen::JsCast;
    use web_sys::{Document, Element, HtmlButtonElement, HtmlElement, HtmlInputElement};

    use super::{
        sidebar_nav_link_classes, spinner_classes, SpinnerSize, ERROR_BANNER_CLASS,
        ERROR_TEXT_CLASS, FRAME_BORDER_STYLE, SETTINGS_CARD_CLASS, SETTINGS_INFO_ROW_CLASS,
        SETTINGS_SECTION_HEADER_CLASS, TOP_ACTION_LINK_CLASS,
    };
    use crate::dom::web::append_el;
    use crate::dom::{ViewError, ViewResult};
    use crate::ui::icons::render_svg_icon_class;

    pub fn set_display(el: &Element, visible: bool, display_mode: &str) {
        if let Ok(html) = el.clone().dyn_into::<HtmlElement>() {
            let _ = html
                .style()
                .set_property("display", if visible { display_mode } else { "none" });
        }
    }

    pub fn append_button(
        doc: &Document,
        parent: &Element,
        btn_type: &str,
        class_name: &str,
        style: Option<&str>,
        test_id: Option<&str>,
    ) -> ViewResult<HtmlButtonElement> {
        let el = append_el(doc, parent, "button", class_name, None)?;
        let btn: HtmlButtonElement = el
            .dyn_into()
            .map_err(|_| ViewError::new("Failed HtmlButtonElement cast"))?;
        btn.set_type(btn_type);
        if let Some(st) = style {
            btn.set_attribute("style", st)?;
        }
        if let Some(tid) = test_id {
            btn.set_attribute("data-testid", tid)?;
        }
        Ok(btn)
    }

    pub fn append_input(
        doc: &Document,
        parent: &Element,
        input_type: &str,
        class_name: &str,
        placeholder: &str,
        style: Option<&str>,
        test_id: Option<&str>,
    ) -> ViewResult<HtmlInputElement> {
        let el = append_el(doc, parent, "input", class_name, None)?;
        let input: HtmlInputElement = el
            .dyn_into()
            .map_err(|_| ViewError::new("Failed HtmlInputElement cast"))?;
        input.set_type(input_type);
        if !placeholder.is_empty() {
            input.set_placeholder(placeholder);
        }
        if let Some(st) = style {
            input.set_attribute("style", st)?;
        }
        if let Some(tid) = test_id {
            input.set_attribute("data-testid", tid)?;
        }
        Ok(input)
    }

    /// Framed card (`rounded-xl`, `bg-surface`, `1px solid var(--frame-border)`).
    pub fn append_framed_card(
        doc: &Document,
        parent: &Element,
        extra_class: &str,
        test_id: Option<&str>,
    ) -> ViewResult<Element> {
        let trimmed = extra_class.trim();
        let cls = if trimmed.is_empty() {
            "w-full bg-surface overflow-hidden rounded-xl p-6".to_owned()
        } else {
            format!("w-full bg-surface overflow-hidden rounded-xl p-6 {trimmed}")
        };
        let card = append_el(doc, parent, "div", &cls, None)?;
        card.set_attribute("style", FRAME_BORDER_STYLE)?;
        if let Some(tid) = test_id {
            card.set_attribute("data-testid", tid)?;
        }
        Ok(card)
    }

    /// Left-aligned muted action link placed above cards (e.g., `Launch SnapDraw`, `Sign Out`).
    pub fn append_top_action_link(
        doc: &Document,
        parent: &Element,
        icon_svg: &str,
        icon_size: u32,
        label: &str,
        extra_class: &str,
        test_id: Option<&str>,
    ) -> ViewResult<HtmlButtonElement> {
        let trimmed = extra_class.trim();
        let cls = if trimmed.is_empty() {
            TOP_ACTION_LINK_CLASS.to_owned()
        } else {
            format!("{TOP_ACTION_LINK_CLASS} {trimmed}")
        };
        let btn = append_button(doc, parent, "button", &cls, None, test_id)?;
        let icon_cls = format!("w-{} h-{}", icon_size / 4, icon_size / 4);
        btn.set_inner_html(&format!(
            r#"{}{label}"#,
            render_svg_icon_class(icon_svg, icon_size, &icon_cls)
        ));
        Ok(btn)
    }

    /// Alert banner (`role="alert"`) returning `(banner, text_el)`.
    pub fn append_error_banner(
        doc: &Document,
        parent: &Element,
        test_id: Option<&str>,
    ) -> ViewResult<(Element, Element)> {
        let banner = append_el(doc, parent, "div", ERROR_BANNER_CLASS, None)?;
        banner.set_attribute("role", "alert")?;
        if let Some(tid) = test_id {
            banner.set_attribute("data-testid", tid)?;
        }
        let text = append_el(doc, &banner, "p", ERROR_TEXT_CLASS, None)?;
        set_display(&banner, false, "block");
        Ok((banner, text))
    }

    /// Horizontal divider with centered label (`or`) on `bg-surface`.
    pub fn append_or_divider(doc: &Document, parent: &Element, label: &str) -> ViewResult<Element> {
        let divider = append_el(doc, parent, "div", "relative my-3", None)?;
        let line_wrap = append_el(
            doc,
            &divider,
            "div",
            "absolute inset-0 flex items-center",
            None,
        )?;
        append_el(
            doc,
            &line_wrap,
            "div",
            "w-full border-t border-border",
            None,
        )?;
        let txt_wrap = append_el(
            doc,
            &divider,
            "div",
            "relative flex justify-center text-xs",
            None,
        )?;
        append_el(
            doc,
            &txt_wrap,
            "span",
            "px-2 bg-surface text-muted-foreground",
            Some(label),
        )?;
        Ok(divider)
    }

    /// Modal backdrop + centered dialog panel (`max-w-md rounded-lg border-frame shadow-xl`).
    pub fn append_modal_shell(
        doc: &Document,
        parent: &Element,
        test_id: Option<&str>,
    ) -> ViewResult<(Element, Element)> {
        let backdrop = append_el(
            doc,
            parent,
            "div",
            "fixed inset-0 z-50 flex items-center justify-center bg-black/50",
            None,
        )?;
        backdrop.set_attribute("role", "dialog")?;
        backdrop.set_attribute("aria-modal", "true")?;
        if let Some(tid) = test_id {
            backdrop.set_attribute("data-testid", tid)?;
        }
        let dialog = append_el(
            doc,
            &backdrop,
            "div",
            "bg-surface border border-frame rounded-lg p-6 w-full max-w-md mx-4 shadow-xl",
            None,
        )?;
        set_display(&backdrop, false, "flex");
        Ok((backdrop, dialog))
    }

    /// Pill container matching TS `NotebookManager` toolbar segmented groups.
    pub fn append_segmented_group(
        doc: &Document,
        parent: &Element,
        test_id: Option<&str>,
    ) -> ViewResult<Element> {
        let el = append_el(
            doc,
            parent,
            "div",
            "flex items-center bg-surface rounded-md border border-default p-0.5",
            None,
        )?;
        if let Some(tid) = test_id {
            el.set_attribute("data-testid", tid)?;
        }
        Ok(el)
    }

    /// Spinner indicator matching TS `Spinner`.
    pub fn append_spinner(
        doc: &Document,
        parent: &Element,
        size: SpinnerSize,
        extra_class: &str,
    ) -> ViewResult<Element> {
        let el = append_el(
            doc,
            parent,
            "div",
            &spinner_classes(size, extra_class),
            None,
        )?;
        el.set_attribute("role", "status")?;
        el.set_attribute("aria-label", "Loading")?;
        append_el(doc, &el, "span", "sr-only", Some("Loading..."))?;
        Ok(el)
    }

    /// Appends an uppercase section header matching TS `SectionHeader`.
    pub fn append_section_header(
        doc: &Document,
        parent: &Element,
        title: &str,
        extra_class: &str,
    ) -> ViewResult<Element> {
        let trimmed = extra_class.trim();
        let cls = if trimmed.is_empty() {
            SETTINGS_SECTION_HEADER_CLASS.to_owned()
        } else {
            format!("{SETTINGS_SECTION_HEADER_CLASS} {trimmed}")
        };
        append_el(doc, parent, "h2", &cls, Some(title))
    }

    /// Appends a rounded elevated card matching TS `SettingsCard`.
    pub fn append_settings_card(
        doc: &Document,
        parent: &Element,
        extra_class: &str,
    ) -> ViewResult<Element> {
        let trimmed = extra_class.trim();
        let cls = if trimmed.is_empty() {
            SETTINGS_CARD_CLASS.to_owned()
        } else {
            format!("{SETTINGS_CARD_CLASS} {trimmed}")
        };
        append_el(doc, parent, "div", &cls, None)
    }

    /// Appends a compact key-value row matching TS `InfoRow` and returns the value `<span>`.
    pub fn append_info_row(
        doc: &Document,
        parent: &Element,
        icon_svg: Option<&str>,
        label: &str,
        value_text: &str,
        value_class: &str,
        value_testid: Option<&str>,
    ) -> ViewResult<Element> {
        let row = append_el(doc, parent, "div", SETTINGS_INFO_ROW_CLASS, None)?;
        let left = append_el(doc, &row, "div", "flex items-center gap-2", None)?;
        if let Some(svg) = icon_svg {
            let icon_span = append_el(doc, &left, "span", "text-muted-foreground", None)?;
            icon_span.set_inner_html(&render_svg_icon_class(svg, 16, "w-4 h-4"));
        }
        append_el(
            doc,
            &left,
            "span",
            "text-[12px] text-muted-foreground",
            Some(label),
        )?;
        let trimmed_cls = value_class.trim();
        let val_el = if trimmed_cls.is_empty() {
            append_el(
                doc,
                &row,
                "span",
                "text-[12px] text-foreground",
                Some(value_text),
            )?
        } else {
            let outer = append_el(doc, &row, "span", "text-[12px] text-foreground", None)?;
            append_el(doc, &outer, "span", trimmed_cls, Some(value_text))?
        };
        if let Some(tid) = value_testid {
            val_el.set_attribute("data-testid", tid)?;
        }
        Ok(val_el)
    }

    /// Appends a `SettingsRow` container matching TS `settings-primitives.tsx` (`(row, title_el, desc_el)`).
    pub fn append_settings_row(
        doc: &Document,
        parent: &Element,
        icon_svg: Option<&str>,
        title: &str,
        description: Option<&str>,
    ) -> ViewResult<(Element, Element, Option<Element>)> {
        let row = append_el(
            doc,
            parent,
            "div",
            "flex items-center justify-between",
            None,
        )?;
        let left = append_el(doc, &row, "div", "flex items-center gap-2", None)?;
        if let Some(svg) = icon_svg {
            let icon_span = append_el(doc, &left, "span", "text-muted-foreground", None)?;
            icon_span.set_inner_html(&render_svg_icon_class(svg, 16, "w-4 h-4"));
        }
        let text_wrap = append_el(doc, &left, "div", "", None)?;
        let title_el = append_el(
            doc,
            &text_wrap,
            "span",
            "text-[14px] font-medium text-foreground",
            Some(title),
        )?;
        let desc_el = match description {
            Some(desc) => Some(append_el(
                doc,
                &text_wrap,
                "p",
                "text-[12px] text-muted-foreground",
                Some(desc),
            )?),
            None => None,
        };
        Ok((row, title_el, desc_el))
    }

    /// Appends a sidebar navigation link matching TS `Dashboard.tsx` `NavLink`, returning `(button, badge_span)`.
    pub fn append_sidebar_nav_link(
        doc: &Document,
        parent: &Element,
        label: &str,
        active: bool,
        testid: Option<&str>,
    ) -> ViewResult<(HtmlButtonElement, Element)> {
        let btn = append_button(
            doc,
            parent,
            "button",
            sidebar_nav_link_classes(active),
            None,
            testid,
        )?;
        append_el(doc, btn.as_ref(), "span", "", Some(label))?;
        let badge = append_el(
            doc,
            btn.as_ref(),
            "span",
            "ml-2 px-1.5 py-0.5 text-xs font-medium rounded-full bg-accent text-white min-w-[20px] text-center",
            None,
        )?;
        set_display(&badge, false, "inline-block");
        Ok((btn, badge))
    }

    /// Builds TS `0.33.1` `Switch` (`<label><span class="relative"><input class="sr-only peer"><span track><span handle></span></label>`).
    pub fn build_switch(
        doc: &Document,
        id: Option<&str>,
        test_id: Option<&str>,
        aria_label: &str,
        checked: bool,
    ) -> ViewResult<(Element, HtmlInputElement)> {
        let lbl = doc.create_element("label")?;
        lbl.set_class_name(super::SWITCH_LABEL_CLASS);
        let rel = append_el(doc, &lbl, "span", "relative inline-block", None)?;
        let inp: HtmlInputElement = append_el(doc, &rel, "input", super::SWITCH_INPUT_CLASS, None)?
            .dyn_into()
            .map_err(|_| ViewError::new("Failed HtmlInputElement cast"))?;
        inp.set_type("checkbox");
        inp.set_checked(checked);
        if let Some(id_val) = id {
            if !id_val.is_empty() {
                inp.set_id(id_val);
            }
        }
        if let Some(tid) = test_id {
            if !tid.is_empty() {
                inp.set_attribute("data-testid", tid)?;
            }
        }
        if !aria_label.is_empty() {
            inp.set_attribute("aria-label", aria_label)?;
        }
        append_el(doc, &rel, "span", super::SWITCH_TRACK_CLASS, None)?;
        append_el(doc, &rel, "span", super::SWITCH_HANDLE_CLASS, None)?;
        Ok((lbl, inp))
    }

    /// Builds TS `0.33.1` `SegmentControl` (`flex rounded-[3px] shadow-sm overflow-hidden`)
    /// returning `(container, buttons)`.
    pub fn append_segment_control(
        doc: &Document,
        parent: &Element,
        options: &[(&str, &str)],
        active_idx: usize,
        extra_class: &str,
    ) -> ViewResult<(Element, Vec<HtmlButtonElement>)> {
        let trimmed = extra_class.trim();
        let cls = if trimmed.is_empty() {
            super::SEGMENT_CONTROL_CLASS.to_owned()
        } else {
            format!("{} {trimmed}", super::SEGMENT_CONTROL_CLASS)
        };
        let wrap = append_el(doc, parent, "div", &cls, None)?;
        wrap.set_attribute("style", FRAME_BORDER_STYLE)?;
        let mut buttons = Vec::with_capacity(options.len());
        let last = options.len().saturating_sub(1);
        for (i, (test_id, label)) in options.iter().enumerate() {
            let tid = if test_id.is_empty() {
                None
            } else {
                Some(*test_id)
            };
            let btn = append_button(
                doc,
                &wrap,
                "button",
                &super::segment_control_btn_classes(i == active_idx, i == last, false),
                None,
                tid,
            )?;
            btn.set_text_content(Some(label));
            buttons.push(btn);
        }
        Ok((wrap, buttons))
    }
}

// Menu 4D: ProtocolEditorV2, DatePicker, PrivacyInfoPopover & DiffViewer primitives

pub const PROTOCOL_CARD_CLASS: &str = "w-full flex flex-col overflow-hidden rounded-xl bg-surface";
pub const PROTOCOL_HEADER_CLASS: &str = "flex items-center justify-between px-3 py-2 bg-elevated";
pub const PROTOCOL_TITLE_CONTAINER_CLASS: &str = "flex-1 flex items-center bg-surface rounded-[3px] border border-default focus-within:border-[var(--accent-primary)] transition-colors";
pub const PROTOCOL_TITLE_INPUT_CLASS: &str = "focus-custom flex-1 bg-transparent text-sm font-semibold text-foreground placeholder:text-muted-foreground placeholder:italic px-2 py-1";
pub const PROTOCOL_DATE_TRIGGER_CLASS: &str = "text-sm text-foreground cursor-pointer hover:text-accent transition-colors bg-transparent border-none px-2 text-muted-foreground disabled:opacity-50 disabled:cursor-not-allowed";

#[must_use]
pub const fn protocol_mode_btn_classes(active: bool) -> &'static str {
    if active {
        "w-8 h-8 flex items-center justify-center rounded-[3px] relative cursor-pointer transition-all bg-accent-muted text-accent-on-soft shadow-sm"
    } else {
        "w-8 h-8 flex items-center justify-center rounded-[3px] relative cursor-pointer transition-all bg-transparent hover:bg-[var(--hover)] active:bg-[var(--active)] text-foreground"
    }
}

#[must_use]
pub const fn protocol_mode_btn_classes_state(active: bool, disabled: bool) -> &'static str {
    if disabled {
        "w-8 h-8 flex items-center justify-center rounded-[3px] relative cursor-not-allowed transition-all bg-transparent opacity-45 text-muted-foreground"
    } else {
        protocol_mode_btn_classes(active)
    }
}

pub const PROTOCOL_SUBTOOLBAR_CLASS: &str =
    "px-3 py-2 border-b border-default bg-muted/20 flex items-center justify-between gap-3";
pub const PROTOCOL_SECTION_BTN_CLASS: &str = "text-xs px-2 py-0.5 rounded-[3px] hover:bg-[var(--hover)] active:bg-[var(--active)] cursor-pointer transition-colors text-muted-foreground";
pub const PROTOCOL_ADD_REAGENT_BTN_CLASS: &str = "flex items-center gap-1 text-xs px-2 py-0.5 rounded-[3px] hover:bg-[var(--hover)] active:bg-[var(--active)] cursor-pointer transition-colors text-muted-foreground disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-transparent";
pub const PROTOCOL_EDITOR_BOX_CLASS: &str = "flex-1 flex flex-col m-3 rounded-[3px] bg-surface border border-default focus-within:border-[var(--accent-primary)] transition-colors relative";
pub const PROTOCOL_COPY_BTN_CLASS: &str = "absolute top-2 right-2 z-10 flex items-center gap-1.5 text-xs px-2 py-1 rounded-[3px] hover:bg-[var(--hover)] active:bg-[var(--active)] cursor-pointer transition-colors border border-default bg-surface";

pub const SIGN_HEADER_BAR_CLASS: &str =
    "px-3 py-3 border-b border-default bg-muted/20 flex items-center gap-3";
pub const SIGN_PRIMARY_BTN_CLASS: &str = "px-4 py-2 text-sm font-medium font-sans bg-accent text-on-accent shadow-sm flex items-center gap-2 cursor-pointer hover:bg-accent/90 disabled:opacity-50 disabled:cursor-not-allowed transition-colors";
pub const PRIVACY_INFO_TRIGGER_CLASS: &str = "w-5 h-5 flex items-center justify-center rounded-full bg-muted/50 hover:bg-muted text-muted-foreground hover:text-foreground transition-colors cursor-pointer";
pub const SIGN_METADATA_CARD_CLASS: &str =
    "flex flex-col gap-2 text-xs px-3 py-2 bg-muted/30 rounded-[3px] border border-default";

#[must_use]
pub fn sign_outcome_btn_classes(outcome: &str) -> &'static str {
    match outcome.trim().to_ascii_lowercase().as_str() {
        "voided" => "px-3 py-1 text-xs font-medium rounded-[3px] border transition-colors cursor-pointer bg-amber-500/20 border-amber-500/50 text-amber-400 hover:bg-amber-500/30",
        "unsuccessful" => "px-3 py-1 text-xs font-medium rounded-[3px] border transition-colors cursor-pointer bg-red-500/20 border-red-500/50 text-red-400 hover:bg-red-500/30",
        _ => "px-3 py-1 text-xs font-medium rounded-[3px] border transition-colors cursor-pointer bg-green-500/20 border-green-500/50 text-green-400 hover:bg-green-500/30",
    }
}

#[must_use]
pub fn sign_outcome_label(outcome: &str) -> &'static str {
    match outcome.trim().to_ascii_lowercase().as_str() {
        "voided" => "\u{2298} Voided",
        "unsuccessful" => "\u{2717} Unsuccessful",
        _ => "\u{2713} Successful",
    }
}

pub const DIFF_VIEWER_CARD_CLASS: &str = "border border-default rounded-md overflow-hidden";
pub const DIFF_VIEWER_HEADER_CLASS: &str =
    "flex items-center justify-between px-3 py-2 bg-elevated border-b border-default";
pub const DIFF_VERSIONS_BTN_ENABLED_CLASS: &str = "text-xs flex items-center gap-1 px-2 py-1 rounded-[3px] transition-colors border border-default text-muted-foreground hover:bg-[var(--hover)] active:bg-[var(--active)] cursor-pointer";
pub const DIFF_VERSIONS_BTN_DISABLED_CLASS: &str = "text-xs flex items-center gap-1 px-2 py-1 rounded-[3px] transition-colors border border-default text-muted-foreground/50 cursor-not-allowed opacity-50";
pub const DIFF_COPY_BTN_CLASS: &str = "text-xs text-muted-foreground hover:bg-[var(--hover)] active:bg-[var(--active)] flex items-center gap-1 px-2 py-1 rounded-[3px] cursor-pointer transition-colors border border-default bg-surface";

#[must_use]
pub fn format_protocol_date_display(iso_date: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let trimmed = iso_date.trim();
    let date_part = trimmed.split('T').next().unwrap_or(trimmed);
    let mut parts = date_part.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: usize = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(format!("{} {}, {}", MONTHS[month - 1], day, year))
}

#[must_use]
pub fn format_sign_page_button_label(notebook_name: &str, page_number: u16, busy: bool) -> String {
    if busy {
        "Signing...".to_owned()
    } else {
        let trimmed = notebook_name.trim();
        let prefix = if trimmed.is_empty() { "Page" } else { trimmed };
        format!("Sign {prefix}-{:03}", page_number.max(1))
    }
}

/// Computes removed/added counts matching `diff::diffLines` + TS `DiffViewer.tsx:99-102`
/// (`(c.value.match(/\n/g)?.length || 1)` per changed hunk).
#[must_use]
pub fn count_ts_diff_badge_lines(kinds: &[&str]) -> (usize, usize) {
    let mut removed = 0usize;
    let mut added = 0usize;
    let total = kinds.len();
    let mut i = 0usize;
    while i < total {
        let kind = kinds[i];
        if kind != "removed" && kind != "added" {
            i += 1;
            continue;
        }
        let start = i;
        while i < total && kinds[i] == kind {
            i += 1;
        }
        let len = i - start;
        let at_eof = i == total;
        let newlines = if at_eof {
            len.saturating_sub(1).max(1)
        } else {
            len
        };
        if kind == "removed" {
            removed += newlines;
        } else {
            added += newlines;
        }
    }
    (removed, added)
}

#[must_use]
pub fn insert_into_protocol_section_v2(
    content: &str,
    section_name: &str,
    text_to_add: &str,
) -> String {
    const SECTION_ORDER: [&str; 4] = ["Setup", "Reaction", "Workup", "Purification"];

    fn find_header_pos(haystack: &str, name: &str) -> Option<(usize, usize)> {
        let lower_hay = haystack.to_ascii_lowercase();
        let needle = format!("**{}**", name.to_ascii_lowercase());
        let start = lower_hay.find(&needle)?;
        let header_end = haystack[start..]
            .find('\n')
            .map_or(haystack.len(), |off| start + off + 1);
        Some((start, header_end))
    }

    if let Some((_, header_end)) = find_header_pos(content, section_name) {
        let mut content_end = content.len();
        for name in SECTION_ORDER {
            if name.eq_ignore_ascii_case(section_name) {
                continue;
            }
            let tail = &content[header_end..];
            let lower_tail = tail.to_ascii_lowercase();
            let next_needle = format!("\n**{}**", name.to_ascii_lowercase());
            if let Some(off) = lower_tail.find(&next_needle) {
                let candidate = header_end + off;
                if candidate < content_end {
                    content_end = candidate;
                }
            }
        }
        let sec_body = &content[header_end..content_end];
        let mut last_num = 0usize;
        for line in sec_body.lines() {
            if let Some((num_str, _)) = line.split_once(". ") {
                if let Ok(n) = num_str.parse::<usize>() {
                    last_num = last_num.max(n);
                }
            }
        }
        let next_num = last_num + 1;
        let item = if text_to_add.trim().is_empty() {
            format!("{next_num}. ")
        } else {
            format!("{next_num}. {}", text_to_add.trim())
        };
        let needs_newline = !sec_body.is_empty() && !sec_body.ends_with('\n');
        let prefix = if needs_newline { "\n" } else { "" };
        let after = content[content_end..].trim_start_matches('\n');
        let blank_after = if after.trim().is_empty() { "" } else { "\n" };
        format!(
            "{}{prefix}{item}\n{blank_after}{after}",
            &content[..content_end]
        )
    } else {
        let target_idx = SECTION_ORDER
            .iter()
            .position(|s| s.eq_ignore_ascii_case(section_name));
        let mut insert_point = content.len();
        if let Some(t_idx) = target_idx {
            for later in &SECTION_ORDER[t_idx + 1..] {
                if let Some((pos, _)) = find_header_pos(content, later) {
                    if pos < insert_point {
                        insert_point = pos;
                    }
                }
            }
        }
        let before = &content[..insert_point];
        let after = content[insert_point..].trim_start_matches('\n');
        let item = if text_to_add.trim().is_empty() {
            "1. ".to_owned()
        } else {
            format!("1. {}", text_to_add.trim())
        };
        let block = format!("**{section_name}**\n{item}");
        let suffix = if after.trim().is_empty() {
            "\n"
        } else {
            "\n\n"
        };
        if before.is_empty() {
            format!("{block}{suffix}{after}")
        } else {
            let trimmed_before = before.trim_end_matches('\n');
            format!("{trimmed_before}\n\n{block}{suffix}{after}")
        }
    }
}

// Menu 5A: AppInfoDropdown, Legal pages (/privacy, /terms, /licenses), and RecoverAccount primitives

pub const APP_INFO_DROPDOWN_CLASS: &str =
    "app-info-dropdown absolute right-0 w-64 p-4 bg-elevated rounded-lg shadow-md z-[9999] animate-fade-in";
pub const APP_INFO_ACTION_ITEM_CLASS: &str =
    "flex items-center gap-2 px-2 py-1.5 text-xs text-foreground hover:bg-[var(--hover)] active:bg-[var(--active)] rounded-[3px] transition-colors cursor-pointer";
pub const APP_INFO_LEGAL_ITEM_CLASS: &str =
    "flex items-center gap-2 px-2 py-1 text-[11px] text-muted-foreground hover:text-foreground hover:bg-[var(--hover)] rounded-[3px] transition-colors cursor-pointer";
pub const LEGAL_PAGE_CARD_CLASS: &str = "p-5 bg-surface rounded-lg";
pub const LEGAL_ICON_BADGE_CLASS: &str =
    "w-10 h-10 rounded-lg bg-accent/10 flex items-center justify-center flex-shrink-0";
pub const RECOVERY_PHRASE_GRID_CLASS: &str = "grid grid-cols-3 gap-2";
pub const RECOVERY_SUCCESS_BANNER_CLASS: &str =
    "mb-4 p-3 bg-green-50 dark:bg-green-900/20 border border-green-200 dark:border-green-800 rounded-md flex items-center gap-2";

// Menu 5B: Vertex context label autocomplete & Guided Tour primitives

pub const CONTEXT_LABEL_INPUT_CLASS: &str = "focus-custom w-full px-2 py-1.5 text-[12px] bg-surface rounded-sm border-0 text-foreground placeholder-foreground-muted focus:shadow-[inset_0_0_0_2px_var(--accent-primary)]";
pub const CONTEXT_AUTOCOMPLETE_MENU_CLASS: &str =
    "absolute left-1 right-1 mt-1 max-h-32 overflow-y-auto rounded-sm shadow-lg z-10";

#[must_use]
pub const fn context_autocomplete_row_classes(focused: bool) -> &'static str {
    if focused {
        "px-2 py-1.5 cursor-pointer text-[11px] flex justify-between transition-all border-l-2 hover:bg-[var(--hover)] hover:border-l-accent border-b border-[var(--frame-border)] last:border-b-0 bg-accent/20 border-l-accent text-foreground"
    } else {
        "px-2 py-1.5 cursor-pointer text-[11px] flex justify-between transition-all border-l-2 hover:bg-[var(--hover)] hover:border-l-accent border-b border-[var(--frame-border)] last:border-b-0 text-foreground border-transparent"
    }
}

pub const TOUR_TOOLTIP_CLASS: &str =
    "absolute bg-surface border border-frame-border rounded-lg shadow-xl";
pub const TOUR_SPOTLIGHT_RING_CLASS: &str =
    "absolute rounded-lg ring-2 ring-primary ring-offset-2 ring-offset-transparent";
pub const TOUR_KBD_CLASS: &str =
    "px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono";

// Menu 5C: AlertDialog, Tabs, DataTable, AuditDashboard, and StructureSearchPopover primitives

pub const ALERT_DIALOG_OVERLAY_CLASS: &str =
    "fixed inset-0 z-50 bg-background/80 backdrop-blur-sm animate-in fade-in-0";
pub const ALERT_DIALOG_WRAPPER_CLASS: &str =
    "fixed inset-0 z-50 flex items-center justify-center p-4";
pub const ALERT_DIALOG_CONTENT_CLASS: &str =
    "relative max-w-lg w-full max-h-[90vh] overflow-auto rounded-xl bg-background p-6 shadow-lg animate-in fade-in-0 zoom-in-95";
pub const ALERT_DIALOG_HEADER_CLASS: &str = "flex flex-col space-y-2 text-center sm:text-left";
pub const ALERT_DIALOG_FOOTER_CLASS: &str =
    "flex flex-col-reverse sm:flex-row sm:justify-end sm:space-x-2";

pub const TABS_LIST_CLASS: &str =
    "inline-flex h-10 items-center justify-center rounded-[3px] bg-surface border border-default p-1 text-foreground";

#[must_use]
pub const fn tabs_trigger_classes(active: bool) -> &'static str {
    if active {
        "inline-flex items-center justify-center whitespace-nowrap rounded-[3px] px-3 py-1.5 text-sm font-normal cursor-pointer transition-[background-color,box-shadow,color,border-color] duration-200 ease-in-out focus:outline-none disabled:pointer-events-none disabled:opacity-50 border bg-surface text-foreground border-default hover:hover-bg hover:border-default active:active-bg active:border-default shadow-sm"
    } else {
        "inline-flex items-center justify-center whitespace-nowrap rounded-[3px] px-3 py-1.5 text-sm font-normal cursor-pointer transition-[background-color,box-shadow,color,border-color] duration-200 ease-in-out focus:outline-none disabled:pointer-events-none disabled:opacity-50 bg-transparent text-foreground border border-transparent hover:hover-bg active:active-bg active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)]"
    }
}

pub const AUDIT_SEGMENT_WRAP_CLASS: &str =
    "flex gap-1 p-1 bg-elevated rounded-[3px] border border-default w-fit mb-6";

#[must_use]
pub const fn audit_segment_btn_classes(active: bool) -> &'static str {
    if active {
        "px-4 py-2 text-sm font-medium rounded-[3px] cursor-pointer transition-[background-color,box-shadow,color] duration-200 focus:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-1 bg-surface shadow-sm text-foreground border border-default"
    } else {
        "px-4 py-2 text-sm font-medium rounded-[3px] cursor-pointer transition-[background-color,box-shadow,color] duration-200 focus:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-1 text-muted-foreground hover:text-foreground hover:bg-surface/50"
    }
}

pub const DATA_TABLE_CLASS: &str =
    "w-full border-collapse text-sm border border-default bg-surface";
pub const DATA_TABLE_THEAD_CLASS: &str = "bg-elevated [&_tr]:border-b [&_tr]:border-default";
pub const DATA_TABLE_ROW_CLASS: &str =
    "border-b border-default transition-all duration-100 ease-in-out hover:bg-[var(--hover)] active:bg-[var(--active)]";
pub const DATA_TABLE_TH_CLASS: &str =
    "h-10 px-3 text-left align-middle font-semibold text-foreground border-r border-default last:border-r-0";
pub const DATA_TABLE_TD_CLASS: &str =
    "px-3 py-2 align-middle border-r border-default last:border-r-0 text-foreground";

pub const STRUCTURE_SEARCH_POPOVER_CLASS: &str =
    "fixed z-50 bg-surface border border-default rounded-lg shadow-xl overflow-hidden flex flex-col";
