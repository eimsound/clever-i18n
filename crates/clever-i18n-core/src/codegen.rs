use std::path::{Path, PathBuf};

use crate::config::{LoadedProject, load_project_sources};
use crate::diagnostics::Diagnostics;
use crate::ffi;
use crate::validate::{ProjectSummary, ValidatedProject, check_loaded_project};

/// Output of end-to-end project validation and CleverLang code generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedOutput {
    /// Fully validated project intermediate representation.
    pub project: ValidatedProject,
    /// Deterministic, `clever fmt`-compliant CleverLang (`.clvr`) source code.
    pub code: String,
    /// Resolved output file path from `codegen.output`.
    pub output_path: PathBuf,
}

/// Loads, validates, and generates CleverLang source code for a `clever-i18n.toml` project
/// via Clever (`i18n.compiler.i18nCompileProject`).
pub fn generate_project(config_path: &Path) -> Result<GeneratedOutput, Diagnostics> {
    let loaded = load_project_sources(config_path)?;
    let output_path = loaded.output_path();
    let project = check_loaded_project(&loaded)?;
    let code = project.generated_code.clone();
    Ok(GeneratedOutput {
        project,
        code,
        output_path,
    })
}

/// Generated code of a project without its validated intermediate representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedCode {
    pub summary: ProjectSummary,
    /// Same source code as [`GeneratedOutput::code`].
    pub code: String,
    /// Resolved output file path from `codegen.output`.
    pub output_path: PathBuf,
}

/// Generates the same code as [`generate_project`] but skips the transfer of the validated IR.
pub fn generate_project_code(config_path: &Path) -> Result<GeneratedCode, Diagnostics> {
    let loaded = load_project_sources(config_path)?;
    generate_loaded_project_code(loaded)
}

/// Generates CleverLang code for an already-loaded [`LoadedProject`] without transferring the
/// validated IR back to Rust.
pub fn generate_loaded_project_code(loaded: LoadedProject) -> Result<GeneratedCode, Diagnostics> {
    let output_path = loaded.output_path();
    let (summary, code) = ffi::compile_summary(loaded, true)?;
    Ok(GeneratedCode {
        summary,
        code,
        output_path,
    })
}

/// Returns the deterministic, `clever fmt`-compliant CleverLang (`.clvr`) source code
/// produced by Clever (`i18n.compiler.i18nCompileProject`) for a [`ValidatedProject`].
pub fn generate_code(project: &ValidatedProject) -> String {
    project.generated_code.clone()
}
