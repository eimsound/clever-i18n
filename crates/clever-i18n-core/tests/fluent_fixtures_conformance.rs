use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use clever_i18n_core::config::{Config, LoadedProject, SourceFile};
use clever_i18n_core::diagnostics::{DiagCode, Diagnostics};
use clever_i18n_core::ir::{RawExpr, RawPatternElement, RawSelectSelector};
use clever_i18n_core::parser::{parse_ftl, parse_ftl_into};
use clever_i18n_core::types::{ParamType, ValidatedElement, ValidatedPattern};
use clever_i18n_core::{check_loaded_project, generate_code};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .join("fixtures")
        .join("fluent-fixtures")
}

fn discover_official_fixtures() -> Vec<PathBuf> {
    let directory = fixtures_dir();
    assert!(
        directory.is_dir(),
        "expected vendored Mozilla fluent-fixtures directory at {}",
        directory.display()
    );
    let mut paths: Vec<PathBuf> = fs::read_dir(&directory)
        .expect("should read fixtures/fluent-fixtures")
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| {
            path.is_file() && path.extension().and_then(|extension| extension.to_str()) == Some("ftl")
        })
        .collect();
    paths.sort();
    paths
}

fn make_loaded_project(config_toml: &str, files_by_locale: &[(&str, &str)]) -> LoadedProject {
    let config_path = PathBuf::from("clever-i18n.toml");
    let config = Config::parse_str(config_toml, Some(&config_path))
        .expect("test clever-i18n.toml should parse");
    let locale_graph = config
        .build_locale_graph(Some(&config_path))
        .expect("test locale graph should be valid");

    let mut sources_by_locale: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
    for (locale, content) in files_by_locale {
        sources_by_locale.insert(
            (*locale).to_owned(),
            vec![SourceFile {
                path: PathBuf::from(format!("locales/{locale}/main.ftl")),
                content: (*content).to_owned(),
            }],
        );
    }

    LoadedProject {
        root_directory: PathBuf::from("."),
        config_path,
        config,
        locale_graph,
        sources_by_locale,
    }
}

fn find_static_text<'a>(
    project: &'a clever_i18n_core::validate::ValidatedProject,
    key: &str,
    locale: &str,
) -> &'a str {
    let entry = project
        .entries
        .iter()
        .find(|entry| entry.ftl_key == key)
        .unwrap_or_else(|| panic!("missing validated entry `{key}`"));
    let implementation = entry
        .implementations
        .get(locale)
        .unwrap_or_else(|| panic!("missing locale `{locale}` for `{key}`"));
    match &implementation.pattern {
        ValidatedPattern::StaticText(text) => text.as_str(),
        other => panic!("expected StaticText for `{key}` in `{locale}`, got {other:?}"),
    }
}

#[test]
fn mozilla_fluent_fixtures_full_corpus_zero_panic_and_classification() {
    let directory = fixtures_dir();
    assert!(
        directory.join("LICENSE").is_file(),
        "vendored upstream Apache-2.0 LICENSE must exist"
    );
    assert!(
        directory.join("README.md").is_file(),
        "vendored fixtures README.md must exist"
    );

    let paths = discover_official_fixtures();
    assert_eq!(
        paths.len(),
        39,
        "expected all 39 upstream projectfluent/fluent test/fixtures/*.ftl files"
    );

    // Clean fixtures from upstream projectfluent/fluent/test/fixtures that contain only valid
    // Fluent entries (zero Junk, zero function calls, zero duplicate IDs), mapped to their
    // expected lowered message counts.
    let expected_clean_message_counts: BTreeMap<&'static str, usize> = BTreeMap::from([
        ("any_char.ftl", 3),
        ("cr_multikey.ftl", 1),
        ("cr_multilinevalue.ftl", 1),
        ("eof_comment.ftl", 0),
        ("eof_empty.ftl", 0),
        ("eof_value.ftl", 1),
        ("multiline_values.ftl", 13),
        ("sparse_entries.ftl", 5),
        ("whitespace_in_value.ftl", 1),
        ("zero_length.ftl", 0),
    ]);

    // Exact expected per-file diagnostic code set for all 39 vendored upstream fixtures:
    // - Empty set => must parse cleanly (`Ok(...)`) with the exact message count above.
    // - Non-empty set => must return `Err(diagnostics)` with the exact `BTreeSet<DiagCode>`.
    let expected_codes_by_file: BTreeMap<&'static str, BTreeSet<DiagCode>> = BTreeMap::from([
        // 10 clean fixtures (zero diagnostics)
        ("any_char.ftl", BTreeSet::new()),
        ("cr_multikey.ftl", BTreeSet::new()),
        ("cr_multilinevalue.ftl", BTreeSet::new()),
        ("eof_comment.ftl", BTreeSet::new()),
        ("eof_empty.ftl", BTreeSet::new()),
        ("eof_value.ftl", BTreeSet::new()),
        ("multiline_values.ftl", BTreeSet::new()),
        ("sparse_entries.ftl", BTreeSet::new()),
        ("whitespace_in_value.ftl", BTreeSet::new()),
        ("zero_length.ftl", BTreeSet::new()),
        // Phase 3 function-call gated fixtures (`E2201`) plus upstream syntax errors (`E2001`):
        // - `call_expressions.ftl`: `FUN()` / `OTHER()` (`E2201`) + invalid names/trailing commas (`E2001`)
        // - `callee_expressions.ftl`: `FUNCTION()` (`E2201`) + invalid message/variable/term-attr callees (`E2001`)
        // - `select_expressions.ftl`: `BUILTIN()` / `FOO()` (`E2201`) + invalid selectors/missing line end (`E2001`)
        (
            "call_expressions.ftl",
            BTreeSet::from([DiagCode::E2001, DiagCode::E2201]),
        ),
        (
            "callee_expressions.ftl",
            BTreeSet::from([DiagCode::E2001, DiagCode::E2201]),
        ),
        (
            "select_expressions.ftl",
            BTreeSet::from([DiagCode::E2001, DiagCode::E2201]),
        ),
        // Valid parameterized terms plus positional term argument
        // `key04 = { -term("positional", narg1: 1, narg2: 2) }` -> `E3006`
        ("term_parameters.ftl", BTreeSet::from([DiagCode::E3006])),
        // Duplicate `number-expression` message IDs -> `E3004`
        ("literal_expressions.ftl", BTreeSet::from([DiagCode::E3004])),
        // Malformed syntax / junk entries (`E2001`) plus any additional per-file diagnostics
        ("astral.ftl", BTreeSet::from([DiagCode::E2001])),
        ("comments.ftl", BTreeSet::from([DiagCode::E2001])),
        ("cr_err_literal.ftl", BTreeSet::from([DiagCode::E2001])),
        ("cr_err_selector.ftl", BTreeSet::from([DiagCode::E2001])),
        ("crlf.ftl", BTreeSet::from([DiagCode::E2001])),
        ("eof_id.ftl", BTreeSet::from([DiagCode::E2001])),
        ("eof_id_equals.ftl", BTreeSet::from([DiagCode::E2001])),
        ("eof_junk.ftl", BTreeSet::from([DiagCode::E2001])),
        ("escaped_characters.ftl", BTreeSet::from([DiagCode::E2001])),
        ("junk.ftl", BTreeSet::from([DiagCode::E2001])),
        ("leading_dots.ftl", BTreeSet::from([DiagCode::E2001])),
        ("member_expressions.ftl", BTreeSet::from([DiagCode::E2001])),
        // Duplicate `key02` (`E3004`) plus malformed syntax / junk entries (`E2001`)
        (
            "messages.ftl",
            BTreeSet::from([DiagCode::E2001, DiagCode::E3004]),
        ),
        ("mixed_entries.ftl", BTreeSet::from([DiagCode::E2001])),
        ("numbers.ftl", BTreeSet::from([DiagCode::E2001])),
        ("obsolete.ftl", BTreeSet::from([DiagCode::E2001])),
        ("placeables.ftl", BTreeSet::from([DiagCode::E2001])),
        (
            "reference_expressions.ftl",
            BTreeSet::from([DiagCode::E2001]),
        ),
        ("select_indent.ftl", BTreeSet::from([DiagCode::E2001])),
        ("special_chars.ftl", BTreeSet::from([DiagCode::E2001])),
        ("tab.ftl", BTreeSet::from([DiagCode::E2001])),
        ("terms.ftl", BTreeSet::from([DiagCode::E2001])),
        ("variables.ftl", BTreeSet::from([DiagCode::E2001])),
        ("variant_keys.ftl", BTreeSet::from([DiagCode::E2001])),
    ]);

    let actual_files: BTreeSet<String> = paths
        .iter()
        .map(|path| {
            path.file_name()
                .and_then(|file_name| file_name.to_str())
                .expect("valid utf-8 fixture filename")
                .to_owned()
        })
        .collect();
    let expected_files: BTreeSet<String> = expected_codes_by_file
        .keys()
        .map(|key| (*key).to_owned())
        .collect();
    assert_eq!(
        actual_files, expected_files,
        "vendored fixtures directory must match the exact expected fixture map"
    );

    for path in &paths {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("valid utf-8 fixture filename");
        let source = fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("failed to read fixture `{file_name}`: {error}"));
        let expected_codes = &expected_codes_by_file[file_name];

        // Zero-panic parse across the entire upstream corpus.
        match parse_ftl(&source, Some(path)) {
            Ok(resource) => {
                assert!(
                    expected_codes.is_empty(),
                    "fixture `{file_name}` unexpectedly parsed cleanly; expected codes {expected_codes:?}"
                );
                let expected_messages = expected_clean_message_counts.get(file_name).unwrap_or_else(
                    || {
                        panic!(
                            "clean fixture `{file_name}` missing from expected_clean_message_counts"
                        )
                    },
                );
                assert_eq!(
                    resource.messages.len(),
                    *expected_messages,
                    "unexpected message count in clean fixture `{file_name}`"
                );
            }
            Err(diagnostics) => {
                assert!(
                    diagnostics.has_errors(),
                    "Err result for `{file_name}` must contain at least one error"
                );
                let mut actual_codes = BTreeSet::new();
                for diagnostic in diagnostics.errors() {
                    let span = diagnostic.span.unwrap_or_else(|| {
                        panic!(
                            "diagnostic {} in `{file_name}` missing source span",
                            diagnostic.code
                        )
                    });
                    assert!(
                        span.line >= 1 && span.column >= 1,
                        "invalid 1-based span {:?} in `{file_name}`",
                        span
                    );
                    assert!(
                        span.start <= span.end && span.end <= source.len(),
                        "out-of-bounds byte span {:?} for len {} in `{file_name}`",
                        span,
                        source.len()
                    );
                    actual_codes.insert(diagnostic.code);
                }

                assert_eq!(
                    &actual_codes, expected_codes,
                    "unexpected diagnostic codes for {file_name}: {diagnostics:?}"
                );
            }
        }
    }

    assert_eq!(
        expected_clean_message_counts.len(),
        expected_codes_by_file
            .values()
            .filter(|codes| codes.is_empty())
            .count(),
        "every clean fixture must have an expected message count"
    );
}

#[test]
fn mozilla_mixed_fixtures_recover_valid_l1_and_l2_entries() {
    let directory = fixtures_dir();

    // 1. `term_parameters.ftl`: valid parameterized term & calls recover alongside E3006 on key04
    {
        let path = directory.join("term_parameters.ftl");
        let source = fs::read_to_string(&path).unwrap();
        let mut diagnostics = Diagnostics::new();
        let resource = parse_ftl_into(&source, Some(&path), &mut diagnostics);
        assert_eq!(resource.terms.len(), 1);
        assert_eq!(resource.terms[0].id, "term");
        let key03 = resource
            .messages
            .iter()
            .find(|message| message.id == "key03")
            .expect("key03 should be lowered");
        let pattern = key03.value.as_ref().expect("key03 value");
        assert!(matches!(
            pattern.elements.as_slice(),
            [RawPatternElement::Placeable(
                RawExpr::TermRef { name, attribute: None, arguments, .. },
                _
            )] if name == "term" && arguments.len() == 1 && arguments[0].name == "arg"
        ));
        assert_eq!(
            diagnostics
                .errors()
                .filter(|diagnostic| diagnostic.code == DiagCode::E3006)
                .count(),
            1
        );
    }

    // 2. `member_expressions.ftl`: message attribute placeable & term attribute selector recover
    {
        let path = directory.join("member_expressions.ftl");
        let source = fs::read_to_string(&path).unwrap();
        let mut diagnostics = Diagnostics::new();
        let resource = parse_ftl_into(&source, Some(&path), &mut diagnostics);

        let message_attribute = resource
            .messages
            .iter()
            .find(|message| message.id == "message-attribute-expression-placeable")
            .expect("message attribute placeable should be lowered");
        assert!(matches!(
            message_attribute.value.as_ref().unwrap().elements.as_slice(),
            [RawPatternElement::Placeable(
                RawExpr::MessageRef { name, attribute: Some(attribute), .. },
                _
            )] if name == "msg" && attribute == "attr"
        ));

        let term_selector = resource
            .messages
            .iter()
            .find(|message| message.id == "term-attribute-expression-selector")
            .expect("term attribute selector should be lowered");
        assert!(matches!(
            term_selector.value.as_ref().unwrap().elements.as_slice(),
            [RawPatternElement::Placeable(
                RawExpr::Select { selector, .. },
                _
            )] if matches!(
                selector.as_ref(),
                RawSelectSelector::TermAttr { name, attribute, .. }
                    if name == "term" && attribute == "attr"
            )
        ));
    }

    // 3. `select_expressions.ftl`: nested select & term attribute selector lower cleanly while
    //    `BUILTIN()` / `FOO()` emit E2201.
    {
        let path = directory.join("select_expressions.ftl");
        let source = fs::read_to_string(&path).unwrap();
        let mut diagnostics = Diagnostics::new();
        let resource = parse_ftl_into(&source, Some(&path), &mut diagnostics);
        assert!(
            resource
                .messages
                .iter()
                .any(|message| message.id == "nested-select"),
            "nested-select should lower cleanly"
        );
        assert!(
            resource
                .messages
                .iter()
                .any(|message| message.id == "valid-selector-term-attribute"),
            "valid-selector-term-attribute should lower cleanly"
        );
        assert!(
            diagnostics
                .errors()
                .filter(|diagnostic| diagnostic.code == DiagCode::E2201)
                .count()
                >= 2,
            "BUILTIN() and FOO() should emit E2201"
        );
    }

    // 4. `escaped_characters.ftl`: valid unicode, quote, backslash, and literal-text escapes decode properly
    {
        let path = directory.join("escaped_characters.ftl");
        let source = fs::read_to_string(&path).unwrap();
        let mut diagnostics = Diagnostics::new();
        let resource = parse_ftl_into(&source, Some(&path), &mut diagnostics);

        let expect_string_literal = |id: &str, expected: &str| {
            let message = resource
                .messages
                .iter()
                .find(|message| message.id == id)
                .unwrap_or_else(|| panic!("expected `{id}` to lower"));
            assert!(
                matches!(
                    message.value.as_ref().unwrap().elements.as_slice(),
                    [RawPatternElement::Placeable(RawExpr::StringLiteral(text, _), _)]
                        if text == expected
                ),
                "unexpected lowered value for `{id}`: {:?}",
                message.value
            );
        };
        expect_string_literal("string-unicode-4digits", "A");
        expect_string_literal("string-unicode-6digits", "😂");
        expect_string_literal("string-too-many-4digits", "A00");
        expect_string_literal("string-too-many-6digits", "😂00");
        expect_string_literal("quote-in-string", "\"");
        expect_string_literal("backslash-in-string", "\\");

        let raw_text_unicode = resource
            .messages
            .iter()
            .find(|message| message.id == "text-backslash-u")
            .expect("text-backslash-u should lower");
        assert!(matches!(
            raw_text_unicode.value.as_ref().unwrap().elements.as_slice(),
            [RawPatternElement::Text(text, _)] if text == "\\u0041"
        ));
    }
}

#[test]
fn l2_spec_parameterized_terms_partial_eval_and_scope_isolation() {
    let config = r#"
[i18n]
default_locale = "en"
locales = ["en", "de"]
locales_dir = "locales"
use_isolating = true
missing_key_policy = "error"

[codegen]
package = "spec.terms"
output = "l10n.clvr"
"#;

    let english = r#"
-brand = CleverLang
-items = { $n ->
    [one] one package
   *[other] { $n } packages
}
default-call = { -brand }
explicit-call = { -brand(case: "accusative") }
numeric-one = { -items(n: 1) }
numeric-many = { -items(n: 5) }
scope-isolated = Case { $case }: { -brand }
"#;

    let german = r#"
-brand = { $case ->
    [accusative] den CleverLang-Dienst
    [dative] dem CleverLang-Dienst
   *[nominative] der CleverLang-Dienst
}
-items = { $n ->
    [one] ein Paket
   *[other] { $n } Pakete
}
default-call = { -brand }
explicit-call = { -brand(case: "accusative") }
numeric-one = { -items(n: 1) }
numeric-many = { -items(n: 5) }
scope-isolated = Fall { $case }: { -brand }
"#;

    let loaded = make_loaded_project(config, &[("en", english), ("de", german)]);
    let validated = check_loaded_project(&loaded).expect("L2 parameterized terms should validate");

    assert_eq!(
        find_static_text(&validated, "default-call", "en"),
        "CleverLang"
    );
    assert_eq!(
        find_static_text(&validated, "default-call", "de"),
        "der CleverLang-Dienst"
    );
    assert_eq!(
        find_static_text(&validated, "explicit-call", "de"),
        "den CleverLang-Dienst"
    );
    assert_eq!(
        find_static_text(&validated, "numeric-one", "en"),
        "one package"
    );
    assert_eq!(
        find_static_text(&validated, "numeric-many", "en"),
        "5 packages"
    );
    assert_eq!(
        find_static_text(&validated, "numeric-one", "de"),
        "ein Paket"
    );
    assert_eq!(
        find_static_text(&validated, "numeric-many", "de"),
        "5 Pakete"
    );

    // Scope isolation: outer `$case` does NOT leak into `{ -brand }`; German `{ -brand }`
    // must evaluate to default `*nominative` ("der CleverLang-Dienst"), not match `$case`.
    let scope_entry = validated
        .entries
        .iter()
        .find(|entry| entry.ftl_key == "scope-isolated")
        .unwrap();
    assert_eq!(scope_entry.parameters.len(), 1);
    assert_eq!(scope_entry.parameters[0].name, "case");
    assert_eq!(scope_entry.parameters[0].parameter_type, ParamType::String);

    let german_scope = &scope_entry.implementations["de"].pattern;
    match german_scope {
        ValidatedPattern::Compound(elements) => {
            assert_eq!(
                elements,
                &vec![
                    ValidatedElement::Text("Fall ".to_owned()),
                    ValidatedElement::VarRef {
                        parameter_index: 0,
                        name: "case".to_owned(),
                        clever_name: "case".to_owned(),
                        parameter_type: ParamType::String,
                    },
                    ValidatedElement::Text(": der CleverLang-Dienst".to_owned()),
                ]
            );
        }
        other => panic!("expected Compound pattern for scope-isolated, got {other:?}"),
    }

    let code = generate_code(&validated);
    assert!(code.contains("der CleverLang-Dienst"));
    assert!(code.contains("den CleverLang-Dienst"));
    // Unused `[dative]` variant must be completely eliminated at compile time.
    assert!(!code.contains("dem CleverLang-Dienst"));
}

#[test]
fn l2_spec_non_ascii_term_arguments_expand_and_render_in_diagnostics() {
    let config = r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
missing_key_policy = "error"
"#;

    let valid_source = r#"
-brand = { $case ->
    [gen] Genitive
   *[nom] Nominative
}
known = { -brand(case: "gen") }
unknown = { -brand(case: "é你ж😀") }
"#;
    let project = check_loaded_project(&make_loaded_project(config, &[("en", valid_source)]))
        .expect("non-ASCII term argument should expand");
    assert_eq!(find_static_text(&project, "known", "en"), "Genitive");
    assert_eq!(find_static_text(&project, "unknown", "en"), "Nominative");

    let cycle = "-t = { -t(case: \"ж你\") }\nmsg = { -t(case: \"ж你\") }\n";
    let error = check_loaded_project(&make_loaded_project(config, &[("en", cycle)]))
        .expect_err("term cycle must fail with E3002");
    assert!(
        error
            .errors()
            .any(|diagnostic| diagnostic.code == DiagCode::E3002 && diagnostic.message.contains("ж你")),
        "{error:?}"
    );
}

#[test]
fn l2_spec_term_attribute_selectors_eliminate_dead_branches() {
    let config = r#"
[i18n]
default_locale = "en"
locales = ["en", "de"]
locales_dir = "locales"
missing_key_policy = "error"

[codegen]
package = "spec.term_attr"
output = "l10n.clvr"
"#;

    let english = r#"
-brand = Aurora
    .gender = neuter
    .region-gender = { $dialect ->
        [at] masculine
       *[de] feminine
    }
with-article = { -brand.gender ->
    [masculine] der { -brand }
    [feminine] die { -brand }
   *[neuter] das { -brand }
}
with-dialect-article = { -brand.region-gender(dialect: "at") ->
    [masculine] der { -brand }
   *[feminine] die { -brand }
}
"#;

    let german = r#"
-brand = Aurora
    .gender = feminine
    .region-gender = { $dialect ->
        [at] masculine
       *[de] feminine
    }
with-article = { -brand.gender ->
    [masculine] der { -brand }
    [feminine] die { -brand }
   *[neuter] das { -brand }
}
with-dialect-article = { -brand.region-gender(dialect: "at") ->
    [masculine] der { -brand }
   *[feminine] die { -brand }
}
"#;

    let loaded = make_loaded_project(config, &[("en", english), ("de", german)]);
    let validated =
        check_loaded_project(&loaded).expect("term attribute selectors should validate");

    assert_eq!(
        find_static_text(&validated, "with-article", "en"),
        "das Aurora"
    );
    assert_eq!(
        find_static_text(&validated, "with-article", "de"),
        "die Aurora"
    );
    assert_eq!(
        find_static_text(&validated, "with-dialect-article", "en"),
        "der Aurora"
    );
    assert_eq!(
        find_static_text(&validated, "with-dialect-article", "de"),
        "der Aurora"
    );

    let code = generate_code(&validated);
    assert!(code.contains("\"das Aurora\""));
    assert!(code.contains("\"die Aurora\""));
    assert!(code.contains("\"der Aurora\""));
    // No dead selector branch remains: both entries compile to pure `when (this)` static returns.
    assert!(!code.contains("masculine"));
    assert!(!code.contains("feminine"));
    assert!(!code.contains("neuter"));
}

#[test]
fn l2_spec_acyclic_message_and_attribute_refs_with_bidi_isolation() {
    let ftl = r#"
-brand = CleverLang
base-title = Sync Engine
status-card =
    .ready = Ready
    .detail = { $count ->
        [one] 1 file
       *[other] { $count } files
    }
banner-msg-ref = { -brand }: { status-card.ready }
banner-single-alias = { base-title }
activity-mid = { $user } synced { status-card.detail }
activity-top = Log: { activity-mid }
"#;

    // Case A: `use_isolating = true`
    let isolating_config = r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
use_isolating = true
missing_key_policy = "error"

[codegen]
package = "spec.refs.iso"
output = "l10n.clvr"
"#;
    let loaded_isolating = make_loaded_project(isolating_config, &[("en", ftl)]);
    let validated_isolating =
        check_loaded_project(&loaded_isolating).expect("isolating refs should validate");

    // 1. Term `{ -brand }` has ZERO FSI/PDI, while compound message attribute ref `{ status-card.ready }`
    //    IS wrapped in FSI (\u{2068}) / PDI (\u{2069}).
    assert_eq!(
        find_static_text(&validated_isolating, "banner-msg-ref", "en"),
        "CleverLang: \u{2068}Ready\u{2069}"
    );
    // 2. Single-placeable alias `{ base-title }` is NOT wrapped in FSI/PDI.
    assert_eq!(
        find_static_text(&validated_isolating, "banner-single-alias", "en"),
        "Sync Engine"
    );
    // 3. Transitive parameter propagation: `activity-top` inherits `($user: String, $count: I64)`.
    let top_entry = validated_isolating
        .entries
        .iter()
        .find(|entry| entry.ftl_key == "activity-top")
        .unwrap();
    let parameter_summary: Vec<(&str, ParamType)> = top_entry
        .parameters
        .iter()
        .map(|parameter| (parameter.name.as_str(), parameter.parameter_type))
        .collect();
    assert_eq!(
        parameter_summary,
        vec![("user", ParamType::String), ("count", ParamType::I64)]
    );
    let isolating_code = generate_code(&validated_isolating);
    assert!(isolating_code.contains("isolated {"));
    assert!(!isolating_code.contains("appendFsi("));
    assert!(!isolating_code.contains("appendPdi("));

    // Case B: `use_isolating = false`
    let non_isolating_config = r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
use_isolating = false
missing_key_policy = "error"

[codegen]
package = "spec.refs.noiso"
output = "l10n.clvr"
"#;
    let loaded_non_isolating = make_loaded_project(non_isolating_config, &[("en", ftl)]);
    let validated_non_isolating =
        check_loaded_project(&loaded_non_isolating).expect("non-isolating refs should validate");
    assert_eq!(
        find_static_text(&validated_non_isolating, "banner-msg-ref", "en"),
        "CleverLang: Ready"
    );
    let non_isolating_code = generate_code(&validated_non_isolating);
    assert!(!non_isolating_code.contains("isolated {"));
    assert!(!non_isolating_code.contains("addIsolated"));
    assert!(!non_isolating_code.contains("appendFsi("));
    assert!(!non_isolating_code.contains("appendPdi("));
    assert!(!non_isolating_code.contains("appendIsolated"));
    assert!(!non_isolating_code.contains('\u{2068}'));
    assert!(!non_isolating_code.contains('\u{2069}'));
}

#[test]
fn l2_spec_cycle_detection_and_expansion_depth_limit() {
    let config = r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
missing_key_policy = "error"
"#;

    // 1. Mutual message cycle: a -> b -> a
    {
        let loaded = make_loaded_project(config, &[("en", "a = { b }\nb = { a }\n")]);
        let error = check_loaded_project(&loaded).expect_err("message cycle must fail with E3002");
        assert!(
            error
                .errors()
                .any(|diagnostic| diagnostic.code == DiagCode::E3002)
        );
    }

    // 2. Message <-> own attribute cycle: a -> a.sub -> a
    {
        let loaded = make_loaded_project(config, &[("en", "a = { a.sub }\n    .sub = { a }\n")]);
        let error = check_loaded_project(&loaded)
            .expect_err("message-attribute cycle must fail with E3002");
        assert!(
            error
                .errors()
                .any(|diagnostic| diagnostic.code == DiagCode::E3002)
        );
    }

    // 3. Term cycle: -t1 -> -t2 -> -t1
    {
        let loaded = make_loaded_project(
            config,
            &[("en", "-t1 = { -t2 }\n-t2 = { -t1 }\nmsg = { -t1 }\n")],
        );
        let error = check_loaded_project(&loaded).expect_err("term cycle must fail with E3002");
        assert!(
            error
                .errors()
                .any(|diagnostic| diagnostic.code == DiagCode::E3002)
        );
    }

    // 4. Parameterized term self-cycle: -loop -> -loop(k: "a") -> -loop(k: "a")
    {
        let loaded = make_loaded_project(
            config,
            &[(
                "en",
                "-loop = { $k ->\n    [a] { -loop(k: \"a\") }\n   *[b] { -loop(k: \"a\") }\n}\nmsg = { -loop }\n",
            )],
        );
        let error = check_loaded_project(&loaded)
            .expect_err("parameterized term cycle must fail with E3002");
        assert!(
            error
                .errors()
                .any(|diagnostic| diagnostic.code == DiagCode::E3002)
        );
    }

    // 5. Acyclic reference chain exceeding expansion depth (> 32 hops) -> E3007
    {
        let mut chain = String::from("m0 = leaf\n");
        for i in 1..=36 {
            chain.push_str(&format!("m{i} = {{ m{} }}\n", i - 1));
        }
        let loaded = make_loaded_project(config, &[("en", &chain)]);
        let error = check_loaded_project(&loaded)
            .expect_err("excessive expansion depth must fail with E3007");
        assert!(
            error
                .errors()
                .any(|diagnostic| diagnostic.code == DiagCode::E3007)
        );
    }

    // 6. Select nesting depth exceeding MAX_SELECT_DEPTH (16) -> E3007
    {
        let mut deeply_nested = String::from("deep = ");
        for i in 0..=17 {
            deeply_nested.push_str(&format!("{{ $k{i} ->\n   *[a] "));
        }
        deeply_nested.push_str("leaf");
        for _ in 0..=17 {
            deeply_nested.push_str("\n}");
        }
        deeply_nested.push('\n');
        let error = parse_ftl(&deeply_nested, None)
            .expect_err("excessive select nesting depth must fail with E3007");
        assert!(
            error
                .errors()
                .any(|diagnostic| diagnostic.code == DiagCode::E3007)
        );
    }
}

#[test]
fn l2_spec_multiline_indentation_blank_lines_and_unicode_escapes() {
    let config = r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
missing_key_policy = "error"

[codegen]
package = "spec.multiline"
output = "l10n.clvr"
"#;

    let ftl = r#"
multiline-indented =
    First line
      Indented line

    After blank line

escapes = { "Quote: \" Backslash: \\ BMP: \u0041 Rocket: \U01F680" }
"#;

    let loaded = make_loaded_project(config, &[("en", ftl)]);
    let validated = check_loaded_project(&loaded)
        .expect("multiline indentation and unicode escapes should validate");

    assert_eq!(
        find_static_text(&validated, "multiline-indented", "en"),
        "First line\n  Indented line\n\nAfter blank line"
    );
    assert_eq!(
        find_static_text(&validated, "escapes", "en"),
        "Quote: \" Backslash: \\ BMP: A Rocket: 🚀"
    );

    let code = generate_code(&validated);
    assert!(code.contains("First line\\n  Indented line\\n\\nAfter blank line"));
    assert!(code.contains("Rocket: 🚀"));
}

#[test]
fn l2_spec_missing_references_report_e3001() {
    let config = r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
missing_key_policy = "error"
"#;

    let cases: &[(&str, &str, &str)] = &[
        (
            "unknown message reference",
            "entry = { missing }\n",
            "missing",
        ),
        (
            "unknown message attribute reference",
            "msg = Base\n    .known = Known\nentry = { msg.missing }\n",
            "msg.missing",
        ),
        (
            "attribute-only message referenced without attribute",
            "attr-only =\n    .label = Only Label\nentry = { attr-only }\n",
            "attr-only",
        ),
        (
            "unknown term reference",
            "entry = { -missing }\n",
            "-missing",
        ),
        (
            "unknown term attribute in selector",
            "-brand = CleverSync\n    .gender = neuter\nentry = { -brand.missing ->\n    [a] A\n   *[b] B\n}\n",
            "-brand.missing",
        ),
    ];

    for (label, ftl, expected_substring) in cases {
        let loaded = make_loaded_project(config, &[("en", ftl)]);
        let error = match check_loaded_project(&loaded) {
            Ok(_) => panic!("case `{label}` must fail with E3001"),
            Err(diagnostics) => diagnostics,
        };
        let codes: BTreeSet<DiagCode> = error
            .errors()
            .map(|diagnostic| diagnostic.code)
            .collect();
        assert_eq!(
            codes,
            BTreeSet::from([DiagCode::E3001]),
            "case `{label}` must emit only E3001, got:\n{}",
            error.render_all()
        );
        assert!(
            error
                .errors()
                .any(|diagnostic| diagnostic.message.contains(expected_substring)),
            "case `{label}` diagnostic should mention `{expected_substring}`, got:\n{}",
            error.render_all()
        );
        assert!(
            error.errors().all(|diagnostic| diagnostic.span.is_some()),
            "case `{label}` diagnostic should carry a source span"
        );
    }
}

#[test]
fn l2_spec_nested_selects_validate_and_generate_cleanly() {
    let config = r#"
[i18n]
default_locale = "en"
locales = ["en", "ru"]
locales_dir = "locales"
use_isolating = true
missing_key_policy = "error"

[codegen]
package = "spec.nested"
output = "l10n.clvr"
"#;

    let english = r#"
-brand = CleverSync
    .gender = neuter

# 2-level nested select: Enum ($gender) -> Plural ($count with exact [0]/[1] + CLDR categories)
shared-summary = { $gender ->
    [female] { $count ->
        [0] { $user } shared no files.
        [1] { $user } shared her file.
       *[other] { $user } shared her { $count } files.
    }
    [male] { $count ->
        [0] { $user } shared no files.
        [1] { $user } shared his file.
       *[other] { $user } shared his { $count } files.
    }
   *[other] { $count ->
        [0] { $user } shared no files.
        [one] { $user } shared their file.
       *[other] { $user } shared their { $count } files.
    }
}

# 3-level nested select: Enum ($role) -> String ($channel) -> Plural ($count) + constant term-attr folding
# @param channel: String
alert-dispatch = { $role ->
    [admin] { $channel ->
        [email] { $count ->
            [0] Admin email via { -brand.gender ->
                [masculine] der { -brand }
                [feminine] die { -brand }
               *[neuter] { -brand }
            }: no alerts
            [1] Admin email via { -brand }: 1 alert
           *[other] Admin email via { -brand }: { $count } alerts
        }
       *[push] { $count ->
            [0] Admin push: no alerts
           *[other] Admin push: { $count } alerts
        }
    }
   *[member] { $channel ->
        [email] { $count ->
            [one] Member email: 1 alert
           *[other] Member email: { $count } alerts
        }
       *[push] { $count ->
            [one] Member push: 1 alert
           *[other] Member push: { $count } alerts
        }
    }
}
"#;

    let russian = r#"
-brand = Служба CleverSync
    .gender = feminine

# Cross-locale unification: `ru` uses Slavic cardinal categories (`one`/`few`/`many`/`other`)
# plus exact `[0]`/`[1]` overrides and omits `[male]` (falling back to `*other`) while still
# unifying `$gender` (Enum), `$count` (I64), and `$user` (String) with `en`.
shared-summary = { $gender ->
    [female] { $count ->
        [0] { $user } не отправила файлов.
        [1] { $user } отправила один файл.
        [one] { $user } отправила { $count } файл.
        [few] { $user } отправила { $count } файла.
        [many] { $user } отправила { $count } файлов.
       *[other] { $user } отправила { $count } файлов.
    }
   *[other] { $count ->
        [0] { $user } не отправили файлов.
        [one] { $user } отправили { $count } файл.
        [few] { $user } отправили { $count } файла.
        [many] { $user } отправили { $count } файлов.
       *[other] { $user } отправили { $count } файлов.
    }
}

# @param channel: String
alert-dispatch = { $role ->
    [admin] { $channel ->
        [email] { $count ->
            [0] Админ email через { -brand.gender ->
                [masculine] он { -brand }
                [feminine] она { -brand }
               *[neuter] оно { -brand }
            }: нет уведомлений
            [1] Админ email: 1 уведомление
            [one] Админ email: { $count } уведомление
            [few] Админ email: { $count } уведомления
           *[many] Админ email: { $count } уведомлений
        }
       *[push] { $count ->
            [0] Админ push: нет уведомлений
            [one] Админ push: { $count } уведомление
            [few] Админ push: { $count } уведомления
           *[many] Админ push: { $count } уведомлений
        }
    }
   *[member] { $channel ->
        [email] { $count ->
            [one] Участник email: { $count } уведомление
            [few] Участник email: { $count } уведомления
           *[many] Участник email: { $count } уведомлений
        }
       *[push] { $count ->
            [one] Участник push: { $count } уведомление
            [few] Участник push: { $count } уведомления
           *[many] Участник push: { $count } уведомлений
        }
    }
}
"#;

    let loaded = make_loaded_project(config, &[("en", english), ("ru", russian)]);
    let validated = check_loaded_project(&loaded)
        .expect("2-level and 3-level nested selects across locales should validate cleanly");

    // Verify cross-locale parameter type unification for 2-level nested select.
    let shared_entry = validated
        .entries
        .iter()
        .find(|entry| entry.ftl_key == "shared-summary")
        .expect("shared-summary entry");
    let shared_parameters: BTreeMap<&str, ParamType> = shared_entry
        .parameters
        .iter()
        .map(|parameter| (parameter.name.as_str(), parameter.parameter_type))
        .collect();
    assert_eq!(shared_parameters.len(), 3);
    let shared_gender_enum = match shared_parameters["gender"] {
        ParamType::Enum(id) => &validated.enums[id.0],
        other => panic!("expected Enum for $gender, got {other:?}"),
    };
    let gender_keys: Vec<&str> = shared_gender_enum
        .variants
        .iter()
        .map(|variant| variant.ftl_key.as_str())
        .collect();
    assert_eq!(gender_keys, vec!["female", "male", "other"]);
    assert_eq!(shared_parameters["count"], ParamType::I64);
    assert_eq!(shared_parameters["user"], ParamType::String);

    // Verify cross-locale parameter type unification for 3-level nested select.
    let alert_entry = validated
        .entries
        .iter()
        .find(|entry| entry.ftl_key == "alert-dispatch")
        .expect("alert-dispatch entry");
    let alert_parameters: BTreeMap<&str, ParamType> = alert_entry
        .parameters
        .iter()
        .map(|parameter| (parameter.name.as_str(), parameter.parameter_type))
        .collect();
    assert_eq!(alert_parameters.len(), 3);
    let alert_role_enum = match alert_parameters["role"] {
        ParamType::Enum(id) => &validated.enums[id.0],
        other => panic!("expected Enum for $role, got {other:?}"),
    };
    let role_keys: Vec<&str> = alert_role_enum
        .variants
        .iter()
        .map(|variant| variant.ftl_key.as_str())
        .collect();
    assert_eq!(role_keys, vec!["admin", "member"]);
    assert_eq!(alert_parameters["channel"], ParamType::String);
    assert_eq!(alert_parameters["count"], ParamType::I64);

    let code = generate_code(&validated);

    // Generated enums & method signatures for both nested entries.
    assert!(code.contains("enum SharedSummaryGender: U16"));
    assert!(code.contains("enum AlertDispatchRole: U16"));
    assert!(code.contains("impl AppLocale {\n"));
    assert!(code.contains("  fun sharedSummary("));
    assert!(code.contains("  fun alertDispatch("));

    // Nested dispatch constructs: Enum `when`, String `if (channel == "email")`,
    // exact numeric `if (count == 0i64)` / `if (count == 1i64)`, and locale-specific CLDR rules.
    assert!(code.contains("when (gender)"));
    assert!(code.contains("when (role)"));
    assert!(code.contains("if (channel == \"email\")"));
    assert!(code.contains("if (count == 0i64)"));
    assert!(code.contains("else if (count == 1i64)"));
    assert!(code.contains("cardinalEn(pluralOperandsI64(count))"));
    assert!(code.contains("cardinalRu(pluralOperandsI64(count))"));

    // Constant term-attribute selector `-brand.gender` folded cleanly in both locales with zero dead branches.
    assert!(code.contains("Admin email via CleverSync: no alerts"));
    assert!(code.contains("Админ email через она Служба CleverSync: нет уведомлений"));
    assert!(!code.contains("der CleverSync"));
    assert!(!code.contains("die CleverSync"));
    assert!(!code.contains("он Служба CleverSync"));
    assert!(!code.contains("оно Служба CleverSync"));
}

#[test]
fn lowering_diagnostics_follow_configured_locale_order() {
    let build_config = |locale_enum: &str, locales: &str| {
        format!(
            "[i18n]\ndefault_locale = \"en\"\nlocales = {locales}\n\n[codegen]\nlocale_enum = \"{locale_enum}\"\n"
        )
    };
    let collect_codes = |loaded: &LoadedProject| -> Vec<String> {
        check_loaded_project(loaded)
            .expect_err("project must fail")
            .into_vec()
            .iter()
            .map(|diagnostic| {
                let file = diagnostic
                    .file
                    .as_ref()
                    .map(|path| path.display().to_string());
                format!("{} {}", diagnostic.code.as_str(), file.unwrap_or_default())
            })
            .collect()
    };

    // `sources_by_locale` iterates ar, de, en, ru; `fr` has no sources at all.
    let sources = [
        ("ar", "a = { $unterminated\n"),
        ("de", "a = A\n"),
        ("en", "a = A\na = B\nb = { $unterminated\n"),
        ("ru", "a = A\na = B\n"),
    ];
    let locales = r#"["ru", "fr", "en", "de", "ar"]"#;

    let loaded = make_loaded_project(&build_config("AppLocale", locales), &sources);
    let lowering = [
        "E3004 locales/ru/main.ftl",
        "E1005 clever-i18n.toml",
        "E2001 locales/en/main.ftl",
        "E3004 locales/en/main.ftl",
        "E2001 locales/ar/main.ftl",
    ];
    assert_eq!(collect_codes(&loaded), lowering);

    // Codegen config errors come first, and do not hide the lowering errors.
    let bad_enum = make_loaded_project(&build_config("not_pascal", locales), &sources);
    let mut expected = vec!["E5002 clever-i18n.toml"];
    expected.extend(lowering);
    assert_eq!(collect_codes(&bad_enum), expected);

    // Locale graph errors stop during project loading, before any source is discovered or lowered.
    let bad_graph_config = format!(
        "[i18n]\ndefault_locale = \"es\"\nlocales = {locales}\n\n[codegen]\nlocale_enum = \"AppLocale\"\n"
    );
    let bad_graph_codes: Vec<String> = clever_i18n_core::load_project_sources_from_str(
        Path::new("clever-i18n.toml"),
        &bad_graph_config,
    )
    .expect_err("invalid locale graph must fail before discovery/lowering")
    .into_vec()
    .iter()
    .map(|diagnostic| {
        let file = diagnostic
            .file
            .as_ref()
            .map(|path| path.display().to_string());
        format!("{} {}", diagnostic.code.as_str(), file.unwrap_or_default())
    })
    .collect();
    assert_eq!(bad_graph_codes, ["E1003 clever-i18n.toml"]);
}

#[test]
fn expansion_diagnostics_need_every_locale_to_lower() {
    // `de-AT` falls back to `de`, then `en`; `fr` and `de-AT` are nobody's fallback.
    let config = r#"
[i18n]
default_locale = "en"
locales = ["fr", "de-AT", "en", "de"]
missing_key_policy = "fallback"
"#;
    let collect_codes = |sources: &[(&str, &str)]| -> Vec<String> {
        check_loaded_project(&make_loaded_project(config, sources))
            .expect_err("project must fail")
            .into_vec()
            .iter()
            .map(|diagnostic| {
                let file = diagnostic
                    .file
                    .as_ref()
                    .map(|path| path.display().to_string());
                format!("{} {}", diagnostic.code.as_str(), file.unwrap_or_default())
            })
            .collect()
    };

    let french = ("fr", "a = { -missing }\n");
    let austrian_german = ("de-AT", "b = { -gone }\n");
    let english = ("en", "a = A\nb = B\n");
    assert_eq!(
        collect_codes(&[french, austrian_german, english, ("de", "a = A\nb = B\n")]),
        ["E3001 locales/fr/main.ftl", "E3001 locales/de-AT/main.ftl"]
    );

    // A syntax error in any locale, whether or not it is a fallback, hides all expansion errors.
    let broken = "a = { $unterminated\n";
    assert_eq!(
        collect_codes(&[french, austrian_german, english, ("de", broken)]),
        ["E2001 locales/de/main.ftl"]
    );
    assert_eq!(
        collect_codes(&[french, ("de-AT", broken), english, ("de", "a = A\na = B\n")]),
        ["E2001 locales/de-AT/main.ftl", "E3004 locales/de/main.ftl"]
    );
}

#[test]
fn errors_found_before_type_checking_fail_a_project_of_valid_entries() {
    let config = "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\", \"de\"]\n\
                  missing_key_policy = \"fallback\"\n";
    let collect_codes = |english: &str, german: &str| -> Vec<&'static str> {
        check_loaded_project(&make_loaded_project(
            config,
            &[("en", english), ("de", german)],
        ))
        .expect_err("project must fail")
        .into_vec()
        .iter()
        .map(|diagnostic| diagnostic.code.as_str())
        .collect()
    };
    assert_eq!(collect_codes("a = A\n", "a = A\norphan = B\n"), ["E4002"]);
    assert_eq!(collect_codes("a-b = A\na_b = B\n", ""), ["E5001"]);
}

#[test]
fn term_references_resolve_through_intermediate_fallback_locales() {
    let english = ("en", "-brand = EN\na = { -brand }\n");
    let german = ("de", "-brand = DE\na = { -brand }\n");
    let austrian_german = ("de-AT", "a = AT { -brand }\n");
    let french = ("fr", "a = FR { -brand }\n");

    // `de-AT` falls back to `de` before `en`, wherever `de` is listed.
    for locales in [r#"["en", "de", "de-AT"]"#, r#"["de-AT", "en", "de"]"#] {
        let config = format!("[i18n]\ndefault_locale = \"en\"\nlocales = {locales}\n");
        let project = check_loaded_project(&make_loaded_project(
            &config,
            &[english, german, austrian_german],
        ))
        .expect("project must validate");
        assert_eq!(find_static_text(&project, "a", "de-AT"), "AT DE");
    }

    // `fr` -> `de-AT` -> `de`: neither `fr` nor `de-AT` defines the term.
    let config = r#"
[i18n]
default_locale = "en"
locales = ["fr", "de-AT", "en", "de"]

[fallbacks]
fr = ["de-AT", "de"]
"#;
    let project = check_loaded_project(&make_loaded_project(
        config,
        &[english, german, austrian_german, french],
    ))
    .expect("project must validate");
    assert_eq!(find_static_text(&project, "a", "fr"), "FR DE");
}

#[test]
fn every_reference_to_a_message_shares_one_helper() {
    let config = r#"
[i18n]
default_locale = "en"
locales = ["en", "de"]
use_isolating = true
"#;
    let ftl = "\
base = { $n ->
    [one] only-one
   *[other] { NUMBER($n) } many
}
twice = { base } and { base }
alone = { base }
";
    let loaded = make_loaded_project(config, &[("en", ftl), ("de", ftl)]);
    let code = generate_code(&check_loaded_project(&loaded).expect("project must validate"));
    // One private helper per locale, shared by `base`, `alone`, and both references in `twice`.
    assert_eq!(code.matches("only-one").count(), 2);
    assert_eq!(code.matches(" many").count(), 2);
}

#[test]
fn formatter_type_parameter_avoids_every_type_name() {
    let generate_for_enum = |locale_enum: &str| {
        let config = format!(
            "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\"]\n\n[codegen]\nlocale_enum = \"{locale_enum}\"\n"
        );
        // The later message's enum has the shortest possible name of this form.
        let source = "total = { NUMBER($n) }\nf = { $mt ->\n    [a] A\n   *[b] B\n}\n";
        let loaded = make_loaded_project(&config, &[("en", source)]);
        generate_code(&check_loaded_project(&loaded).expect("valid project"))
    };

    let default = generate_for_enum("AppLocale");
    assert!(default.contains("enum FMt: U16 {"));
    assert!(default.contains("fun <F: L10nFormatter> total("));
    assert!(generate_for_enum("F").contains("fun <Fmt: L10nFormatter> total("));
    assert!(generate_for_enum("Fmt").contains("fun <F: L10nFormatter> total("));
}

/// Methods are generated while later entries are still unchecked, so an error must discard them
/// and must not hide the errors of the entries after it.
#[test]
fn invalid_entries_between_valid_ones_are_all_reported() {
    let config = "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\", \"de\"]\n";
    let english =
        "a = { $x }\nb = { $x }\nc = C\nd = { $y }\ne = { $n ->\n    [one] 1\n   *[other] 2\n}\n";
    let german = "a = { $x }\nb = B\nd = D\ne = { $n ->\n    [one] 1\n   *[other] 2\n}\n";
    let diagnostics = check_loaded_project(&make_loaded_project(
        config,
        &[("en", english), ("de", german)],
    ))
    .expect_err("project must fail")
    .into_vec();
    let found: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code.as_str(),
                diagnostic.span.map(|span| span.line),
            )
        })
        .collect();
    assert_eq!(found, [("E4003", Some(2)), ("E4003", Some(3))]);
}

#[test]
fn adjacent_static_text_is_joined_across_references() {
    let config = r#"
[i18n]
default_locale = "en"
locales = ["en"]
use_isolating = false
"#;
    let ftl = "\
-t = Té{ $c }
word = wörd
empty = { \"\" }
all = a{ \"b\" }{ 1 }{ -t(c: \"ж\") }{ empty }{ word }.
mixed = { \"\" }<{ word }{ $x }{ empty }{ $y }{ -t(c: 2) }{ word }>
again = { mixed }{ all }
";
    let validated = check_loaded_project(&make_loaded_project(config, &[("en", ftl)]))
        .expect("project must validate");
    assert_eq!(find_static_text(&validated, "empty", "en"), "");
    assert_eq!(find_static_text(&validated, "all", "en"), "ab1Téжwörd.");

    // `None` stands for a variable or dynamic message call.
    let pieces = |key: &str| -> Vec<Option<String>> {
        let entry = validated
            .entries
            .iter()
            .find(|entry| entry.ftl_key == key)
            .unwrap();
        match &entry.implementations["en"].pattern {
            ValidatedPattern::Compound(elements) => elements
                .iter()
                .map(|element| match element {
                    ValidatedElement::Text(text) => Some(text.clone()),
                    _ => None,
                })
                .collect(),
            other => panic!("expected Compound pattern for `{key}`, got {other:?}"),
        }
    };
    let some_text = |value: &str| Some(value.to_owned());
    assert_eq!(
        pieces("mixed"),
        [some_text("<wörd"), None, None, some_text("Té2wörd>")]
    );
    // `mixed` is dynamic so `again` calls it instead of inlining it, while static `all` is joined.
    assert_eq!(pieces("again"), [None, some_text("ab1Téжwörd.")]);
}

#[test]
fn unreferenced_doubling_term_chain_stays_linear_and_checks_depth() {
    let config = "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\"]\n";
    let mut valid_ftl = String::from("-t0 = abcd\n");
    for i in 1..=25 {
        let previous = i - 1;
        valid_ftl.push_str(&format!("-t{i} = {{ -t{previous} }}{{ -t{previous} }}\n"));
    }
    valid_ftl.push_str("ok = hello\n");
    let validated = check_loaded_project(&make_loaded_project(config, &[("en", &valid_ftl)]))
        .expect("unreferenced doubling term chain within depth limit must succeed");
    assert_eq!(find_static_text(&validated, "ok", "en"), "hello");

    let mut deep_ftl = String::from("-t0 = abcd\n");
    for i in 1..=35 {
        let previous = i - 1;
        deep_ftl.push_str(&format!("-t{i} = {{ -t{previous} }}{{ -t{previous} }}\n"));
    }
    deep_ftl.push_str("ok = hello\n");
    let error = check_loaded_project(&make_loaded_project(config, &[("en", &deep_ftl)]))
        .expect_err("unreferenced term chain past depth limit must fail with E3007");
    assert!(
        error
            .errors()
            .any(|diagnostic| diagnostic.code == DiagCode::E3007)
    );
}

/// `count` placeables, each a string literal.
fn literal_placeables(count: usize) -> String {
    "{ \"a\" }".repeat(count)
}

/// Keys of the entries reported for having more than Fluent's `MAX_PLACEABLES` (100), with any
/// other diagnostic failing the test.
fn too_many_placeables(ftl: &str) -> Vec<String> {
    let config = "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\"]\n";
    let Err(error) = check_loaded_project(&make_loaded_project(config, &[("en", ftl)])) else {
        return Vec::new();
    };
    error
        .into_vec()
        .iter()
        .map(|diagnostic| {
            assert_eq!(
                diagnostic.code,
                DiagCode::E3007,
                "unexpected diagnostic: {diagnostic:?}"
            );
            assert!(
                diagnostic
                    .message
                    .contains("more than 100 in one message (Fluent's MAX_PLACEABLES)"),
                "unexpected E3007: {}",
                diagnostic.message
            );
            diagnostic
                .message
                .split('`')
                .nth(1)
                .expect("entry key")
                .to_owned()
        })
        .collect()
}

#[test]
fn placeables_are_limited_like_fluent_max_placeables() {
    let placeables = literal_placeables;
    // Exactly 100 placeables is fine; the 101st is not. A message and each of its attributes are
    // formatted on their own, so each has the whole limit.
    let ftl = format!(
        "ok = {}\n    .attr = {}\nbad = {}\n",
        placeables(100),
        placeables(100),
        placeables(101)
    );
    assert_eq!(too_many_placeables(&ftl), ["bad"]);
    let ftl = format!(
        "m = x\n    .ok = {}\n    .bad = {}\n",
        placeables(100),
        placeables(101)
    );
    assert_eq!(too_many_placeables(&ftl), ["m.bad"]);

    // A nested placeable is one placeable; a select, variable, number or reference is one too.
    let ftl = format!(
        "ok = {}\nbad = {}{{ {{ $x }} }}\nmixed = {{ $x }}{{ 5 }}{{ -t }}{{ m }}{{ $s ->\n   *[a] a\n}}{}\n-t = t\nm = m\n",
        "{ { \"a\" } }".repeat(100),
        "{ { \"a\" } }".repeat(100),
        placeables(95),
    );
    assert_eq!(too_many_placeables(&ftl), ["bad"]);
    let ftl = format!(
        "mixed = {{ $x }}{{ 5 }}{{ -t }}{{ m }}{{ $s ->\n   *[a] a\n}}{}\n-t = t\nm = m\n",
        placeables(96)
    );
    assert_eq!(too_many_placeables(&ftl), ["mixed"]);

    // A select on a run-time value costs its costliest variant, not the sum of its variants.
    let ftl = format!(
        "ok = {{ $x ->\n    [a] {}\n   *[b] {}\n}}\nbad = {{ $x ->\n    [a] {}\n   *[b] x\n}}\n",
        placeables(99),
        placeables(99),
        placeables(100),
    );
    assert_eq!(too_many_placeables(&ftl), ["bad"]);
    // Selects in sequence add up along the costliest path.
    let ftl = format!(
        "ok = {{ $x ->\n    [a] {}\n   *[b] x\n}}{{ $y ->\n    [a] {}\n   *[b] x\n}}\nbad = {{ $x ->\n    [a] {}\n   *[b] x\n}}{{ $y ->\n    [a] {}\n   *[b] x\n}}\n",
        placeables(49),
        placeables(49),
        placeables(49),
        placeables(50),
    );
    assert_eq!(too_many_placeables(&ftl), ["bad"]);

    // A term's select decided at compile time counts only the chosen variant; a term attribute
    // used as a selector counts its own placeables.
    let ftl = format!(
        "-t = {{ $case ->\n    [gen] {}\n   *[nom] {}\n}}\n-g = g\n    .gender = {{ \"masc\" }}\nok = {{ -t(case: \"gen\") }}\nbad = {{ -t }}\nattr-ok = {{ -g.gender ->\n    [masc] {}\n   *[other] x\n}}\nattr-bad = {{ -g.gender ->\n    [masc] {}\n   *[other] x\n}}\n",
        placeables(98),
        placeables(99),
        placeables(98),
        placeables(99),
    );
    assert_eq!(too_many_placeables(&ftl), ["bad", "attr-bad"]);

    // References add the placeables of what they reference, however deeply nested.
    let ftl = format!(
        "-t10 = {}\n-t20 = {{ -t10 }}{}\nm30 = {{ -t20 }}{}\nok = {{ m30 }}{}\nbad = {{ m30 }}{}\nref-bad = {{ ok }}\n",
        placeables(10),
        placeables(9),
        placeables(9),
        placeables(69),
        placeables(70),
    );
    assert_eq!(too_many_placeables(&ftl), ["bad", "ref-bad"]);

    // Fluent never formats a term by itself.
    let ftl = format!("-unused = {}\nok = x\n", placeables(500));
    assert_eq!(too_many_placeables(&ftl), Vec::<String>::new());
}

#[test]
fn long_text_shared_between_entries_keeps_its_content() {
    let config = "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\"]\nuse_isolating = false\n";
    let first_text = "x".repeat(100);
    let second_text = "y".repeat(100);
    // `b` finds the text of `a`, the last in the arena, through `-t`; freeing `-t`'s expansion
    // must not free it. `-u` is freed after its one use, and `e` then finds `-c`'s text again.
    let ftl = format!(
        "a = {first_text}\n-t = {first_text}\nb = {{ -t }}\nc = {second_text}\n-u = {second_text}{second_text}\nd = {{ -u }}\n-c = {{ -t }}\ne = {{ -c }}{{ -c }}\nf = {first_text}{{ $v }}{first_text}\n"
    );
    let validated = check_loaded_project(&make_loaded_project(config, &[("en", &ftl)]))
        .expect("project must validate");
    assert_eq!(find_static_text(&validated, "a", "en"), first_text);
    assert_eq!(find_static_text(&validated, "b", "en"), first_text);
    assert_eq!(find_static_text(&validated, "c", "en"), second_text);
    assert_eq!(
        find_static_text(&validated, "d", "en"),
        format!("{second_text}{second_text}")
    );
    assert_eq!(
        find_static_text(&validated, "e", "en"),
        format!("{first_text}{first_text}")
    );
    let entry = validated
        .entries
        .iter()
        .find(|entry| entry.ftl_key == "f")
        .unwrap();
    match &entry.implementations["en"].pattern {
        ValidatedPattern::Compound(elements) => {
            assert!(matches!(&elements[0], ValidatedElement::Text(text) if *text == first_text));
            assert!(matches!(&elements[2], ValidatedElement::Text(text) if *text == first_text));
        }
        other => panic!("expected Compound pattern, got {other:?}"),
    }
}

#[test]
fn checking_a_long_multiline_message_takes_linear_time() {
    // Lowering once recomputed the escaped length of a whole run of text lines for each line, which
    // took 26 s for these 40,000 lines; linear lowering takes milliseconds.
    let config = "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\"]\n";
    let mut ftl = String::from("m =\n");
    for i in 0..40_000 {
        ftl.push_str(&format!(
            "    line {i} of a long multiline message, with some \"quoted\" text\n"
        ));
    }
    let project = make_loaded_project(config, &[("en", &ftl)]);
    let start = std::time::Instant::now();
    check_loaded_project(&project).expect("project must pass");
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(5),
        "took {elapsed:?}"
    );
}

#[test]
fn reserved_clever_symbols_and_runtime_helpers_emit_e5002() {
    let default_config = "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\"]\n";
    let assert_e5002 = |config: &str, english: &str, label: &str| {
        let diagnostics = check_loaded_project(&make_loaded_project(config, &[("en", english)]))
            .expect_err(&format!("{label} must fail with E5002"))
            .into_vec();
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.code)
                .collect::<Vec<_>>(),
            vec![DiagCode::E5002],
            "{label} diagnostics: {diagnostics:?}"
        );
    };

    // Runtime helper shadowing (`buildString`)
    assert_e5002(
        default_config,
        "greeting = Hello { $build-string }\n",
        "$build-string parameter",
    );
    assert_e5002(
        default_config,
        "greeting = Hello { $buildString }\n",
        "$buildString parameter",
    );

    // Built-in / derived CleverLang enum methods (`copy`, `discriminant`, `eq`, `fromDiscriminant`, `share`, `show`) & `this`
    assert_e5002(default_config, "copy = Copy\n", "copy message");
    assert_e5002(
        default_config,
        "discriminant = Discriminant\n",
        "discriminant message",
    );
    assert_e5002(default_config, "eq = Equal\n", "eq message");
    assert_e5002(
        default_config,
        "from-discriminant = FromDiscriminant\n",
        "from-discriminant message",
    );
    assert_e5002(default_config, "share = Share\n", "share message");
    assert_e5002(default_config, "show = Show\n", "show message");
    assert_e5002(default_config, "this = This\n", "this message");

    // Reserved `this` segment in `codegen.package`
    for bad_package in ["this", "this.i18n", "app.this"] {
        let config = format!(
            "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\"]\n\n[codegen]\npackage = \"{bad_package}\"\n"
        );
        assert_e5002(&config, "hello = Hello\n", bad_package);
    }

    // Built-in / prelude CleverLang type, constructor, trait, and capability names in `codegen.locale_enum`
    for reserved_type in [
        "Secret",
        "Slice",
        "Vec",
        "Map",
        "Set",
        "FastF32",
        "Eq",
        "Show",
        "Ord",
        "Ordering",
        "Io",
        "Fs",
        "Net",
        "Args",
        "Clock",
        "Some",
        "None",
        "Ok",
        "Err",
        "Share",
        "Hash",
        "Arbitrary",
        "Codec",
        "Rng",
        "Jit",
        "Mmio",
        "Task",
        "Channel",
        "Locked",
        "Atomic",
    ] {
        let config = format!(
            "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\"]\n\n[codegen]\nlocale_enum = \"{reserved_type}\"\n"
        );
        assert_e5002(&config, "hello = Hello\n", reserved_type);
    }

    // Contextual CleverLang identifiers must remain valid Fluent message keys.
    let contextual =
        "import = Import\nimpl = Implement\ntrait = Trait\npackage = Package\npublic = Public\n";
    check_loaded_project(&make_loaded_project(default_config, &[("en", contextual)]))
        .expect("contextual identifiers must remain valid message keys");
}
