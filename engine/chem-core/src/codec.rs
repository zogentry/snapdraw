//! Composable chemical file-format codec registry (`ChemicalCodec`, `CodecRegistry`).
//!
//! Enables uniform registration, format detection, and encode/decode dispatch across
//! `snapchem-core`, `snapchem-drawer`, and external plugins without hardcoding format
//! switches inside host shells.

use crate::model::{scene_to_v3_json, v3_json_to_scene, CoreError, SceneSnapshot};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Supported chemical interchange and graphics formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChemicalFormat {
    SnapDrawV3,
    MolV2000,
    Sdf,
    Cdxml,
    Smiles,
    CxSmiles,
    Svg,
}

impl ChemicalFormat {
    /// Canonical string identifier (matches agent commands & JSON serialization).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::SnapDrawV3 => "snapdraw-v3",
            Self::MolV2000 => "mol-v2000",
            Self::Sdf => "sdf",
            Self::Cdxml => "cdxml",
            Self::Smiles => "smiles",
            Self::CxSmiles => "cxsmiles",
            Self::Svg => "svg",
        }
    }

    /// Primary file extension without a leading dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::SnapDrawV3 => "snapdraw",
            Self::MolV2000 => "mol",
            Self::Sdf => "sdf",
            Self::Cdxml => "cdxml",
            Self::Smiles => "smi",
            Self::CxSmiles => "cxsmiles",
            Self::Svg => "svg",
        }
    }

    /// Standard MIME type for file downloads and clipboard transfers.
    #[must_use]
    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::SnapDrawV3 => "application/json",
            Self::MolV2000 => "chemical/x-mdl-molfile",
            Self::Sdf => "chemical/x-mdl-sdfile",
            Self::Cdxml => "chemical/x-cdxml",
            Self::Smiles | Self::CxSmiles => "chemical/x-daylight-smiles",
            Self::Svg => "image/svg+xml",
        }
    }

    /// Parse a format string ID (case-insensitive, accepts common aliases).
    #[must_use]
    pub fn from_id(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "snapdraw-v3" | "snapdraw" | "v3" | "json" => Some(Self::SnapDrawV3),
            "mol-v2000" | "mol" | "v2000" => Some(Self::MolV2000),
            "sdf" | "sdfile" => Some(Self::Sdf),
            "cdxml" => Some(Self::Cdxml),
            "smiles" | "smi" => Some(Self::Smiles),
            "cxsmiles" => Some(Self::CxSmiles),
            "svg" => Some(Self::Svg),
            _ => None,
        }
    }

    /// Infer a format from a file path or filename extension.
    #[must_use]
    pub fn from_extension(filename_or_ext: &str) -> Option<Self> {
        let trimmed = filename_or_ext.trim();
        if trimmed.is_empty() {
            return None;
        }
        let ext = trimmed
            .rsplit_once('.')
            .map_or(trimmed, |(_, e)| e)
            .to_ascii_lowercase();
        match ext.as_str() {
            "snapdraw" | "json" => Some(Self::SnapDrawV3),
            "mol" => Some(Self::MolV2000),
            "sdf" | "sd" => Some(Self::Sdf),
            "cdxml" => Some(Self::Cdxml),
            "smi" | "smiles" => Some(Self::Smiles),
            "cxsmiles" | "cxsmi" => Some(Self::CxSmiles),
            "svg" => Some(Self::Svg),
            _ => None,
        }
    }
}

/// Capabilities declared by a registered [`ChemicalCodec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecCapabilities {
    pub can_decode: bool,
    pub can_encode: bool,
}

/// Self-describing metadata for one registered codec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecDescriptor {
    pub format: ChemicalFormat,
    pub label: String,
    pub extension: String,
    pub mime_type: String,
    pub capabilities: CodecCapabilities,
}

/// Format-neutral encoding parameters passed to [`ChemicalCodec::encode`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncodeOptions {
    pub only_molecule_id: Option<String>,
    pub include_theme_background: bool,
    pub background_hex: Option<String>,
    pub stroke_hex: Option<String>,
}

/// Composable chemical format codec contract.
pub trait ChemicalCodec: Send + Sync {
    fn descriptor(&self) -> CodecDescriptor;

    fn encode(
        &self,
        _scene: &SceneSnapshot,
        _options: &EncodeOptions,
    ) -> Result<String, CoreError> {
        Err(CoreError::InvalidInput(format!(
            "Encoding {} is not supported",
            self.descriptor().label
        )))
    }

    fn decode(&self, _input: &str) -> Result<SceneSnapshot, CoreError> {
        Err(CoreError::InvalidInput(format!(
            "Decoding {} is not supported",
            self.descriptor().label
        )))
    }
}

/// Built-in bidirectional codec for SnapDraw v3 (`"3.0.0"`) JSON scenes.
#[derive(Debug, Clone, Copy, Default)]
pub struct SnapDrawV3Codec;

impl ChemicalCodec for SnapDrawV3Codec {
    fn descriptor(&self) -> CodecDescriptor {
        CodecDescriptor {
            format: ChemicalFormat::SnapDrawV3,
            label: "SnapDraw v3 JSON".to_owned(),
            extension: ChemicalFormat::SnapDrawV3.extension().to_owned(),
            mime_type: ChemicalFormat::SnapDrawV3.mime_type().to_owned(),
            capabilities: CodecCapabilities {
                can_decode: true,
                can_encode: true,
            },
        }
    }

    fn encode(&self, scene: &SceneSnapshot, _options: &EncodeOptions) -> Result<String, CoreError> {
        scene_to_v3_json(scene)
    }

    fn decode(&self, input: &str) -> Result<SceneSnapshot, CoreError> {
        v3_json_to_scene(input)
    }
}

/// Registry mapping [`ChemicalFormat`] keys to pluggable [`ChemicalCodec`] handlers.
#[derive(Clone, Default)]
pub struct CodecRegistry {
    codecs: BTreeMap<ChemicalFormat, Arc<dyn ChemicalCodec>>,
}

impl std::fmt::Debug for CodecRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodecRegistry")
            .field("formats", &self.codecs.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl CodecRegistry {
    /// Empty codec registry with no built-in formats registered.
    #[must_use]
    pub fn new_empty() -> Self {
        Self {
            codecs: BTreeMap::new(),
        }
    }

    /// Registry pre-populated with [`SnapDrawV3Codec`].
    #[must_use]
    pub fn new_default() -> Self {
        let mut reg = Self::new_empty();
        reg.register(Arc::new(SnapDrawV3Codec));
        reg
    }

    /// Register or replace a codec handler by its [`CodecDescriptor::format`].
    pub fn register(&mut self, codec: Arc<dyn ChemicalCodec>) {
        let fmt = codec.descriptor().format;
        self.codecs.insert(fmt, codec);
    }

    /// Look up a registered codec for `format`.
    #[must_use]
    pub fn get(&self, format: ChemicalFormat) -> Option<&Arc<dyn ChemicalCodec>> {
        self.codecs.get(&format)
    }

    /// Ordered metadata for all registered codecs.
    #[must_use]
    pub fn descriptors(&self) -> Vec<CodecDescriptor> {
        self.codecs.values().map(|c| c.descriptor()).collect()
    }

    /// Encode `scene` using the registered codec for `format`.
    pub fn encode(
        &self,
        format: ChemicalFormat,
        scene: &SceneSnapshot,
        options: &EncodeOptions,
    ) -> Result<String, CoreError> {
        let codec = self.codecs.get(&format).ok_or_else(|| {
            CoreError::NotFound(format!("No codec registered for {}", format.id()))
        })?;
        codec.encode(scene, options)
    }

    /// Decode `input` into a [`SceneSnapshot`] using the registered codec for `format`.
    pub fn decode(&self, format: ChemicalFormat, input: &str) -> Result<SceneSnapshot, CoreError> {
        let codec = self.codecs.get(&format).ok_or_else(|| {
            CoreError::NotFound(format!("No codec registered for {}", format.id()))
        })?;
        codec.decode(input)
    }

    /// Detect the chemical format from an optional filename and/or file content.
    #[must_use]
    pub fn detect_format(filename: Option<&str>, content: &str) -> Option<ChemicalFormat> {
        if let Some(name) = filename {
            if let Some(fmt) = ChemicalFormat::from_extension(name) {
                return Some(fmt);
            }
        }
        let trimmed = content.trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.starts_with('{')
            && (trimmed.contains("\"version\"") || trimmed.contains("\"molecules\""))
        {
            return Some(ChemicalFormat::SnapDrawV3);
        }
        if trimmed.to_ascii_lowercase().contains("<cdxml") {
            return Some(ChemicalFormat::Cdxml);
        }
        if trimmed.starts_with("<svg") || trimmed.starts_with("<?xml") && trimmed.contains("<svg") {
            return Some(ChemicalFormat::Svg);
        }
        if content.contains("$$$$") {
            return Some(ChemicalFormat::Sdf);
        }
        if content.contains("V2000") || content.contains("V3000") || content.contains("M  END") {
            return Some(ChemicalFormat::MolV2000);
        }
        None
    }

    /// Detect the chemical format strictly from content, including single-line SMILES / CXSMILES fallback.
    #[must_use]
    pub fn detect_format_from_content(input: &str) -> Option<ChemicalFormat> {
        if let Some(fmt) = Self::detect_format(None, input) {
            return Some(fmt);
        }
        let trimmed = input.trim();
        if trimmed.is_empty()
            || trimmed.contains('\n')
            || trimmed.contains('\r')
            || trimmed.starts_with('{')
            || trimmed.starts_with('[')
            || trimmed.starts_with('<')
        {
            return None;
        }
        let first_tok = trimmed.split_whitespace().next().unwrap_or("");
        let rest = trimmed[first_tok.len()..].trim();
        let plausible_smiles = rest.is_empty() || (rest.starts_with('|') && rest.ends_with('|'));
        if plausible_smiles && crate::import::parse_smiles(trimmed).is_ok() {
            return Some(ChemicalFormat::Smiles);
        }
        None
    }

    /// Automatically detect format from an optional filename hint or content and decode using
    /// the registered codec for that format.
    pub fn decode_auto(
        &self,
        input: &str,
        filename_hint: Option<&str>,
    ) -> Result<(ChemicalFormat, SceneSnapshot), CoreError> {
        let format = Self::detect_format(filename_hint, input)
            .or_else(|| Self::detect_format_from_content(input))
            .ok_or_else(|| {
                CoreError::InvalidInput("Unable to detect chemical format from input".to_owned())
            })?;
        let scene = self.decode(format, input)?;
        Ok((format, scene))
    }
}
