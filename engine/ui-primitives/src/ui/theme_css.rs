//! SnapChem 0.33.1 1:1 macOS/Blueprint UI stylesheet fragment.
//!
//! Uses exclusively CSS theme variables so Light, Dark, Mocha, and Nord themes adapt
//! seamlessly with zero hardcoded black or white color literals.

pub const SNAPCHEM_UI_CSS: &str = r#"
/* 0.33.1 Tactile Blueprint / macOS Component Overrides */
.sc-breadcrumbs-right {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}
.sc-sidebar-card {
  width: 100%;
  max-width: 48rem;
  height: fit-content;
  max-height: 100%;
  display: grid;
  grid-template-columns: 150px 1fr;
  border-radius: 0.75rem;
  border: 1px solid var(--frame-border);
  background-color: var(--surface);
  overflow: hidden;
}
.sc-protocol-procedure-wrap {
  position: relative;
  display: flex;
  flex-direction: column;
}
.sc-protocol-autocomplete {
  position: absolute;
  top: calc(100% + 4px);
  left: 0;
  right: 0;
  z-index: 60;
  max-height: 220px;
  overflow-y: auto;
  padding: 4px;
  border-radius: 5px;
  border: 1px solid var(--frame-border);
  background-color: var(--elevated, var(--surface));
  box-shadow: var(--shadow-lg, 0 12px 28px color-mix(in srgb, var(--foreground) 18%, transparent));
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.sc-protocol-autocomplete-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 5px 8px;
  border: 1px solid transparent;
  border-radius: 3px;
  background: transparent;
  color: var(--text-primary, var(--foreground));
  font: inherit;
  font-size: 12.5px;
  text-align: left;
  cursor: pointer;
}
.sc-protocol-autocomplete-item:hover:not(:disabled),
.sc-protocol-autocomplete-item:focus-visible {
  background-color: var(--hover, var(--surface));
  border-color: var(--frame-border);
  outline: none;
}
.sc-protocol-autocomplete-badge {
  display: inline-flex;
  align-items: center;
  padding: 1px 6px;
  border-radius: 3px;
  background-color: var(--accent-primary-soft);
  color: var(--accent-on-soft, var(--accent-primary));
  font-size: 10.5px;
  font-weight: 600;
  text-transform: uppercase;
  flex-shrink: 0;
}
.markdown-protocol-editor {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 150px;
  position: relative;
}
.markdown-editor-textarea {
  width: 100%;
  min-height: 150px;
  padding: 12px;
  resize: none;
  background: transparent;
  border: none;
  outline: none;
  font-family: 'Inter', var(--font-family-sans), system-ui, sans-serif;
  font-size: 14px;
  line-height: 1.6;
  color: var(--foreground);
  white-space: pre-wrap;
  word-wrap: break-word;
  tab-size: 2;
  overflow: hidden;
}
.markdown-editor-textarea::placeholder {
  color: var(--foreground-muted);
  font-style: italic;
}
.markdown-editor-preview {
  width: 100%;
  min-height: 150px;
  padding: 12px;
  cursor: text;
  font-family: 'Inter', var(--font-family-sans), system-ui, sans-serif;
  font-size: 14px;
  line-height: 1.6;
  color: var(--foreground);
  overflow: visible;
}
.markdown-editor-preview h1,
.markdown-editor-preview h2,
.markdown-editor-preview h3,
.markdown-editor-preview h4 {
  margin: 16px 0 8px 0;
  font-weight: 600;
  color: var(--accent-primary);
}
.markdown-editor-preview h1 { font-size: 1.5em; }
.markdown-editor-preview h2 { font-size: 1.25em; border-bottom: 1px solid var(--border-default); padding-bottom: 4px; }
.markdown-editor-preview h3 { font-size: 1.1em; }
.markdown-editor-preview h4 { font-size: 1em; }
.markdown-editor-preview p {
  margin: 0;
}
.markdown-editor-preview ul {
  margin: 0;
  padding-left: 24px;
  list-style-type: disc;
}
.markdown-editor-preview ol {
  margin: 0;
  padding-left: 24px;
  list-style-type: decimal;
}
.markdown-editor-preview li {
  margin: 0;
  display: list-item;
}
.markdown-editor-preview strong {
  font-weight: 600;
}
.markdown-editor-preview em {
  font-style: italic;
}
.markdown-editor-preview code {
  padding: 2px 6px;
  background: var(--surface-elevated);
  border-radius: 4px;
  font-family: var(--font-family-mono), ui-monospace, monospace;
  font-size: 0.9em;
}
.markdown-editor-preview pre {
  margin: 8px 0;
  padding: 12px;
  background: var(--surface-elevated);
  border-radius: 6px;
  overflow-x: auto;
}
.markdown-editor-preview pre code {
  padding: 0;
  background: transparent;
}
.\!text-intent-danger,
.hover\:\!text-intent-danger:hover,
.active\:\!text-intent-danger:active {
  color: var(--accent-error) !important;
}
.\!border-intent-danger,
.hover\:\!border-intent-danger:hover,
.active\:\!border-intent-danger:active {
  border-color: var(--accent-error) !important;
}
.hover\:\!bg-danger-50:hover {
  background-color: color-mix(in srgb, var(--accent-error) 10%, transparent) !important;
}
.active\:\!bg-danger-100:active {
  background-color: color-mix(in srgb, var(--accent-error) 18%, transparent) !important;
}
"#;
