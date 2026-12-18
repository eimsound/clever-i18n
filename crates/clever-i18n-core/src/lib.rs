pub mod codegen;
pub mod config;
pub mod diagnostics;
pub(crate) mod ffi;
pub(crate) mod fluent_bridge;
pub mod ir;
pub mod locale;
pub mod parser;
pub mod plural;
pub mod types;
pub mod validate;

pub use codegen::{
    GeneratedCode, GeneratedOutput, generate_code, generate_loaded_project_code, generate_project,
    generate_project_code,
};
pub use config::load_project_sources_from_str;
pub use ffi::{InitStarterError, InitStarterOutput, init_starter};
pub use validate::{
    ProjectSummary, check_loaded_project, check_loaded_project_summary, check_project,
    check_project_summary,
};
