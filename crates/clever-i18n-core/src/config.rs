use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::diagnostics::{DiagCode, Diagnostic, Diagnostics, SourceSpan};
use crate::locale::LocaleGraph;

/// Policy for handling keys missing in a non-default locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MissingKeyPolicy {
    /// Every configured locale must define all keys and attributes present in `default_locale`.
    Error,
    /// Missing keys statically bind to the nearest defining ancestor in the validated fallback chain.
    #[default]
    Fallback,
}

/// Top-level `clever-i18n.toml` manifest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub i18n: I18nConfig,
    #[serde(default)]
    pub fallbacks: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub codegen: CodegenConfig,
}

/// `[i18n]` section of `clever-i18n.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct I18nConfig {
    pub default_locale: String,
    pub locales: Vec<String>,
    #[serde(rename = "locales_dir", default = "default_locales_dir")]
    pub locales_directory: PathBuf,
    #[serde(default = "default_use_isolating")]
    pub use_isolating: bool,
    #[serde(default)]
    pub missing_key_policy: MissingKeyPolicy,
}

/// `[codegen]` section of `clever-i18n.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodegenConfig {
    #[serde(default)]
    pub package: Option<String>,
    #[serde(default = "default_output")]
    pub output: PathBuf,
    #[serde(default = "default_locale_enum")]
    pub locale_enum: String,
}

impl Default for CodegenConfig {
    fn default() -> Self {
        Self {
            package: None,
            output: default_output(),
            locale_enum: default_locale_enum(),
        }
    }
}

fn default_locales_dir() -> PathBuf {
    PathBuf::from("locales")
}

const fn default_use_isolating() -> bool {
    true
}

fn default_output() -> PathBuf {
    PathBuf::from("src/i18n.clvr")
}

fn default_locale_enum() -> String {
    "AppLocale".to_owned()
}

/// A single discovered `.ftl` source file loaded into memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: PathBuf,
    pub content: String,
}

/// Loaded configuration, validated locale graph, and deterministically sorted `.ftl` sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedProject {
    pub root_directory: PathBuf,
    pub config_path: PathBuf,
    pub config: Config,
    pub locale_graph: LocaleGraph,
    /// Map from canonical BCP-47 locale tag to sorted `.ftl` source files.
    pub sources_by_locale: BTreeMap<String, Vec<SourceFile>>,
}

impl LoadedProject {
    /// Resolves `codegen.output` relative to `self.root_directory` (the directory containing
    /// `clever-i18n.toml`), returning it unchanged if it is already absolute.
    pub fn output_path(&self) -> PathBuf {
        if self.config.codegen.output.is_relative() {
            self.root_directory.join(&self.config.codegen.output)
        } else {
            self.config.codegen.output.clone()
        }
    }
}

impl Config {
    /// Parses a `clever-i18n.toml` document from a string.
    pub fn parse_str(source: &str, config_path: Option<&Path>) -> Result<Self, Diagnostics> {
        let mut diagnostics = Diagnostics::new();
        let file = config_path.map(Path::to_path_buf);

        let config: Config = match toml::from_str(source) {
            Ok(parsed_config) => parsed_config,
            Err(error) => {
                let span = error
                    .span()
                    .map(|range| SourceSpan::from_offset(source, range.start, range.end));
                diagnostics.push(
                    Diagnostic::error(
                        DiagCode::E1001,
                        format!("failed to parse configuration: {}", error.message()),
                    )
                    .with_opt_file(file)
                    .with_opt_span(span),
                );
                return Err(diagnostics);
            }
        };

        if config.i18n.locales_directory.as_os_str().is_empty() {
            diagnostics.push(
                Diagnostic::error(DiagCode::E1001, "`i18n.locales_dir` must not be empty")
                    .with_opt_file(file.clone()),
            );
        }

        if config.codegen.locale_enum.trim().is_empty() {
            diagnostics.push(
                Diagnostic::error(DiagCode::E1001, "`codegen.locale_enum` must not be empty")
                    .with_opt_file(file.clone()),
            );
        }

        if config.codegen.output.as_os_str().is_empty() {
            diagnostics.push(
                Diagnostic::error(DiagCode::E1001, "`codegen.output` must not be empty")
                    .with_opt_file(file.clone()),
            );
        }

        if let Some(package) = &config.codegen.package
            && package.trim().is_empty()
        {
            diagnostics.push(
                Diagnostic::error(
                    DiagCode::E1001,
                    "`codegen.package` must not be empty when specified",
                )
                .with_opt_file(file),
            );
        }

        if diagnostics.has_errors() {
            return Err(diagnostics);
        }

        Ok(config)
    }

    /// Reads and parses a `clever-i18n.toml` file from disk.
    pub fn load(config_path: &Path) -> Result<Self, Diagnostics> {
        let source = fs::read_to_string(config_path).map_err(|error| {
            let mut diagnostics = Diagnostics::new();
            diagnostics.push(
                Diagnostic::error(
                    DiagCode::E1001,
                    format!("failed to read config file: {error}"),
                )
                .with_file(config_path),
            );
            diagnostics
        })?;
        Self::parse_str(&source, Some(config_path))
    }

    /// Validates this config's locales and fallback graph.
    pub fn build_locale_graph(
        &self,
        config_path: Option<&Path>,
    ) -> Result<LocaleGraph, Diagnostics> {
        LocaleGraph::build(
            &self.i18n.default_locale,
            &self.i18n.locales,
            &self.fallbacks,
            config_path,
        )
    }
}

/// Discovers `.ftl` files for every locale in `locale_graph` under `locales_directory`.
///
/// Supports either:
/// - directory layout: `<locales_dir>/<locale>/*.ftl` (including nested subdirectories), or
/// - single-file layout: `<locales_dir>/<locale>.ftl`.
///
/// Returns deterministically sorted paths per canonical locale tag. Emits `E1005` if
/// neither layout exists, if both exist simultaneously, or if a directory contains no `.ftl` files.
pub fn discover_locale_files(
    locales_directory: &Path,
    locale_graph: &LocaleGraph,
    config_path: Option<&Path>,
) -> Result<BTreeMap<String, Vec<PathBuf>>, Diagnostics> {
    let mut diagnostics = Diagnostics::new();
    let config_file = config_path.map(Path::to_path_buf);

    if !locales_directory.exists() {
        diagnostics.push(
            Diagnostic::error(
                DiagCode::E1005,
                format!(
                    "locales directory `{}` does not exist",
                    locales_directory.display()
                ),
            )
            .with_opt_file(config_file)
            .with_help("create the locales directory or update `i18n.locales_dir`"),
        );
        return Err(diagnostics);
    }

    if !locales_directory.is_dir() {
        diagnostics.push(
            Diagnostic::error(
                DiagCode::E1005,
                format!(
                    "locales path `{}` is not a directory",
                    locales_directory.display()
                ),
            )
            .with_opt_file(config_file),
        );
        return Err(diagnostics);
    }

    let mut discovered: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();

    for locale in locale_graph.locales() {
        let canonical = locale.to_canonical_string();
        let directory_path = locales_directory.join(&canonical);
        let single_file_path = locales_directory.join(format!("{canonical}.ftl"));

        let directory_exists = directory_path.is_dir();
        let non_directory_at_directory_path = directory_path.exists() && !directory_exists;
        let single_file_exists = single_file_path.is_file();

        if non_directory_at_directory_path {
            diagnostics.push(
                Diagnostic::error(
                    DiagCode::E1005,
                    format!(
                        "expected directory at `{}` for locale `{canonical}`, found non-directory",
                        directory_path.display()
                    ),
                )
                .with_opt_file(config_file.clone()),
            );
            continue;
        }

        if directory_exists && single_file_exists {
            diagnostics.push(
                Diagnostic::error(
                    DiagCode::E1005,
                    format!(
                        "conflicting `.ftl` layouts for locale `{canonical}`: both `{}` and `{}` exist",
                        directory_path.display(),
                        single_file_path.display()
                    ),
                )
                .with_opt_file(config_file.clone())
                .with_help(
                    "use either directory layout `<locales_dir>/<locale>/*.ftl` or single-file layout `<locales_dir>/<locale>.ftl`, not both",
                ),
            );
            continue;
        }

        if directory_exists {
            let mut files = Vec::new();
            if let Err(error) = collect_ftl_files(&directory_path, &mut files) {
                diagnostics.push(
                    Diagnostic::error(
                        DiagCode::E1005,
                        format!(
                            "failed to scan locale directory `{}`: {error}",
                            directory_path.display()
                        ),
                    )
                    .with_opt_file(config_file.clone()),
                );
                continue;
            }
            files.sort();
            if files.is_empty() {
                diagnostics.push(
                    Diagnostic::error(
                        DiagCode::E1005,
                        format!(
                            "locale directory `{}` for `{canonical}` contains no `.ftl` files",
                            directory_path.display()
                        ),
                    )
                    .with_opt_file(config_file.clone())
                    .with_help(format!(
                        "add at least one `.ftl` file under `{}`",
                        directory_path.display()
                    )),
                );
                continue;
            }
            discovered.insert(canonical, files);
        } else if single_file_exists {
            discovered.insert(canonical, vec![single_file_path]);
        } else {
            diagnostics.push(
                Diagnostic::error(
                    DiagCode::E1005,
                    format!(
                        "no `.ftl` resource found for locale `{canonical}` (checked `{}` and `{}`)",
                        directory_path.display(),
                        single_file_path.display()
                    ),
                )
                .with_opt_file(config_file.clone())
                .with_help(format!(
                    "create `{}` with `.ftl` files or `{}`",
                    directory_path.display(),
                    single_file_path.display()
                )),
            );
        }
    }

    if diagnostics.has_errors() {
        return Err(diagnostics);
    }

    Ok(discovered)
}

fn collect_ftl_files(directory: &Path, output: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let canonical_root = fs::canonicalize(directory)?;
    let mut visited_directories = HashSet::new();
    visited_directories.insert(canonical_root);
    collect_ftl_files_recursive(directory, &mut visited_directories, output)
}

fn collect_ftl_files_recursive(
    directory: &Path,
    visited_directories: &mut HashSet<PathBuf>,
    output: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        entries.push(entry.path());
    }
    entries.sort();

    for path in entries {
        let link_metadata = fs::symlink_metadata(&path)?;
        let target_metadata = if link_metadata.file_type().is_symlink() {
            fs::metadata(&path).map_err(|error| {
                std::io::Error::new(
                    error.kind(),
                    format!("invalid symlink `{}`: {error}", path.display()),
                )
            })?
        } else {
            link_metadata
        };

        if target_metadata.is_dir() {
            let canonical_directory = fs::canonicalize(&path).map_err(|error| {
                std::io::Error::new(
                    error.kind(),
                    format!("failed to resolve directory `{}`: {error}", path.display()),
                )
            })?;
            if !visited_directories.insert(canonical_directory) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("symlink cycle detected at `{}`", path.display()),
                ));
            }
            collect_ftl_files_recursive(&path, visited_directories, output)?;
        } else if target_metadata.is_file()
            && path.extension().and_then(|extension| extension.to_str()) == Some("ftl")
        {
            output.push(path);
        }
    }
    Ok(())
}

/// Loads `clever-i18n.toml`, validates the BCP-47 locale graph, discovers all `.ftl` files
/// deterministically, and reads their UTF-8 contents.
pub fn load_project_sources(config_path: &Path) -> Result<LoadedProject, Diagnostics> {
    let config = Config::load(config_path)?;
    load_project_sources_from_config(config_path, config)
}

/// Parses an already-read `clever-i18n.toml` document, validates the BCP-47 locale graph,
/// discovers all `.ftl` files deterministically, and reads their UTF-8 contents.
pub fn load_project_sources_from_str(
    config_path: &Path,
    config_source: &str,
) -> Result<LoadedProject, Diagnostics> {
    let config = Config::parse_str(config_source, Some(config_path))?;
    load_project_sources_from_config(config_path, config)
}

fn load_project_sources_from_config(
    config_path: &Path,
    config: Config,
) -> Result<LoadedProject, Diagnostics> {
    let locale_graph = config.build_locale_graph(Some(config_path))?;

    let root_directory = match config_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };

    let locales_directory = if config.i18n.locales_directory.is_relative() {
        root_directory.join(&config.i18n.locales_directory)
    } else {
        config.i18n.locales_directory.clone()
    };

    let files_by_locale =
        discover_locale_files(&locales_directory, &locale_graph, Some(config_path))?;

    let mut diagnostics = Diagnostics::new();
    let mut sources_by_locale: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();

    for (locale, paths) in files_by_locale {
        let mut loaded_files = Vec::with_capacity(paths.len());
        for path in paths {
            match fs::read_to_string(&path) {
                Ok(content) => loaded_files.push(SourceFile { path, content }),
                Err(error) => {
                    diagnostics.push(
                        Diagnostic::error(
                            DiagCode::E1005,
                            format!("failed to read `.ftl` file: {error}"),
                        )
                        .with_file(&path),
                    );
                }
            }
        }
        sources_by_locale.insert(locale, loaded_files);
    }

    if diagnostics.has_errors() {
        return Err(diagnostics);
    }

    Ok(LoadedProject {
        root_directory,
        config_path: config_path.to_path_buf(),
        config,
        locale_graph,
        sources_by_locale,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static TEMPORARY_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(prefix: &str) -> Self {
            let id = TEMPORARY_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "clever_i18n_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&path).expect("should create temp test directory");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn write(&self, relative_path: &str, content: &str) -> PathBuf {
            let full = self.path.join(relative_path);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).expect("should create parent dir");
            }
            fs::write(&full, content).expect("should write test file");
            full
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn parses_valid_config_with_defaults_and_full_fields() {
        let minimal = r#"
[i18n]
default_locale = "en"
locales = ["en", "zh-Hans"]
"#;
        let config = Config::parse_str(minimal, None).expect("minimal config should parse");
        assert_eq!(config.i18n.default_locale, "en");
        assert_eq!(config.i18n.locales, vec!["en", "zh-Hans"]);
        assert_eq!(config.i18n.locales_directory, PathBuf::from("locales"));
        assert!(config.i18n.use_isolating);
        assert_eq!(config.i18n.missing_key_policy, MissingKeyPolicy::Fallback);
        assert_eq!(config.codegen.locale_enum, "AppLocale");
        assert_eq!(config.codegen.output, PathBuf::from("src/i18n.clvr"));
        assert_eq!(config.codegen.package, None);

        let full = r#"
[i18n]
default_locale = "en"
locales = ["en", "zh-Hans", "zh-Hant-TW"]
locales_dir = "i18n/ftl"
use_isolating = false
missing_key_policy = "error"

[fallbacks]
"zh-Hant-TW" = ["zh-Hans", "en"]

[codegen]
package = "demo.basic"
output = "generated/l10n.clvr"
locale_enum = "MyLocale"
"#;
        let config = Config::parse_str(full, None).expect("full config should parse");
        assert!(!config.i18n.use_isolating);
        assert_eq!(config.i18n.missing_key_policy, MissingKeyPolicy::Error);
        assert_eq!(config.codegen.package.as_deref(), Some("demo.basic"));
        assert_eq!(config.codegen.locale_enum, "MyLocale");
        assert_eq!(
            config.fallbacks.get("zh-Hant-TW").unwrap(),
            &vec!["zh-Hans", "en"]
        );
    }

    #[test]
    fn rejects_unknown_fields_with_e1001() {
        let bad_top = r#"
[i18n]
default_locale = "en"
locales = ["en"]

[extra_section]
foo = 1
"#;
        let error = Config::parse_str(bad_top, Some(Path::new("clever-i18n.toml")))
            .expect_err("unknown top-level section must fail");
        assert!(
            error
                .errors()
                .any(|diagnostic| diagnostic.code == DiagCode::E1001)
        );

        let bad_field = r#"
[i18n]
default_locale = "en"
locales = ["en"]
unknown_flag = true
"#;
        let error = Config::parse_str(bad_field, Some(Path::new("clever-i18n.toml")))
            .expect_err("unknown field in [i18n] must fail");
        let diagnostic = error.errors().next().unwrap();
        assert_eq!(diagnostic.code, DiagCode::E1001);
        assert!(diagnostic.span.is_some());
    }

    #[test]
    fn discovers_directory_and_single_file_layouts_deterministically() {
        let directory = TempDir::new("discover");
        let config_path = directory.write(
            "clever-i18n.toml",
            r#"
[i18n]
default_locale = "en"
locales = ["en", "zh-Hans"]
locales_dir = "locales"
"#,
        );
        // Directory layout for `en` (intentionally written out of alphabetical order)
        directory.write("locales/en/z.ftl", "z = Z\n");
        directory.write("locales/en/a.ftl", "a = A\n");
        directory.write("locales/en/sub/b.ftl", "b = B\n");
        directory.write("locales/en/README.txt", "ignored\n");
        // Single-file layout for `zh-Hans`
        directory.write("locales/zh-Hans.ftl", "a = 甲\n");

        let loaded = load_project_sources(&config_path).expect("project sources should load");
        let english_files = &loaded.sources_by_locale["en"];
        let english_names: Vec<_> = english_files
            .iter()
            .map(|file| {
                file.path
                    .strip_prefix(directory.path())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(
            english_names,
            vec![
                "locales/en/a.ftl",
                "locales/en/sub/b.ftl",
                "locales/en/z.ftl"
            ]
        );

        let chinese_files = &loaded.sources_by_locale["zh-Hans"];
        assert_eq!(chinese_files.len(), 1);
        assert!(chinese_files[0].path.ends_with("zh-Hans.ftl"));
    }

    #[test]
    fn rejects_missing_and_conflicting_locale_layouts_with_e1005() {
        let directory = TempDir::new("conflict");
        let config_path = directory.write(
            "clever-i18n.toml",
            r#"
[i18n]
default_locale = "en"
locales = ["en", "fr"]
locales_dir = "locales"
"#,
        );
        // Both directory and single-file exist for `en`
        directory.write("locales/en/main.ftl", "hi = Hi\n");
        directory.write("locales/en.ftl", "hi = Hi\n");
        // Neither exists for `fr`

        let error = load_project_sources(&config_path).expect_err("conflict and missing must fail");
        let e1005_count = error
            .errors()
            .filter(|diagnostic| diagnostic.code == DiagCode::E1005)
            .count();
        assert_eq!(e1005_count, 2);
    }

    #[test]
    fn rejects_empty_locales_dir_with_e1001() {
        let config_source = r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = ""
"#;
        let error = Config::parse_str(config_source, Some(Path::new("clever-i18n.toml")))
            .expect_err("empty locales_dir must fail");
        let diagnostic = error.errors().next().unwrap();
        assert_eq!(diagnostic.code, DiagCode::E1001);
        assert!(diagnostic.message.contains("locales_dir"));
    }

    #[test]
    fn rejects_empty_locale_directory_and_non_canonical_directory_casing_with_e1005() {
        let directory = TempDir::new("empty_and_casing");
        let config_path = directory.write(
            "clever-i18n.toml",
            r#"
[i18n]
default_locale = "en"
locales = ["en", "zh-Hans"]
locales_dir = "locales"
"#,
        );
        // Empty directory for `en` (contains no .ftl files)
        fs::create_dir_all(directory.path().join("locales/en")).unwrap();
        // Non-canonical directory name `zh_hans` instead of `zh-Hans`
        directory.write("locales/zh_hans/main.ftl", "hi = 你好\n");

        let error = load_project_sources(&config_path)
            .expect_err("empty locale dir and non-canonical dir name must fail");
        let e1005_diagnostics: Vec<_> = error
            .errors()
            .filter(|diagnostic| diagnostic.code == DiagCode::E1005)
            .collect();
        assert_eq!(e1005_diagnostics.len(), 2);
        assert!(
            e1005_diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("contains no `.ftl` files"))
        );
        assert!(
            e1005_diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("zh-Hans"))
        );
    }

    #[test]
    fn loaded_project_output_path_resolves_relative_and_preserves_absolute() {
        let directory = TempDir::new("output_path");
        let config_path = directory.write(
            "sub/clever-i18n.toml",
            r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"

[codegen]
output = "generated/l10n.clvr"
"#,
        );
        directory.write("sub/locales/en.ftl", "hi = Hi\n");

        let loaded = load_project_sources(&config_path).expect("project should load");
        assert_eq!(
            loaded.output_path(),
            directory.path().join("sub").join("generated/l10n.clvr")
        );

        let absolute_output = directory.path().join("abs_out/l10n.clvr");
        let absolute_config_path = directory.write(
            "sub_abs/clever-i18n.toml",
            &format!(
                r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"

[codegen]
output = "{}"
"#,
                absolute_output.display().to_string().replace('\\', "\\\\")
            ),
        );
        directory.write("sub_abs/locales/en.ftl", "hi = Hi\n");
        let loaded_absolute =
            load_project_sources(&absolute_config_path).expect("abs project should load");
        assert_eq!(loaded_absolute.output_path(), absolute_output);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_cycle_and_dangling_symlink_with_e1005() {
        use std::os::unix::fs::symlink;

        // 1. Directory symlink cycle inside `<locales_dir>/<locale>/`
        let cycle_directory = TempDir::new("symlink_cycle");
        let cycle_config = cycle_directory.write(
            "clever-i18n.toml",
            r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
"#,
        );
        cycle_directory.write("locales/en/sub/main.ftl", "hi = Hi\n");
        let locale_root = cycle_directory.path().join("locales/en");
        symlink(&locale_root, locale_root.join("sub/loop"))
            .expect("should create directory symlink cycle");

        let cycle_error = load_project_sources(&cycle_config)
            .expect_err("directory symlink cycle must fail cleanly with E1005");
        let cycle_diagnostics: Vec<_> = cycle_error.errors().collect();
        assert_eq!(cycle_diagnostics.len(), 1);
        assert_eq!(cycle_diagnostics[0].code, DiagCode::E1005);
        assert!(
            cycle_diagnostics[0].message.contains("symlink cycle"),
            "unexpected diagnostic message: {}",
            cycle_diagnostics[0].message
        );

        // 2. Dangling symlink inside `<locales_dir>/<locale>/`
        let dangling_directory = TempDir::new("dangling_symlink");
        let dangling_config = dangling_directory.write(
            "clever-i18n.toml",
            r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
"#,
        );
        dangling_directory.write("locales/en/main.ftl", "hi = Hi\n");
        symlink(
            dangling_directory.path().join("locales/en/does_not_exist.ftl"),
            dangling_directory.path().join("locales/en/broken.ftl"),
        )
        .expect("should create dangling symlink");

        let dangling_error = load_project_sources(&dangling_config)
            .expect_err("dangling symlink must fail cleanly with E1005");
        let dangling_diagnostics: Vec<_> = dangling_error.errors().collect();
        assert_eq!(dangling_diagnostics.len(), 1);
        assert_eq!(dangling_diagnostics[0].code, DiagCode::E1005);
        assert!(
            dangling_diagnostics[0].message.contains("invalid symlink"),
            "unexpected diagnostic message: {}",
            dangling_diagnostics[0].message
        );
    }
}
