use std::collections::BTreeMap;
use std::path::Path;

use crate::config::{Config, LoadedProject, load_project_sources};
use crate::diagnostics::Diagnostics;
use crate::ffi;
use crate::locale::{LocaleGraph, LocaleTag, TextDirection};
use crate::types::{EnumDef, ParamDef, ValidatedPattern};

/// Validated metadata for a single configured locale, produced by Clever (`i18n.compiler`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedLocale {
    pub tag: String,
    pub locale: LocaleTag,
    pub clever_variant: String,
    pub direction: TextDirection,
    pub cardinal_function: String,
    pub ordinal_function: String,
    pub fallback_chain_variants: Vec<String>,
}

/// Validated implementation of an entry for a specific locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedEntryImpl {
    pub source_locale: String,
    pub is_fallback: bool,
    pub pattern: ValidatedPattern,
}

/// A single validated message value (`"welcome"`) or message attribute (`"login-btn.label"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedEntry {
    pub ftl_key: String,
    pub message_id: String,
    pub attribute_id: Option<String>,
    pub clever_method_name: String,
    pub parameters: Vec<ParamDef>,
    pub uses_formatter: bool,
    pub implementations: BTreeMap<String, ValidatedEntryImpl>,
}

impl ValidatedEntry {
    pub fn is_all_static_text(&self) -> bool {
        self.parameters.is_empty()
            && !self.uses_formatter
            && self
                .implementations
                .values()
                .all(|implementation| matches!(implementation.pattern, ValidatedPattern::StaticText(_)))
    }

    pub fn param_by_name(&self, name: &str) -> Option<&ParamDef> {
        self.parameters.iter().find(|parameter| parameter.name == name)
    }
}

/// Complete, fully validated project IR + generated CleverLang source code produced by Clever.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedProject {
    pub config: Config,
    pub locale_graph: LocaleGraph,
    pub locales: Vec<ValidatedLocale>,
    pub default_locale_index: usize,
    pub enums: Vec<EnumDef>,
    pub entries: Vec<ValidatedEntry>,
    pub(crate) generated_code: String,
}

impl ValidatedProject {
    pub fn default_locale(&self) -> &ValidatedLocale {
        &self.locales[self.default_locale_index]
    }

    pub fn locale_by_tag(&self, tag: &str) -> Option<&ValidatedLocale> {
        self.locales.iter().find(|locale| locale.tag == tag)
    }
}

/// Number of locales, entries, and selector enums in a valid project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectSummary {
    pub locales: usize,
    pub entries: usize,
    pub enums: usize,
}

/// Runs the same validation as [`check_project`] but returns only the project's counts, which
/// skips code generation and the transfer of the validated IR.
pub fn check_project_summary(config_path: &Path) -> Result<ProjectSummary, Diagnostics> {
    let loaded = load_project_sources(config_path)?;
    check_loaded_project_summary(loaded)
}

/// Validates an already-loaded [`LoadedProject`] and returns only the project's counts.
pub fn check_loaded_project_summary(loaded: LoadedProject) -> Result<ProjectSummary, Diagnostics> {
    ffi::compile_summary(loaded, false).map(|(summary, _)| summary)
}

/// Loads `clever-i18n.toml` and all `.ftl` locale files from disk, then runs full validation
/// in Clever (`i18n.compiler.i18nCompileProject`).
pub fn check_project(config_path: &Path) -> Result<ValidatedProject, Diagnostics> {
    let loaded = load_project_sources(config_path)?;
    check_loaded_project(&loaded)
}

/// Runs full validation and deterministic CleverLang code generation in Clever on an
/// already-loaded [`LoadedProject`].
pub fn check_loaded_project(loaded: &LoadedProject) -> Result<ValidatedProject, Diagnostics> {
    ffi::compile_project(loaded)
}
