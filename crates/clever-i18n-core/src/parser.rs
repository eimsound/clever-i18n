use std::path::Path;

use crate::diagnostics::Diagnostics;
use crate::ffi;
use crate::ir::RawResource;

/// Parses a single Fluent (`.ftl`) source string using `fluent-syntax` and lowers it via
/// Clever (`i18n.compiler.lowerAstFileInto`) into [`RawResource`] IR.
pub fn parse_ftl(source: &str, file: Option<&Path>) -> Result<RawResource, Diagnostics> {
    let mut diagnostics = Diagnostics::new();
    let resource = parse_ftl_into(source, file, &mut diagnostics);
    if diagnostics.has_errors() {
        Err(diagnostics)
    } else {
        Ok(resource)
    }
}

/// Parses a single `.ftl` source into [`RawResource`] via Clever, appending diagnostics.
pub fn parse_ftl_into(
    source: &str,
    file: Option<&Path>,
    diagnostics: &mut Diagnostics,
) -> RawResource {
    let (resource, lowered_diagnostics) = ffi::lower_ftl(source, file);
    diagnostics.extend(lowered_diagnostics.into_vec());
    resource
}
