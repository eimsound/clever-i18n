use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use clever_i18n_core::{
    ProjectSummary, check_project_summary, generate_code, generate_project, generate_project_code,
};

static TEMPORARY_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempPkg {
    directory: PathBuf,
}

impl TempPkg {
    fn new(name: &str) -> Self {
        let id = TEMPORARY_COUNTER.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "clever_i18n_codegen_it_{name}_{}_{}",
            std::process::id(),
            id
        ));
        if directory.exists() {
            let _ = fs::remove_dir_all(&directory);
        }
        fs::create_dir_all(&directory).expect("should create temp CleverLang package directory");
        Self { directory }
    }

    fn path(&self) -> &Path {
        &self.directory
    }

    fn write(&self, relative_path: &str, content: &str) -> PathBuf {
        let full = self.directory.join(relative_path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("should create parent directory");
        }
        fs::write(&full, content).expect("should write test file");
        full
    }
}

impl Drop for TempPkg {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn runtime_pkg_path() -> PathBuf {
    repo_root().join("runtime")
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_variable = std::env::var_os("PATH")?;
    for directory in std::env::split_paths(&path_variable) {
        let candidate = directory.join(binary);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn clever_bin() -> PathBuf {
    if let Ok(path) = std::env::var("CLEVER_BIN")
        && !path.is_empty()
    {
        return PathBuf::from(path);
    }
    if let Some(found) = find_in_path("clever") {
        return found;
    }
    if let Ok(home) = std::env::var("HOME") {
        let home_directory = PathBuf::from(home);
        for relative_path in [".clever/bin/clever", ".local/bin/clever"] {
            let candidate = home_directory.join(relative_path);
            if is_executable_file(&candidate) {
                return candidate;
            }
        }
    }
    PathBuf::from("clever")
}

fn write_clever_toml(package: &TempPkg, package_name: &str, test_name: &str, test_entry: &str) {
    let runtime_path = runtime_pkg_path();
    assert!(
        runtime_path.join("clever.toml").is_file(),
        "expected runtime package at {}",
        runtime_path.display()
    );

    let toml = format!(
        r#"[package]
name = "{package_name}"

[deps]
i18n = {{ path = "{runtime}" }}

[[test]]
name = "{test_name}"
entry = "{test_entry}"
"#,
        runtime = runtime_path.display().to_string().replace('\\', "/"),
    );
    package.write("clever.toml", &toml);
}

fn write_generated_file(output_path: &Path, code: &str) {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent).expect("should create generated output parent directory");
    }
    fs::write(output_path, code).expect("should write generated src/i18n.clvr");
}

fn run_clever(arguments: &[&str], current_directory: &Path) {
    let binary = clever_bin();
    let output = Command::new(&binary)
        .args(arguments)
        .current_dir(current_directory)
        .output()
        .unwrap_or_else(|error| {
            panic!(
                "failed to spawn `{}` {:?}: {error}",
                binary.display(),
                arguments
            )
        });

    if !output.status.success() {
        panic!(
            "`{} {}` failed with status {}\n--- stdout ---\n{}\n--- stderr ---\n{}",
            binary.display(),
            arguments.join(" "),
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
}

fn run_all_clever_checks(package: &TempPkg) {
    run_clever(&["fmt", "--check", "src/i18n.clvr"], package.path());
    run_clever(&["check", "src/i18n.clvr"], package.path());
    run_clever(&["lock", "--accept"], package.path());
    run_clever(&["test-pkg", "."], package.path());
}

const CLEVER_JOIN_HELPERS: &str = r#"fun join2(a: &String, b: &String): String = buildString {
  add(a)
  add(b)
}

fun join3(a: &String, b: &String, c: &String): String = buildString {
  add(a)
  add(b)
  add(c)
}
"#;

const CLEVER_ASSERT_HELPERS: &str = r#"fun assertEqStr(out: &mut Out, actual: &String, expected: &String, label: &Bytes): Bool {
  if (actual != expected) {
    out.println(label)
    out.println(actual.utf8)
    out.println(expected.utf8)
    return false
  }
  true
}

fun assertEqU64(out: &mut Out, actual: U64, expected: U64, label: &Bytes): Bool {
  if (actual != expected) {
    out.println(label)
    return false
  }
  true
}

fun assertBool(out: &mut Out, cond: Bool, label: &Bytes): Bool {
  if (!cond) {
    out.println(label)
    return false
  }
  true
}
"#;

const CLEVER_BIDI_HELPERS: &str = r#"fun countBidiMarker(s: &String, thirdByte: U8): U64 {
  var count = 0u64
  var prev2 = 0u8
  var prev = 0u8
  val bytes = s.utf8
  for (byte in bytes) {
    if (prev2 == 0xE2u8 && prev == 0x81u8 && byte == thirdByte) {
      count = count + 1u64
    }
    prev2 = prev
    prev = byte
  }
  count
}

fun countFsi(s: &String): U64 = countBidiMarker(s, 0xA8u8)

fun countPdi(s: &String): U64 = countBidiMarker(s, 0xA9u8)
"#;

#[test]
fn l2_terms_attributes_and_scope_are_folded_at_generation_time() {
    let package = TempPkg::new("l2_terms");
    write_clever_toml(&package, "demo.terms", "terms", "tests/terms.clvr");

    let config = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en", "de", "ru"]
locales_dir = "locales"

[codegen]
package = "demo.terms"
output = "src/i18n.clvr"
"#,
    );

    package.write(
        "locales/en/main.ftl",
        r#"
-brand = CleverLang
    .gender = masculine

term-default = { -brand }
term-acc = { -brand(case: "accusative") }
term-gen = { -brand(case: "genitive") }
message = { $case } / { -brand }
article = { -brand.gender ->
    [masculine] der { -brand }
   *[feminine] die { -brand }
}
article-at = { -brand.gender(dialect: "at") ->
    [masculine] der { -brand }
   *[feminine] die { -brand }
}
"#,
    );

    package.write(
        "locales/de/main.ftl",
        r#"
-brand = { $case ->
    [accusative] den CleverLang
    [genitive] des CleverLangs
   *[nominative] der CleverLang
}
    .gender = { $dialect ->
        [at] masculine
       *[de] feminine
    }

term-default = { -brand }
term-acc = { -brand(case: "accusative") }
term-gen = { -brand(case: "genitive") }
message = { $case } / { -brand }
article = { -brand.gender ->
    [masculine] der CleverLang
   *[feminine] die App
}
article-at = { -brand.gender(dialect: "at") ->
    [masculine] der CleverLang
   *[feminine] die App
}
"#,
    );

    package.write(
        "locales/ru/main.ftl",
        r#"
-brand = { $case ->
    [accusative] Программу
    [genitive] Программы
   *[nominative] Программа
}
    .gender = feminine

term-default = { -brand }
term-acc = { -brand(case: "accusative") }
term-gen = { -brand(case: "genitive") }
message = { $case } / { -brand }
article = { -brand.gender ->
    [masculine] этот { -brand }
   *[feminine] эта { -brand }
}
article-at = { -brand.gender(dialect: "at") ->
    [masculine] этот { -brand }
   *[feminine] эта { -brand }
}
"#,
    );

    let generated = generate_project(&config).expect("L2 term project should validate");
    for folded in [
        "\"den CleverLang\"",
        "\"des CleverLangs\"",
        "\"Программу\"",
        "\"Программы\"",
        "\"der CleverLang\"",
        "\"die App\"",
        "\"эта Программа\"",
    ] {
        assert!(
            generated.code.contains(folded),
            "expected folded literal {folded} in:\n{}",
            generated.code
        );
    }

    // Dead branches must be folded away completely at generation time.
    assert!(!generated.code.contains("die CleverLang"));
    assert!(!generated.code.contains("этот Программа"));

    // Term parameterization and attribute selection must fold to pure static `when (this)` methods
    // with zero runtime term-dispatch logic; only `message($case)` uses `buildString { ... }`.
    assert!(!generated.code.contains("case =="));
    assert!(!generated.code.contains("dialect =="));
    assert!(generated.code.contains("impl AppLocale {\n"));
    for static_method in ["termDefault", "termAcc", "termGen", "article", "articleAt"] {
        let expected_signature = format!("  fun {static_method}(&this): String = when (this) {{");
        assert!(
            generated.code.contains(&expected_signature),
            "expected static folded method `{expected_signature}` in:\n{}",
            generated.code
        );
    }
    assert_eq!(
        generated.code.matches("buildString {").count(),
        1,
        "only `message` should allocate a StringBuilder via `buildString`"
    );

    write_generated_file(&generated.output_path, &generated.code);

    let test_source = format!(
        r#"import i18n.*
import demo.terms.*

{CLEVER_JOIN_HELPERS}
{CLEVER_ASSERT_HELPERS}
fun main(io: Io): U8 {{
  val en = AppLocale.En
  val de = AppLocale.De
  val ru = AppLocale.Ru

  // English: unparameterized term and static `.gender = masculine`
  if (!assertEqStr(io.out, en.termDefault(), "CleverLang", b"FAIL en.termDefault")) {{ return 1u8 }}
  if (!assertEqStr(io.out, en.termAcc(), "CleverLang", b"FAIL en.termAcc")) {{ return 2u8 }}
  if (!assertEqStr(io.out, en.termGen(), "CleverLang", b"FAIL en.termGen")) {{ return 3u8 }}
  if (!assertEqStr(io.out, en.article(), "der CleverLang", b"FAIL en.article")) {{ return 4u8 }}
  if (!assertEqStr(io.out, en.articleAt(), "der CleverLang", b"FAIL en.articleAt")) {{ return 5u8 }}
  if (
    !assertEqStr(
      io.out,
      en.message("outer"),
      join2(isolate("outer"), " / CleverLang"),
      b"FAIL en.message outer scope"
    )
  ) {{
    return 6u8
  }}

  // German: parameterized term `-brand(case: ...)` & `.gender(dialect: ...)`
  if (!assertEqStr(io.out, de.termDefault(), "der CleverLang", b"FAIL de.termDefault")) {{ return 7u8 }}
  if (!assertEqStr(io.out, de.termAcc(), "den CleverLang", b"FAIL de.termAcc")) {{ return 8u8 }}
  if (!assertEqStr(io.out, de.termGen(), "des CleverLangs", b"FAIL de.termGen")) {{ return 9u8 }}
  if (!assertEqStr(io.out, de.article(), "die App", b"FAIL de.article")) {{ return 10u8 }}
  if (!assertEqStr(io.out, de.articleAt(), "der CleverLang", b"FAIL de.articleAt")) {{ return 11u8 }}
  if (
    !assertEqStr(
      io.out,
      de.message("accusative"),
      join2(isolate("accusative"), " / der CleverLang"),
      b"FAIL de.message scope isolation"
    )
  ) {{
    return 12u8
  }}

  // Russian: parameterized term `-brand(case: ...)` & feminine agreement
  if (!assertEqStr(io.out, ru.termDefault(), "Программа", b"FAIL ru.termDefault")) {{ return 13u8 }}
  if (!assertEqStr(io.out, ru.termAcc(), "Программу", b"FAIL ru.termAcc")) {{ return 14u8 }}
  if (!assertEqStr(io.out, ru.termGen(), "Программы", b"FAIL ru.termGen")) {{ return 15u8 }}
  if (!assertEqStr(io.out, ru.article(), "эта Программа", b"FAIL ru.article")) {{ return 16u8 }}
  if (!assertEqStr(io.out, ru.articleAt(), "эта Программа", b"FAIL ru.articleAt")) {{ return 17u8 }}
  if (
    !assertEqStr(
      io.out,
      ru.message("genitive"),
      join2(isolate("genitive"), " / Программа"),
      b"FAIL ru.message scope isolation"
    )
  ) {{
    return 18u8
  }}

  io.out.println(b"ok terms")
  0u8
}}
"#
    );
    package.write("tests/terms.clvr", &test_source);
    run_all_clever_checks(&package);
}

#[test]
fn l2_message_refs_bidi_and_transitive_fallback() {
    // Sub-package A: message/attribute refs, bidi isolation, transitive params, cross-locale fallback
    let package = TempPkg::new("l2_refs");
    write_clever_toml(&package, "demo.refs", "refs", "tests/refs.clvr");

    let config = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en", "ru"]
locales_dir = "locales"
missing_key_policy = "fallback"
use_isolating = true

[codegen]
package = "demo.refs"
output = "src/i18n.clvr"
"#,
    );

    package.write(
        "locales/en/main.ftl",
        r#"
title = CleverLang
banner = Welcome to { title }!
btn =
    .label = Save
hint = Click { btn.label } now
single-var = { $x }
wrap-single = A { single-var }
greet = Hi { $x }
wrap-multi = A { greet }
alias-static = { title }
alias-dyn = { greet }
-brand = CleverLang
about = Powered by { -brand }
c = { $count ->
    [one] 1 file
   *[other] { $count } files
}
b = { $user } uploaded { c }
a = Activity: { b }
items = { $count ->
    [one] 1 item
   *[other] { $count } items
}
summary = Total: { items }
"#,
    );
    package.write("locales/ru/main.ftl", "summary = Итого: { items }\n");

    let generated = generate_project(&config).expect("message-ref project should validate");
    assert!(generated.code.contains("cardinalEn("));
    assert!(
        !generated.code.contains("cardinalRu("),
        "fallback `items` in `ru.summary` must preserve `cardinalEn`, not `cardinalRu`"
    );
    write_generated_file(&generated.output_path, &generated.code);

    let references_test_source = format!(
        r#"import i18n.*
import demo.refs.*

{CLEVER_JOIN_HELPERS}
{CLEVER_ASSERT_HELPERS}
{CLEVER_BIDI_HELPERS}
fun main(io: Io): U8 {{
  val en = AppLocale.En
  val ru = AppLocale.Ru

  // Direct message & attribute access
  if (!assertEqStr(io.out, en.title(), "CleverLang", b"FAIL title")) {{ return 1u8 }}
  if (!assertEqStr(io.out, en.btnLabel(), "Save", b"FAIL btn.label")) {{ return 2u8 }}

  // Compound message & attribute refs isolate the referenced text with exact FSI/PDI bytes
  val banner = en.banner()
  if (
    !assertEqStr(
      io.out,
      banner,
      join3("Welcome to ", isolate("CleverLang"), "!"),
      b"FAIL banner"
    )
  ) {{
    return 3u8
  }}
  if (!assertEqU64(io.out, countFsi(banner), 1u64, b"FAIL banner FSI count")) {{ return 4u8 }}
  if (!assertEqU64(io.out, countPdi(banner), 1u64, b"FAIL banner PDI count")) {{ return 5u8 }}
  val bannerBytes = banner.utf8
  if (
    !assertBool(
      io.out,
      bannerBytes[11u64] == 0xE2u8 &&
        bannerBytes[12u64] == 0x81u8 &&
        bannerBytes[13u64] == 0xA8u8,
      b"FAIL banner FSI offset 11..13"
    )
  ) {{
    return 6u8
  }}
  if (
    !assertBool(
      io.out,
      bannerBytes[24u64] == 0xE2u8 &&
        bannerBytes[25u64] == 0x81u8 &&
        bannerBytes[26u64] == 0xA9u8,
      b"FAIL banner PDI offset 24..26"
    )
  ) {{
    return 7u8
  }}

  val hint = en.hint()
  if (!assertEqStr(io.out, hint, join3("Click ", isolate("Save"), " now"), b"FAIL hint")) {{
    return 8u8
  }}
  if (!assertEqU64(io.out, countFsi(hint), 1u64, b"FAIL hint FSI count")) {{ return 9u8 }}
  if (!assertEqU64(io.out, countPdi(hint), 1u64, b"FAIL hint PDI count")) {{ return 10u8 }}

  // Single-placeable patterns omit outer isolation; compound wrappers isolate their ref
  val singleVar = en.singleVar("X")
  if (!assertEqStr(io.out, singleVar, "X", b"FAIL singleVar")) {{ return 11u8 }}
  if (!assertEqU64(io.out, countFsi(singleVar), 0u64, b"FAIL singleVar FSI")) {{ return 12u8 }}
  if (!assertEqU64(io.out, countPdi(singleVar), 0u64, b"FAIL singleVar PDI")) {{ return 13u8 }}

  val wrapSingle = en.wrapSingle("X")
  if (!assertEqStr(io.out, wrapSingle, join2("A ", isolate("X")), b"FAIL wrapSingle")) {{
    return 14u8
  }}
  if (!assertEqU64(io.out, countFsi(wrapSingle), 1u64, b"FAIL wrapSingle FSI")) {{ return 15u8 }}
  if (!assertEqU64(io.out, countPdi(wrapSingle), 1u64, b"FAIL wrapSingle PDI")) {{ return 16u8 }}

  val greet = en.greet("X")
  if (!assertEqStr(io.out, greet, join2("Hi ", isolate("X")), b"FAIL greet")) {{ return 17u8 }}
  if (!assertEqU64(io.out, countFsi(greet), 1u64, b"FAIL greet FSI")) {{ return 18u8 }}
  if (!assertEqU64(io.out, countPdi(greet), 1u64, b"FAIL greet PDI")) {{ return 19u8 }}

  val wrapMulti = en.wrapMulti("X")
  if (
    !assertEqStr(
      io.out,
      wrapMulti,
      join2("A ", isolate(join2("Hi ", isolate("X")))),
      b"FAIL wrapMulti"
    )
  ) {{
    return 20u8
  }}
  if (!assertEqU64(io.out, countFsi(wrapMulti), 2u64, b"FAIL wrapMulti FSI")) {{ return 21u8 }}
  if (!assertEqU64(io.out, countPdi(wrapMulti), 2u64, b"FAIL wrapMulti PDI")) {{ return 22u8 }}

  // Single-placeable aliases preserve inner isolation without adding extra outer markers
  val aliasStatic = en.aliasStatic()
  if (!assertEqStr(io.out, aliasStatic, "CleverLang", b"FAIL aliasStatic")) {{ return 23u8 }}
  if (!assertEqU64(io.out, countFsi(aliasStatic), 0u64, b"FAIL aliasStatic FSI")) {{ return 24u8 }}
  if (!assertEqU64(io.out, countPdi(aliasStatic), 0u64, b"FAIL aliasStatic PDI")) {{ return 25u8 }}

  val aliasDyn = en.aliasDyn("X")
  if (!assertEqStr(io.out, aliasDyn, join2("Hi ", isolate("X")), b"FAIL aliasDyn")) {{
    return 26u8
  }}
  if (!assertEqU64(io.out, countFsi(aliasDyn), 1u64, b"FAIL aliasDyn FSI")) {{ return 27u8 }}
  if (!assertEqU64(io.out, countPdi(aliasDyn), 1u64, b"FAIL aliasDyn PDI")) {{ return 28u8 }}

  // Term references never inject bidi isolation marks
  val about = en.about()
  if (!assertEqStr(io.out, about, "Powered by CleverLang", b"FAIL about")) {{ return 29u8 }}
  if (!assertEqU64(io.out, countFsi(about), 0u64, b"FAIL about FSI")) {{ return 30u8 }}
  if (!assertEqU64(io.out, countPdi(about), 0u64, b"FAIL about PDI")) {{ return 31u8 }}
  val aboutBytes = about.utf8
  for (byte in aboutBytes) {{
    if (byte == 0xE2u8) {{
      io.out.println(b"FAIL unexpected 0xE2 byte in about")
      return 32u8
    }}
  }}

  // Transitive message refs a -> b -> c propagate parameters and nested isolation
  val cExpected = isolate(join2(isolate("2"), " files"))
  val bExpected = isolate(join2(join2(isolate("Ada"), " uploaded "), cExpected))
  val aActual = en.a("Ada", 2i64)
  if (!assertEqStr(io.out, aActual, join2("Activity: ", bExpected), b"FAIL transitive a->b->c")) {{
    return 33u8
  }}
  if (!assertEqU64(io.out, countFsi(aActual), 4u64, b"FAIL transitive FSI count")) {{ return 34u8 }}
  if (!assertEqU64(io.out, countPdi(aActual), 4u64, b"FAIL transitive PDI count")) {{ return 35u8 }}

  // Cross-locale fallback `ru.summary` uses `en.items` with `cardinalEn` (21 -> "other")
  val ruSummary = ru.summary(21i64)
  if (
    !assertEqStr(
      io.out,
      ruSummary,
      join2("Итого: ", isolate(join2(isolate("21"), " items"))),
      b"FAIL ru.summary fallback cardinalEn"
    )
  ) {{
    return 36u8
  }}
  if (!assertEqU64(io.out, countFsi(ruSummary), 2u64, b"FAIL ru.summary FSI")) {{ return 37u8 }}
  if (!assertEqU64(io.out, countPdi(ruSummary), 2u64, b"FAIL ru.summary PDI")) {{ return 38u8 }}

  io.out.println(b"ok refs")
  0u8
}}
"#
    );
    package.write("tests/refs.clvr", &references_test_source);
    run_all_clever_checks(&package);

    // Sub-package B: isolated MessageCall with zero `ValidatedElement::VarRef` in the entire module
    let isolated = TempPkg::new("isolated_group");
    write_clever_toml(&isolated, "demo.isolated", "isolated", "tests/test.clvr");

    let isolated_config = isolated.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"

[codegen]
package = "demo.isolated"
output = "src/i18n.clvr"
"#,
    );
    isolated.write(
        "locales/en/main.ftl",
        r#"
role-name = { $role ->
    [admin] Administrator
   *[member] Member
}
badge = Role: { role-name }
"#,
    );

    let isolated_generated =
        generate_project(&isolated_config).expect("isolated-group project should validate");
    assert!(isolated_generated.code.contains("import i18n.*"));
    assert!(!isolated_generated.code.contains("import std."));
    assert!(isolated_generated.code.contains("isolated {\n"));
    assert!(!isolated_generated.code.contains("addIsolated("));
    write_generated_file(&isolated_generated.output_path, &isolated_generated.code);

    let first_strong_isolate = '\u{2068}';
    let pop_directional_isolate = '\u{2069}';
    let isolated_test_source = format!(
        r#"import demo.isolated.*

{CLEVER_ASSERT_HELPERS}
{CLEVER_BIDI_HELPERS}
fun main(io: Io): U8 {{
  val admin = AppLocale.En.badge(BadgeRole.Admin)
  val adminExpected = "Role: {first_strong_isolate}Administrator{pop_directional_isolate}"
  if (!assertEqStr(io.out, admin, adminExpected, b"FAIL admin badge")) {{ return 1u8 }}
  val adminBytes = admin.utf8
  if (!assertEqU64(io.out, adminBytes.len, 25u64, b"FAIL admin byte len")) {{ return 2u8 }}
  if (
    !assertBool(
      io.out,
      adminBytes[6u64] == 0xE2u8 &&
        adminBytes[7u64] == 0x81u8 &&
        adminBytes[8u64] == 0xA8u8 &&
        adminBytes[22u64] == 0xE2u8 &&
        adminBytes[23u64] == 0x81u8 &&
        adminBytes[24u64] == 0xA9u8,
      b"FAIL admin FSI/PDI offsets"
    )
  ) {{
    return 3u8
  }}
  if (!assertEqU64(io.out, countFsi(admin), 1u64, b"FAIL admin FSI count")) {{ return 4u8 }}
  if (!assertEqU64(io.out, countPdi(admin), 1u64, b"FAIL admin PDI count")) {{ return 5u8 }}

  val member = AppLocale.En.badge(BadgeRole.Member)
  val memberExpected = "Role: {first_strong_isolate}Member{pop_directional_isolate}"
  if (!assertEqStr(io.out, member, memberExpected, b"FAIL member badge")) {{ return 6u8 }}
  val memberBytes = member.utf8
  if (!assertEqU64(io.out, memberBytes.len, 18u64, b"FAIL member byte len")) {{ return 7u8 }}
  if (
    !assertBool(
      io.out,
      memberBytes[6u64] == 0xE2u8 &&
        memberBytes[7u64] == 0x81u8 &&
        memberBytes[8u64] == 0xA8u8 &&
        memberBytes[15u64] == 0xE2u8 &&
        memberBytes[16u64] == 0x81u8 &&
        memberBytes[17u64] == 0xA9u8,
      b"FAIL member FSI/PDI offsets"
    )
  ) {{
    return 8u8
  }}
  if (!assertEqU64(io.out, countFsi(member), 1u64, b"FAIL member FSI count")) {{ return 9u8 }}
  if (!assertEqU64(io.out, countPdi(member), 1u64, b"FAIL member PDI count")) {{ return 10u8 }}

  io.out.println(b"ok isolated")
  0u8
}}
"#
    );
    isolated.write("tests/test.clvr", &isolated_test_source);
    run_all_clever_checks(&isolated);
}

#[test]
fn full_multilingual_isolating_end_to_end() {
    let package = TempPkg::new("multilingual");
    write_clever_toml(&package, "demo.e2e", "e2e", "tests/e2e_test.clvr");

    let config_path = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en", "zh-Hans", "zh-Hant-TW", "ar", "ru", "pl"]
locales_dir = "locales"
use_isolating = true
missing_key_policy = "fallback"

[fallbacks]
"zh-Hant-TW" = ["zh-Hans", "en"]

[codegen]
package = "demo.e2e"
output = "src/i18n.clvr"
locale_enum = "AppLocale"
"#,
    );

    package.write(
        "locales/en/main.ftl",
        r#"
-brand = CleverLang
-tagline = { -brand } Runtime

app-title = { -tagline }
welcome = Welcome to { -brand }, { $name }!
echo = { $text }
login-btn =
    .label = Sign in
    .placeholder = Enter email

items-count = { $count ->
    [-1] Minus one item
    [0] No items
    [1] Exactly one item
    [one] One item
   *[other] { $count } items
}

# @param val-num: I64
extreme-i64 = { $val-num ->
    [-9223372036854775808] Min I64!
    [0] Zero
   *[other] Num { $val-num }
}

# @param bytes: U64
disk-usage = { $bytes ->
    [0] Empty
    [one] 1 byte
   *[other] { $bytes } bytes
}

# @plural ordinal
place-rank = { $n ->
    [one] { $n }st
    [two] { $n }nd
    [few] { $n }rd
   *[other] { $n }th
}

role-label = { $role ->
    [admin] Administrator
    [member] Member
   *[guest] Guest
}

status-banner = Role: { $role ->
    [admin] Admin
   *[guest] Guest
}

# @param tier: String
tier-badge = { $tier ->
    [pro] Pro ({ $tier })
    [team] Team ({ $tier })
   *[other] Free ({ $tier })
}

special-chars =
    Line1 $name {"${x}"} $100 "quoted" \slash
    Line2	tabbed

builder-collision = Builder { $sb } / { $l10n-sb }

long-signature-msg = { $first-very-long-param }-{ $second-very-long-param }-{ $third-very-long-param }-{ $fourth-very-long-param }
"#,
    );

    package.write(
        "locales/zh-Hans/main.ftl",
        r#"
-brand = 巧言

app-title = { -brand } 运行时
welcome = 欢迎来到 { -brand }，{ $name }！
echo = { $text }
login-btn =
    .label = 登录
    .placeholder = 请输入邮箱

items-count = { $count ->
    [-1] 负一项
    [0] 没有项目
    [1] 仅一项
   *[other] { $count } 个项目
}

# @param val-num: I64
extreme-i64 = { $val-num ->
    [-9223372036854775808] 最小整数
   *[other] 数值 { $val-num }
}

# @param bytes: U64
disk-usage = { $bytes ->
    [0] 空
   *[other] { $bytes } 字节
}

place-rank = 第 { $n } 名

role-label = { $role ->
    [admin] 管理员
   *[guest] 访客
}

status-banner = 身份：{ $role ->
    [admin] 管理
   *[guest] 访客
}

# @param tier: String
tier-badge = { $tier ->
    [pro] 专业版({ $tier })
   *[other] 免费版({ $tier })
}

special-chars = $literal {"${braces}"} "引号" \反斜杠

builder-collision = 构建器 { $sb } / { $l10n-sb }

long-signature-msg = { $first-very-long-param }/{ $second-very-long-param }/{ $third-very-long-param }/{ $fourth-very-long-param }
"#,
    );

    // `zh-Hant-TW` intentionally omits several keys to exercise static fallback binding to `zh-Hans`.
    package.write(
        "locales/zh-Hant-TW/main.ftl",
        r#"
-brand = 巧言繁體

app-title = { -brand } 執行環境
welcome = 歡迎來到 { -brand }，{ $name }！
login-btn =
    .label = 登入
"#,
    );

    package.write(
        "locales/ar/main.ftl",
        r#"
-brand = كليفر

app-title = { -brand }
welcome = مرحبا بك في { -brand }، { $name }!
echo = { $text }
login-btn =
    .label = تسجيل الدخول
    .placeholder = أدخل البريد

items-count = { $count ->
    [zero] لا عناصر
    [one] عنصر واحد
    [two] عنصران
    [few] { $count } عناصر
    [many] { $count } عنصرا
   *[other] { $count } عنصر
}
"#,
    );

    package.write(
        "locales/ru/main.ftl",
        r#"
-brand = CleverLang

app-title = { -brand } RU
welcome = Привет, { $name }!
echo = { $text }
login-btn =
    .label = Войти
    .placeholder = Введите email

items-count = { $count ->
    [one] { $count } элемент
    [few] { $count } элемента
    [many] { $count } элементов
   *[other] { $count } эл.
}
"#,
    );

    package.write(
        "locales/pl/main.ftl",
        r#"
-brand = CleverLang

app-title = { -brand } PL
welcome = Witaj, { $name }!
echo = { $text }
login-btn =
    .label = Zaloguj
    .placeholder = Wpisz email

items-count = { $count ->
    [one] { $count } element
    [few] { $count } elementy
    [many] { $count } elementów
   *[other] { $count } el.
}
"#,
    );

    let generated = generate_project(&config_path).expect("generate_project should succeed");
    assert_eq!(generated.output_path, package.path().join("src/i18n.clvr"));
    // Verify deterministic generation
    assert_eq!(generated.code, generate_code(&generated.project));

    write_generated_file(&generated.output_path, &generated.code);

    let test_source = r#"import i18n.*
import demo.e2e.*
fun join2(a: &String, b: &String): String = buildString {
  add(a)
  add(b)
}

fun join3(a: &String, b: &String, c: &String): String = buildString {
  add(a)
  add(b)
  add(c)
}

fun assertEqStr(out: &mut Out, actual: &String, expected: &String, label: &Bytes): Bool {
  if (actual != expected) {
    out.println(label)
    out.println(actual.utf8)
    out.println(expected.utf8)
    return false
  }
  true
}

fun assertBool(out: &mut Out, cond: Bool, label: &Bytes): Bool {
  if (!cond) {
    out.println(label)
    return false
  }
  true
}

fun main(io: Io): U8 {
  val en = AppLocale.En
  val zhHans = AppLocale.ZhHans
  val zhTw = AppLocale.ZhHantTw
  val ar = AppLocale.Ar
  val ru = AppLocale.Ru
  val pl = AppLocale.Pl

  // 1. toTag & direction
  if (!assertEqStr(io.out, en.toTag(), "en", b"FAIL en.toTag")) { return 1u8 }
  if (!assertEqStr(io.out, zhHans.toTag(), "zh-Hans", b"FAIL zhHans.toTag")) { return 1u8 }
  if (!assertEqStr(io.out, zhTw.toTag(), "zh-Hant-TW", b"FAIL zhTw.toTag")) { return 1u8 }
  if (!assertEqStr(io.out, ar.toTag(), "ar", b"FAIL ar.toTag")) { return 1u8 }
  if (!assertBool(io.out, en.direction() == TextDirection.Ltr, b"FAIL en dir")) { return 1u8 }
  if (!assertBool(io.out, ar.direction() == TextDirection.Rtl, b"FAIL ar dir")) { return 1u8 }
  if (!assertBool(io.out, ru.direction() == TextDirection.Ltr, b"FAIL ru dir")) { return 1u8 }

  // 2. resolveAppLocale & parseAppLocale
  if (
    !assertBool(
      io.out,
      resolveAppLocale(Locale("zh", "Hant", "TW", "")) == AppLocale.ZhHantTw,
      b"FAIL resolve zh-Hant-TW"
    )
  ) {
    return 1u8
  }
  if (
    !assertBool(
      io.out,
      resolveAppLocale(Locale("zh", "Hant", "HK", "")) == AppLocale.En,
      b"FAIL resolve zh-Hant-HK fallback to default"
    )
  ) {
    return 1u8
  }
  if (
    !assertBool(
      io.out,
      resolveAppLocale(Locale("zh", "Hans", "CN", "")) == AppLocale.ZhHans,
      b"FAIL resolve zh-Hans-CN -> zh-Hans"
    )
  ) {
    return 1u8
  }
  if (
    !assertBool(
      io.out,
      resolveAppLocale(Locale("en", "", "GB", "")) == AppLocale.En,
      b"FAIL resolve en-GB -> en"
    )
  ) {
    return 1u8
  }
  if (
    !assertBool(
      io.out,
      resolveAppLocale(Locale("ar", "", "EG", "")) == AppLocale.Ar,
      b"FAIL resolve ar-EG -> ar"
    )
  ) {
    return 1u8
  }
  if (
    !assertBool(
      io.out,
      resolveAppLocale(Locale("fr", "", "FR", "")) == AppLocale.En,
      b"FAIL resolve fr-FR -> default en"
    )
  ) {
    return 1u8
  }
  if (!assertBool(io.out, parseAppLocale("zh_hant_tw") == AppLocale.ZhHantTw, b"FAIL parse zh_hant_tw")) {
    return 1u8
  }
  if (!assertBool(io.out, parseAppLocale("ar-SA") == AppLocale.Ar, b"FAIL parse ar-SA")) {
    return 1u8
  }
  if (!assertBool(io.out, parseAppLocale("not!valid") == AppLocale.En, b"FAIL parse invalid")) {
    return 1u8
  }

  // 3. Static messages, term inlining, attributes, and fallback inheritance
  if (!assertEqStr(io.out, en.appTitle(), "CleverLang Runtime", b"FAIL en appTitle")) { return 1u8 }
  if (!assertEqStr(io.out, zhHans.appTitle(), "巧言 运行时", b"FAIL zhHans appTitle")) { return 1u8 }
  if (!assertEqStr(io.out, zhTw.appTitle(), "巧言繁體 執行環境", b"FAIL zhTw appTitle")) { return 1u8 }
  if (!assertEqStr(io.out, en.loginBtnLabel(), "Sign in", b"FAIL en loginBtnLabel")) { return 1u8 }
  if (!assertEqStr(io.out, zhTw.loginBtnLabel(), "登入", b"FAIL zhTw loginBtnLabel")) { return 1u8 }
  if (
    !assertEqStr(
      io.out,
      zhTw.loginBtnPlaceholder(),
      "请输入邮箱",
      b"FAIL zhTw fallback loginBtnPlaceholder -> zh-Hans"
    )
  ) {
    return 1u8
  }

  // 4. Bidi isolation in compound pattern vs omitted in single-placeable pattern
  val isoAlice = isolate("Alice")
  val expectedWelcome = join3("Welcome to CleverLang, ", isoAlice, "!")
  val actualWelcome = en.welcome("Alice")
  if (!assertEqStr(io.out, actualWelcome, expectedWelcome, b"FAIL en welcome isolated")) {
    return 1u8
  }
  val wBytes = actualWelcome.utf8
  if (
    !assertBool(
      io.out,
      wBytes.len == 29u64 + 6u64 &&
        wBytes[23u64] == 0xE2u8 &&
        wBytes[24u64] == 0x81u8 &&
        wBytes[25u64] == 0xA8u8 &&
        wBytes[31u64] == 0xE2u8 &&
        wBytes[32u64] == 0x81u8 &&
        wBytes[33u64] == 0xA9u8,
      b"FAIL welcome FSI/PDI bytes"
    )
  ) {
    return 1u8
  }
  if (!assertEqStr(io.out, en.echo("Alice"), "Alice", b"FAIL echo no isolation")) { return 1u8 }

  // 5. Cardinal plurals + exact numeric overrides + negative + multi-language CLDR rules
  if (!assertEqStr(io.out, en.itemsCount(-1i64), "Minus one item", b"FAIL en items -1")) { return 1u8 }
  if (!assertEqStr(io.out, en.itemsCount(0i64), "No items", b"FAIL en items 0")) { return 1u8 }
  if (!assertEqStr(io.out, en.itemsCount(1i64), "Exactly one item", b"FAIL en items 1 exact")) { return 1u8 }
  if (!assertEqStr(io.out, en.itemsCount(5i64), join2(isolate("5"), " items"), b"FAIL en items 5")) {
    return 1u8
  }
  if (
    !assertEqStr(
      io.out,
      zhTw.itemsCount(3i64),
      join2(isolate("3"), " 个项目"),
      b"FAIL zhTw fallback itemsCount -> zh-Hans"
    )
  ) {
    return 1u8
  }
  // Arabic 6-way plural
  if (!assertEqStr(io.out, ar.itemsCount(0i64), "لا عناصر", b"FAIL ar 0")) { return 1u8 }
  if (!assertEqStr(io.out, ar.itemsCount(1i64), "عنصر واحد", b"FAIL ar 1")) { return 1u8 }
  if (!assertEqStr(io.out, ar.itemsCount(2i64), "عنصران", b"FAIL ar 2")) { return 1u8 }
  if (!assertEqStr(io.out, ar.itemsCount(5i64), join2(isolate("5"), " عناصر"), b"FAIL ar 5 few")) { return 1u8 }
  if (!assertEqStr(io.out, ar.itemsCount(15i64), join2(isolate("15"), " عنصرا"), b"FAIL ar 15 many")) { return 1u8 }
  if (!assertEqStr(io.out, ar.itemsCount(100i64), join2(isolate("100"), " عنصر"), b"FAIL ar 100 other")) { return 1u8 }
  // Russian East Slavic plural
  if (!assertEqStr(io.out, ru.itemsCount(1i64), join2(isolate("1"), " элемент"), b"FAIL ru 1")) { return 1u8 }
  if (!assertEqStr(io.out, ru.itemsCount(3i64), join2(isolate("3"), " элемента"), b"FAIL ru 3")) { return 1u8 }
  if (!assertEqStr(io.out, ru.itemsCount(5i64), join2(isolate("5"), " элементов"), b"FAIL ru 5")) { return 1u8 }
  if (!assertEqStr(io.out, ru.itemsCount(11i64), join2(isolate("11"), " элементов"), b"FAIL ru 11")) { return 1u8 }
  if (!assertEqStr(io.out, ru.itemsCount(21i64), join2(isolate("21"), " элемент"), b"FAIL ru 21")) { return 1u8 }
  // Polish plural
  if (!assertEqStr(io.out, pl.itemsCount(1i64), join2(isolate("1"), " element"), b"FAIL pl 1")) { return 1u8 }
  if (!assertEqStr(io.out, pl.itemsCount(2i64), join2(isolate("2"), " elementy"), b"FAIL pl 2")) { return 1u8 }
  if (!assertEqStr(io.out, pl.itemsCount(5i64), join2(isolate("5"), " elementów"), b"FAIL pl 5")) { return 1u8 }
  if (!assertEqStr(io.out, pl.itemsCount(21i64), join2(isolate("21"), " elementów"), b"FAIL pl 21")) { return 1u8 }
  if (!assertEqStr(io.out, pl.itemsCount(22i64), join2(isolate("22"), " elementy"), b"FAIL pl 22")) { return 1u8 }

  // 6. I64::MIN exact match + U64 + Ordinal
  val minI64: I64 = -9223372036854775807i64 -% 1i64
  if (!assertEqStr(io.out, en.extremeI64(minI64), "Min I64!", b"FAIL extreme I64::MIN")) { return 1u8 }
  if (!assertEqStr(io.out, en.extremeI64(7i64), join2("Num ", isolate("7")), b"FAIL extreme 7")) { return 1u8 }
  if (!assertEqStr(io.out, en.diskUsage(0u64), "Empty", b"FAIL u64 0")) { return 1u8 }
  if (!assertEqStr(io.out, en.diskUsage(1u64), "1 byte", b"FAIL u64 1")) { return 1u8 }
  if (!assertEqStr(io.out, en.diskUsage(42u64), join2(isolate("42"), " bytes"), b"FAIL u64 42")) { return 1u8 }
  if (!assertEqStr(io.out, en.placeRank(1i64), join2(isolate("1"), "st"), b"FAIL ord 1")) { return 1u8 }
  if (!assertEqStr(io.out, en.placeRank(2i64), join2(isolate("2"), "nd"), b"FAIL ord 2")) { return 1u8 }
  if (!assertEqStr(io.out, en.placeRank(3i64), join2(isolate("3"), "rd"), b"FAIL ord 3")) { return 1u8 }
  if (!assertEqStr(io.out, en.placeRank(11i64), join2(isolate("11"), "th"), b"FAIL ord 11")) { return 1u8 }
  if (!assertEqStr(io.out, en.placeRank(22i64), join2(isolate("22"), "nd"), b"FAIL ord 22")) { return 1u8 }

  // 7. Enum selectors (exhaustive in en, partial with else in zh-Hans) + compound select isolation
  if (!assertEqStr(io.out, en.roleLabel(RoleLabelRole.Admin), "Administrator", b"FAIL enum en admin")) {
    return 1u8
  }
  if (!assertEqStr(io.out, en.roleLabel(RoleLabelRole.Member), "Member", b"FAIL enum en member")) {
    return 1u8
  }
  if (!assertEqStr(io.out, zhHans.roleLabel(RoleLabelRole.Admin), "管理员", b"FAIL enum zh admin")) {
    return 1u8
  }
  if (!assertEqStr(io.out, zhHans.roleLabel(RoleLabelRole.Member), "访客", b"FAIL enum zh member->else")) {
    return 1u8
  }
  if (
    !assertEqStr(
      io.out,
      en.statusBanner(StatusBannerRole.Admin),
      join2("Role: ", isolate("Admin")),
      b"FAIL compound select isolation"
    )
  ) {
    return 1u8
  }

  // 8. StringMatch selector
  if (
    !assertEqStr(
      io.out,
      en.tierBadge("pro"),
      join3("Pro (", isolate("pro"), ")"),
      b"FAIL string select pro"
    )
  ) {
    return 1u8
  }
  if (
    !assertEqStr(
      io.out,
      en.tierBadge("starter"),
      join3("Free (", isolate("starter"), ")"),
      b"FAIL string select fallback"
    )
  ) {
    return 1u8
  }

  // 9. Special chars escaping ($, ${x}, quotes, backslash, newline, tab)
  val expectedSpecial = "Line1 \$name \${x} \$100 \"quoted\" \\slash\nLine2\ttabbed"
  if (!assertEqStr(io.out, en.specialChars(), expectedSpecial, b"FAIL special chars")) {
    return 1u8
  }

  // 10. Parameter named `sb` collision safety & wrapped long signature
  val expectedBuilder = join2(join3("Builder ", isolate("A"), " / "), isolate("B"))
  if (!assertEqStr(io.out, en.builderCollision("A", "B"), expectedBuilder, b"FAIL builder collision")) {
    return 1u8
  }
  val expectedLong = join2(
    join3(isolate("a"), "-", isolate("b")),
    join2("-", join3(isolate("c"), "-", isolate("d")))
  )
  if (
    !assertEqStr(
      io.out,
      en.longSignatureMsg("a", "b", "c", "d"),
      expectedLong,
      b"FAIL long signature"
    )
  ) {
    return 1u8
  }

  io.out.println(b"ok multilingual e2e")
  0u8
}
"#;
    package.write("tests/e2e_test.clvr", test_source);
    run_all_clever_checks(&package);
}

#[test]
fn use_isolating_false_omits_fsi_pdi() {
    let package = TempPkg::new("no_isolate");
    write_clever_toml(&package, "demo.noiso", "noiso", "tests/noiso_test.clvr");

    let config_path = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en", "ar"]
locales_dir = "locales"
use_isolating = false

[codegen]
package = "demo.noiso"
output = "src/i18n.clvr"
"#,
    );

    package.write(
        "locales/en/main.ftl",
        r#"
welcome = Hello, { $name }!
greeting = Hello { $name }
banner = Welcome: { greeting }!
items = Count: { $count ->
    [one] 1 item
   *[other] { $count } items
}
"#,
    );
    package.write(
        "locales/ar/main.ftl",
        r#"
welcome = مرحبا، { $name }!
greeting = مرحبا { $name }
banner = ترحيب: { greeting }!
items = العدد: { $count ->
    [one] عنصر
   *[other] { $count } عناصر
}
"#,
    );

    let generated = generate_project(&config_path).expect("generate_project should succeed");
    assert!(!generated.code.contains("addIsolated"));
    assert!(!generated.code.contains("isolated {"));
    assert!(!generated.code.contains("appendIsolated"));
    assert!(!generated.code.contains("appendFsi("));
    assert!(!generated.code.contains("appendPdi("));
    write_generated_file(&generated.output_path, &generated.code);

    let non_isolating_test_source = format!(
        r#"import demo.noiso.*

{CLEVER_ASSERT_HELPERS}
{CLEVER_BIDI_HELPERS}
fun assertNoIsolates(out: &mut Out, actual: &String, label: &Bytes): Bool {{
  assertEqU64(out, countFsi(actual), 0u64, label) &&
    assertEqU64(out, countPdi(actual), 0u64, label)
}}

fun main(io: Io): U8 {{
  val enWelcome = AppLocale.En.welcome("Bob")
  val enBanner = AppLocale.En.banner("Bob")
  val enItems = AppLocale.En.items(5i64)
  val arWelcome = AppLocale.Ar.welcome("Bob")
  val arBanner = AppLocale.Ar.banner("Bob")
  val arItems = AppLocale.Ar.items(5i64)

  if (!assertEqStr(io.out, enWelcome, "Hello, Bob!", b"FAIL enWelcome")) {{ return 1u8 }}
  if (!assertNoIsolates(io.out, enWelcome, b"FAIL enWelcome no isolates")) {{ return 2u8 }}
  if (!assertEqStr(io.out, enBanner, "Welcome: Hello Bob!", b"FAIL enBanner")) {{ return 3u8 }}
  if (!assertNoIsolates(io.out, enBanner, b"FAIL enBanner no isolates")) {{ return 4u8 }}
  if (!assertEqStr(io.out, enItems, "Count: 5 items", b"FAIL enItems")) {{ return 5u8 }}
  if (!assertNoIsolates(io.out, enItems, b"FAIL enItems no isolates")) {{ return 6u8 }}

  if (!assertEqStr(io.out, arWelcome, "مرحبا، Bob!", b"FAIL arWelcome")) {{ return 7u8 }}
  if (!assertNoIsolates(io.out, arWelcome, b"FAIL arWelcome no isolates")) {{ return 8u8 }}
  if (!assertEqStr(io.out, arBanner, "ترحيب: مرحبا Bob!", b"FAIL arBanner")) {{ return 9u8 }}
  if (!assertNoIsolates(io.out, arBanner, b"FAIL arBanner no isolates")) {{ return 10u8 }}
  if (!assertEqStr(io.out, arItems, "العدد: 5 عناصر", b"FAIL arItems")) {{ return 11u8 }}
  if (!assertNoIsolates(io.out, arItems, b"FAIL arItems no isolates")) {{ return 12u8 }}

  io.out.println(b"ok no_isolate")
  0u8
}}
"#
    );
    package.write("tests/noiso_test.clvr", &non_isolating_test_source);
    run_all_clever_checks(&package);
}

#[test]
fn single_rtl_static_and_six_category_exact_default_edge_cases() {
    // Part A: single RTL locale with only static messages (no StringBuilder import!)
    let static_package = TempPkg::new("single_rtl_static");
    write_clever_toml(
        &static_package,
        "demo.rtlstatic",
        "rtlstatic",
        "tests/test.clvr",
    );
    let static_config = static_package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "ar"
locales = ["ar"]
locales_dir = "locales"

[codegen]
package = "demo.rtlstatic"
output = "src/i18n.clvr"
locale_enum = "ArLocale"
"#,
    );
    static_package.write("locales/ar.ftl", "hello = مرحبا\n");

    let static_generated = generate_project(&static_config).expect("static RTL project should generate");
    assert!(!static_generated.code.contains("StringBuilder"));
    assert!(!static_generated.code.contains("buildString"));
    assert!(static_generated.code.contains("impl ArLocale {\n"));
    assert!(
        static_generated
            .code
            .contains("  fun direction(&this): TextDirection = TextDirection.Rtl\n")
    );
    assert!(
        static_generated
            .code
            .contains("  fun toTag(&this): String = \"ar\"\n")
    );
    write_generated_file(&static_generated.output_path, &static_generated.code);

    static_package.write(
        "tests/test.clvr",
        r#"import i18n.*
import demo.rtlstatic.*

fun main(io: Io): U8 {
  val loc = parseArLocale("ar-EG")
  if (loc != ArLocale.Ar) { return 1u8 }
  if (loc.toTag() != "ar") { return 2u8 }
  if (loc.direction() != TextDirection.Rtl) { return 3u8 }
  if (loc.hello() != "مرحبا") { return 4u8 }
  io.out.println(b"ok single rtl static")
  0u8
}
"#,
    );

    run_all_clever_checks(&static_package);

    // Part B: all 6 PluralCategory branches explicit + `*[0]` exact numeric default (no unreachable else!)
    let six_category_package = TempPkg::new("six_cat_exact_default");
    write_clever_toml(
        &six_category_package,
        "demo.sixcat",
        "sixcat",
        "tests/test.clvr",
    );
    let six_category_config = six_category_package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "ar"
locales = ["ar"]
locales_dir = "locales"
use_isolating = false

[codegen]
package = "demo.sixcat"
output = "src/i18n.clvr"
"#,
    );
    six_category_package.write(
        "locales/ar.ftl",
        r#"
all-six = { $n ->
   *[0] exact-zero
    [zero] cat-zero
    [one] cat-one
    [two] cat-two
    [few] cat-few
    [many] cat-many
    [other] cat-other
}
"#,
    );

    let six_category_generated =
        generate_project(&six_category_config).expect("all-6 plural with *[0] should generate");
    write_generated_file(
        &six_category_generated.output_path,
        &six_category_generated.code,
    );

    six_category_package.write(
        "tests/test.clvr",
        r#"import demo.sixcat.*

fun main(io: Io): U8 {
  val ar = AppLocale.Ar
  if (ar.allSix(0i64) != "exact-zero") { return 1u8 }
  if (ar.allSix(1i64) != "cat-one") { return 2u8 }
  if (ar.allSix(2i64) != "cat-two") { return 3u8 }
  if (ar.allSix(5i64) != "cat-few") { return 4u8 }
  if (ar.allSix(15i64) != "cat-many") { return 5u8 }
  if (ar.allSix(100i64) != "cat-other") { return 6u8 }
  io.out.println(b"ok six cat exact default")
  0u8
}
"#,
    );

    run_all_clever_checks(&six_category_package);
}

#[test]
fn nested_selectors_and_long_enum_variants_pass_real_clever_toolchain() {
    let package = TempPkg::new("nested_l2");
    write_clever_toml(&package, "demo.nested", "nested", "tests/nested_test.clvr");

    let config = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en", "ru"]
locales_dir = "locales"

[codegen]
package = "demo.nested"
output = "src/i18n.clvr"
"#,
    );

    let ftl = r#"
# @param gender: Enum(masculine, feminine)
# @param count: I64
files = { $gender ->
    [masculine] { $count ->
        [0] Zero
        [1] Exact one
        [one] Category one
        [few] Few
       *[other] Other
    }
   *[feminine] Female
}

# @param gender: Enum(masculine, feminine, nonbinary)
# @param count: I64
# @param channel: String
nested = { $gender ->
    [masculine] { $count ->
        [0] None
        [one] { $channel ->
            [email] One email
           *[other] One other channel
        }
       *[other] Many
    }
    [feminine] Female
   *[nonbinary] Nonbinary
}

# @param veryLongNotificationDeliveryChannelNameForDeeplyNestedFormatTest: String
# @param role: Enum(admin, member)
# @param veryLongPluralItemCountParameterNameForDeeplyNestedFormatTest: I64
deep = { $veryLongNotificationDeliveryChannelNameForDeeplyNestedFormatTest ->
    [extraordinarily-long-channel-key-for-testing-formatter-condition-wrapping-and-nesting] { $role ->
        [admin] { $veryLongPluralItemCountParameterNameForDeeplyNestedFormatTest ->
            [0] Deep zero
            [1] Deep one
            [one] Deep category one
           *[other] Deep other
        }
       *[member] Member
    }
    [another-extremely-long-channel-key-for-testing-else-if-condition-formatting-and-nesting] Second
   *[other] Other channel
}

# @param kind: Enum(short, extraordinarily-long-variant-name-that-exceeds-one-hundred-columns-when-formatted-with-discriminant-in-enum-def, fallback)
long-enum = { $kind ->
    [short] Short
    [extraordinarily-long-variant-name-that-exceeds-one-hundred-columns-when-formatted-with-discriminant-in-enum-def] Long
   *[fallback] Fallback
}
"#;
    package.write("locales/en/main.ftl", ftl);
    package.write("locales/ru/main.ftl", ftl);

    let generated = generate_project(&config).expect("nested selectors should generate");
    assert!(generated.code.contains("enum LongEnumKind: U16 {"));
    assert!(
        generated.code.contains(
            "  ExtraordinarilyLongVariantNameThatExceedsOneHundredColumnsWhenFormattedWithDiscriminantInEnumDef =\n    1,"
        ),
        "expected wrapped enum variant at index 1 in:\n{}",
        generated.code
    );
    assert!(
        generated.code.contains("if (\n"),
        "expected wrapped `if` condition"
    );
    assert!(
        generated.code.contains("} else if (\n"),
        "expected wrapped `else if` condition"
    );
    assert!(
        generated.code.contains("when (\n"),
        "expected wrapped `when` header"
    );
    write_generated_file(&generated.output_path, &generated.code);

    let nested_test_source = format!(
        r#"import demo.nested.*

{CLEVER_ASSERT_HELPERS}
fun main(io: Io): U8 {{
  val en = AppLocale.En
  val ru = AppLocale.Ru

  // 1. 2-level Enum -> Plural (`files`): both variants and exact/category/other branches
  if (!assertEqStr(io.out, en.files(FilesGender.Masculine, 0i64), "Zero", b"FAIL en files 0")) {{ return 1u8 }}
  if (!assertEqStr(io.out, en.files(FilesGender.Masculine, 1i64), "Exact one", b"FAIL en files 1")) {{ return 2u8 }}
  if (!assertEqStr(io.out, en.files(FilesGender.Masculine, 5i64), "Other", b"FAIL en files 5")) {{ return 3u8 }}
  if (!assertEqStr(io.out, en.files(FilesGender.Feminine, 3i64), "Female", b"FAIL en files fem")) {{ return 4u8 }}
  if (!assertEqStr(io.out, ru.files(FilesGender.Masculine, 21i64), "Category one", b"FAIL ru files 21")) {{ return 5u8 }}
  if (!assertEqStr(io.out, ru.files(FilesGender.Masculine, 2i64), "Few", b"FAIL ru files 2")) {{ return 6u8 }}
  if (!assertEqStr(io.out, ru.files(FilesGender.Masculine, 5i64), "Other", b"FAIL ru files 5")) {{ return 7u8 }}
  if (!assertEqStr(io.out, ru.files(FilesGender.Feminine, 2i64), "Female", b"FAIL ru files fem")) {{ return 8u8 }}

  // 2. 3-level Enum -> Plural -> StringMatch (`nested`): all variants + plural other
  if (!assertEqStr(io.out, en.nested(NestedGender.Masculine, 0i64, "email"), "None", b"FAIL en nested 0")) {{
    return 9u8
  }}
  if (!assertEqStr(io.out, en.nested(NestedGender.Masculine, 1i64, "email"), "One email", b"FAIL en nested 1 email")) {{
    return 10u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.nested(NestedGender.Masculine, 1i64, "chat"),
      "One other channel",
      b"FAIL en nested 1 chat"
    )
  ) {{
    return 11u8
  }}
  if (!assertEqStr(io.out, en.nested(NestedGender.Masculine, 5i64, "email"), "Many", b"FAIL en nested 5")) {{
    return 12u8
  }}
  if (!assertEqStr(io.out, en.nested(NestedGender.Feminine, 42i64, "chat"), "Female", b"FAIL en nested fem")) {{
    return 13u8
  }}
  if (!assertEqStr(io.out, en.nested(NestedGender.Nonbinary, 42i64, "chat"), "Nonbinary", b"FAIL en nested nb")) {{
    return 14u8
  }}
  if (!assertEqStr(io.out, ru.nested(NestedGender.Masculine, 21i64, "email"), "One email", b"FAIL ru nested 21")) {{
    return 15u8
  }}
  if (!assertEqStr(io.out, ru.nested(NestedGender.Nonbinary, 2i64, "email"), "Nonbinary", b"FAIL ru nested nb")) {{
    return 16u8
  }}

  // 3. 3-level StringMatch -> Enum -> Plural (`deep`): wrapped if / else-if / when + all branches
  val primaryCh = "extraordinarily-long-channel-key-for-testing-formatter-condition-wrapping-and-nesting"
  val secondaryCh = "another-extremely-long-channel-key-for-testing-else-if-condition-formatting-and-nesting"
  if (!assertEqStr(io.out, en.deep(primaryCh, DeepRole.Admin, 0i64), "Deep zero", b"FAIL en deep 0")) {{
    return 17u8
  }}
  if (!assertEqStr(io.out, ru.deep(primaryCh, DeepRole.Admin, 1i64), "Deep one", b"FAIL ru deep 1")) {{
    return 18u8
  }}
  if (!assertEqStr(io.out, ru.deep(primaryCh, DeepRole.Admin, 21i64), "Deep category one", b"FAIL ru deep 21")) {{
    return 19u8
  }}
  if (!assertEqStr(io.out, en.deep(primaryCh, DeepRole.Admin, 5i64), "Deep other", b"FAIL en deep 5")) {{
    return 20u8
  }}
  if (!assertEqStr(io.out, ru.deep(primaryCh, DeepRole.Admin, 5i64), "Deep other", b"FAIL ru deep 5")) {{
    return 21u8
  }}
  if (!assertEqStr(io.out, en.deep(primaryCh, DeepRole.Member, 1i64), "Member", b"FAIL en deep member")) {{
    return 22u8
  }}
  if (!assertEqStr(io.out, ru.deep(primaryCh, DeepRole.Member, 21i64), "Member", b"FAIL ru deep member")) {{
    return 23u8
  }}
  if (!assertEqStr(io.out, en.deep(secondaryCh, DeepRole.Admin, 5i64), "Second", b"FAIL en deep secondary")) {{
    return 24u8
  }}
  if (!assertEqStr(io.out, ru.deep("unknown", DeepRole.Member, 3i64), "Other channel", b"FAIL ru deep default")) {{
    return 25u8
  }}

  // 4. Over-wide enum variant wrapped after `=` (`long-enum`) across both locales
  val longVar = LongEnumKind.ExtraordinarilyLongVariantNameThatExceedsOneHundredColumnsWhenFormattedWithDiscriminantInEnumDef
  if (!assertEqStr(io.out, en.longEnum(LongEnumKind.Short), "Short", b"FAIL en longEnum short")) {{ return 26u8 }}
  if (!assertEqStr(io.out, en.longEnum(longVar), "Long", b"FAIL en longEnum long")) {{ return 27u8 }}
  if (!assertEqStr(io.out, en.longEnum(LongEnumKind.Fallback), "Fallback", b"FAIL en longEnum fallback")) {{
    return 28u8
  }}
  if (!assertEqStr(io.out, ru.longEnum(LongEnumKind.Short), "Short", b"FAIL ru longEnum short")) {{ return 29u8 }}
  if (!assertEqStr(io.out, ru.longEnum(longVar), "Long", b"FAIL ru longEnum long")) {{ return 30u8 }}
  if (!assertEqStr(io.out, ru.longEnum(LongEnumKind.Fallback), "Fallback", b"FAIL ru longEnum fallback")) {{
    return 31u8
  }}

  io.out.println(b"ok nested selectors")
  0u8
}}
"#
    );
    package.write("tests/nested_test.clvr", &nested_test_source);
    run_all_clever_checks(&package);
}

#[test]
fn l3_number_datetime_basic_and_custom_formatter_pass_real_clever_toolchain() {
    let package = TempPkg::new("l3_formatting");
    write_clever_toml(&package, "demo.l3", "l3", "tests/l3_test.clvr");

    let config = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en", "de", "ru"]
locales_dir = "locales"
use_isolating = true
missing_key_policy = "fallback"

[codegen]
package = "demo.l3"
output = "src/i18n.clvr"
locale_enum = "AppLocale"
"#,
    );

    package.write(
        "locales/en/main.ftl",
        r#"
greeting = Hello, { $name }!

invoice-total = Total: { NUMBER($amount, style: "currency", currency: "USD", minimumFractionDigits: 2) }
raw-amount = { NUMBER($amount) }
completion-rate = Progress: { NUMBER($ratio, style: "percent", maximumFractionDigits: 1) }

items-grouped = { $count ->
    [one] { NUMBER($count, useGrouping: "true") } item
   *[other] { NUMBER($count, useGrouping: "true") } items
}

const-sample = Constant: { NUMBER(1234.5, minimumFractionDigits: 2) }
const-min-i64 = Min: { NUMBER(-9223372036854775808, useGrouping: "false") }

# @param count: I64
min-frac-selector-only = { NUMBER($count, minimumFractionDigits: 2) ->
    [one] singular
   *[other] plural
}

# @param count: I64
min-frac-selector-formatted = { NUMBER($count, minimumFractionDigits: 2) ->
    [one] { NUMBER($count, minimumFractionDigits: 2) } pt
   *[other] { NUMBER($count, minimumFractionDigits: 2) } pts
}

# @param rate: Decimal
rate-band = { $rate ->
    [0] zero
    [1.5] one-and-half
    [one] exact-one
   *[other] other-rate
}

event-schedule = Scheduled: { DATETIME($scheduled-at, dateStyle: "medium", timeStyle: "short") }
clock-12h = { DATETIME($clock-time, hour12: "true", hour: "2-digit", minute: "2-digit") }

summary = Summary: { invoice-total }
formatter-collision = Formatter { $formatter }: { NUMBER($amount, minimumFractionDigits: 2) }

# @param veryLongDecimalRateParameterForExactAndOptionsWrappingCheck: Decimal
# @param veryLongIntegerCountParameterForNumberOptionsPluralSelector: I64
# @param veryLongEventTimestampParameterForFullDateTimeComponentOptions: DateTime
very-long-l3-wrapped-summary = { $veryLongDecimalRateParameterForExactAndOptionsWrappingCheck ->
    [0] { NUMBER(1234567890123456789.123456789012345678, style: "currency", currency: "EUR", currencyDisplay: "name", useGrouping: "false", minimumIntegerDigits: 4, minimumFractionDigits: 2, maximumFractionDigits: 4) }
    [1.5] { DATETIME($veryLongEventTimestampParameterForFullDateTimeComponentOptions, weekday: "long", era: "short", year: "numeric", month: "long", day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: "true", timeZoneName: "long") }
   *[other] { NUMBER($veryLongIntegerCountParameterForNumberOptionsPluralSelector, style: "percent", minimumFractionDigits: 2, maximumFractionDigits: 3) ->
        [one] One: { NUMBER($veryLongDecimalRateParameterForExactAndOptionsWrappingCheck, style: "currency", currency: "USD", currencyDisplay: "code", minimumFractionDigits: 2, maximumFractionDigits: 2) }
       *[other] Many: { NUMBER($veryLongIntegerCountParameterForNumberOptionsPluralSelector, useGrouping: "true", minimumIntegerDigits: 3) }
    }
}
"#,
    );

    // `de` intentionally omits `invoice-total`, `summary`, and `event-schedule` so they inherit
    // English templates via fallback while still propagating `"de"` as `locTag` to `L10nFormatter`.
    package.write(
        "locales/de/main.ftl",
        r#"
greeting = Hallo, { $name }!
completion-rate = Fortschritt: { NUMBER($ratio, style: "percent", maximumFractionDigits: 1) }
"#,
    );

    package.write(
        "locales/ru/main.ftl",
        r#"
greeting = Привет, { $name }!
invoice-total = Итого: { NUMBER($amount, style: "currency", currency: "USD", minimumFractionDigits: 2) }
items-grouped = { $count ->
    [one] { NUMBER($count, useGrouping: "true") } элемент
    [few] { NUMBER($count, useGrouping: "true") } элемента
   *[other] { NUMBER($count, useGrouping: "true") } элементов
}
"#,
    );

    let generated = generate_project(&config).expect("L3 project should validate");
    // Pure L1/L2 and selector-only NUMBER(...) methods must not take a formatter parameter.
    assert!(generated.code.contains("impl AppLocale {\n"));
    assert!(
        generated
            .code
            .contains("  fun greeting(&this, name: &String): String {")
    );
    assert!(
        generated
            .code
            .contains("  fun minFracSelectorOnly(&this, count: I64): String {")
    );
    assert!(!generated.code.contains("L10nFormatter> greeting"));
    assert!(
        !generated
            .code
            .contains("L10nFormatter> minFracSelectorOnly")
    );
    // Formatter-using entries must be generic over `<F: L10nFormatter>`.
    assert!(
        generated
            .code
            .contains("  fun <F: L10nFormatter> invoiceTotal(")
            || generated
                .code
                .contains("  fun <F: L10nFormatter> invoiceTotal(&this, formatter: &F,")
    );
    assert!(
        generated.code.contains("  fun <F: L10nFormatter> summary(")
            || generated
                .code
                .contains("  fun <F: L10nFormatter> summary(&this, formatter: &F,")
    );
    assert!(generated.code.contains("_formatter: &F"));

    write_generated_file(&generated.output_path, &generated.code);

    let test_source = format!(
        r#"import i18n.*
import demo.l3.*

{CLEVER_JOIN_HELPERS}
{CLEVER_ASSERT_HELPERS}
{CLEVER_BIDI_HELPERS}
data CustomHostFormatter(val prefix: String)

impl L10nFormatter for CustomHostFormatter {{
  fun formatNumber(
    &this,
    locale: &String,
    value: &DecimalValue,
    options: &NumberFormatOptions,
  ): String {{
    val prefix = this.prefix.share()
    buildString {{
      add(prefix)
      add(":")
      add(locale)
      add(":num:")
      if (value.negative) {{ add("-") }}
      addU64(value.integerPart)
      if (options.style == NumberStyle.Currency && options.currency.len > 0u64) {{
        add(":")
        add(options.currency)
      }}
      if (options.style == NumberStyle.Percent) {{
        add(":pct")
      }}
    }}
  }}

  fun formatDateTime(
    &this,
    locale: &String,
    value: &DateTimeValue,
    options: &DateTimeFormatOptions,
  ): String {{
    val prefix = this.prefix.share()
    buildString {{
      add(prefix)
      add(":")
      add(locale)
      add(":dt:")
      addI64(value.year.toI64())
      if (options.hasHour12 && options.hour12) {{
        add(":12h")
      }}
    }}
  }}
}}

fun main(io: Io): U8 {{
  val en = AppLocale.En
  val de = AppLocale.De
  val ru = AppLocale.Ru
  val basic = basicFormatter()
  val host = CustomHostFormatter("host")

  // 1. Pure L1/L2 message has NO formatter parameter
  if (!assertEqStr(io.out, en.greeting("Ada"), join3("Hello, ", isolate("Ada"), "!"), b"FAIL en greeting")) {{
    return 1u8
  }}
  if (!assertEqStr(io.out, de.greeting("Ada"), join3("Hallo, ", isolate("Ada"), "!"), b"FAIL de greeting")) {{
    return 2u8
  }}
  if (!assertEqStr(io.out, ru.greeting("Ada"), join3("Привет, ", isolate("Ada"), "!"), b"FAIL ru greeting")) {{
    return 3u8
  }}

  // 2. Currency NUMBER($amount, ...) with BasicFormatter + compound bidi isolation (1 FSI, 1 PDI)
  val amt = decimalValue(false, 1234u64, 5u64, 1u8)
  val invEn = en.invoiceTotal(basic, amt)
  if (!assertEqStr(io.out, invEn, join2("Total: ", isolate("\$1,234.50")), b"FAIL en invoiceTotal basic")) {{
    return 4u8
  }}
  if (!assertEqU64(io.out, countFsi(invEn), 1u64, b"FAIL invoiceTotal FSI")) {{ return 5u8 }}
  if (!assertEqU64(io.out, countPdi(invEn), 1u64, b"FAIL invoiceTotal PDI")) {{ return 6u8 }}

  // 3. Single-placeable NUMBER($amount) emits 0 FSI/PDI
  val raw = en.rawAmount(basic, amt)
  if (!assertEqStr(io.out, raw, "1,234.5", b"FAIL rawAmount")) {{ return 7u8 }}
  if (!assertEqU64(io.out, countFsi(raw), 0u64, b"FAIL rawAmount FSI")) {{ return 8u8 }}
  if (!assertEqU64(io.out, countPdi(raw), 0u64, b"FAIL rawAmount PDI")) {{ return 9u8 }}

  // 4. Percent NUMBER($ratio, style: "percent", maximumFractionDigits: 1)
  val ratio = decimalValue(false, 0u64, 1256u64, 4u8)
  if (
    !assertEqStr(
      io.out,
      en.completionRate(basic, ratio),
      join2("Progress: ", isolate("12.6%")),
      b"FAIL en completionRate"
    )
  ) {{
    return 10u8
  }}
  if (
    !assertEqStr(
      io.out,
      de.completionRate(basic, ratio),
      join2("Fortschritt: ", isolate("12.6%")),
      b"FAIL de completionRate"
    )
  ) {{
    return 11u8
  }}

  // 5. I64 param unified with integer plural + NUMBER($count, useGrouping: "true")
  if (!assertEqStr(io.out, en.itemsGrouped(basic, 1i64), join2(isolate("1"), " item"), b"FAIL en items 1")) {{
    return 12u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.itemsGrouped(basic, 1000i64),
      join2(isolate("1,000"), " items"),
      b"FAIL en items 1000"
    )
  ) {{
    return 13u8
  }}
  if (
    !assertEqStr(
      io.out,
      ru.itemsGrouped(basic, 21i64),
      join2(isolate("21"), " элемент"),
      b"FAIL ru items 21"
    )
  ) {{
    return 14u8
  }}
  if (
    !assertEqStr(
      io.out,
      ru.itemsGrouped(basic, 1002i64),
      join2(isolate("1,002"), " элемента"),
      b"FAIL ru items 1002"
    )
  ) {{
    return 15u8
  }}

  // 6. Constant literal NUMBER(1234.5, minimumFractionDigits: 2) and i64::MIN literal
  if (
    !assertEqStr(
      io.out,
      en.constSample(basic),
      join2("Constant: ", isolate("1,234.50")),
      b"FAIL constSample"
    )
  ) {{
    return 16u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.constMinI64(basic),
      join2("Min: ", isolate("-9223372036854775808")),
      b"FAIL constMinI64"
    )
  ) {{
    return 17u8
  }}

  // 7. NUMBER($count, minimumFractionDigits: 2) selector: 1 -> "1.00" (v=2) hits `other` in English!
  //    And selector-only variant takes NO formatter parameter.
  if (!assertEqStr(io.out, en.minFracSelectorOnly(1i64), "plural", b"FAIL minFracSelectorOnly 1")) {{
    return 18u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.minFracSelectorFormatted(basic, 1i64),
      join2(isolate("1.00"), " pts"),
      b"FAIL minFracSelectorFormatted 1"
    )
  ) {{
    return 19u8
  }}

  // 8. Exact decimal variant selector (`[0]`, `[1.5]`, `[one]`, `*[other]`) with mathematical equality
  if (!assertEqStr(io.out, en.rateBand(decimalFromI64(0i64)), "zero", b"FAIL rateBand 0")) {{
    return 20u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.rateBand(DecimalValue(true, 0u64, 0u64, 2u8)),
      "zero",
      b"FAIL rateBand -0.00"
    )
  ) {{
    return 21u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.rateBand(decimalValue(false, 1u64, 5u64, 1u8)),
      "one-and-half",
      b"FAIL rateBand 1.5"
    )
  ) {{
    return 22u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.rateBand(decimalValue(false, 1u64, 50u64, 2u8)),
      "one-and-half",
      b"FAIL rateBand 1.50"
    )
  ) {{
    return 23u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.rateBand(decimalValue(false, 1u64, 5u64, 2u8)),
      "other-rate",
      b"FAIL rateBand 1.05"
    )
  ) {{
    return 24u8
  }}
  if (!assertEqStr(io.out, en.rateBand(decimalFromI64(1i64)), "exact-one", b"FAIL rateBand 1")) {{
    return 25u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.rateBand(decimalValue(false, 1u64, 0u64, 2u8)),
      "other-rate",
      b"FAIL rateBand 1.00"
    )
  ) {{
    return 26u8
  }}

  // 9. DATETIME($scheduled-at, ...) and single-placeable 12-hour clock
  val dt = DateTimeValue(2026i32, 4u8, 15u8, 14u8, 30u8, 5u8, 0i16)
  if (
    !assertEqStr(
      io.out,
      en.eventSchedule(basic, dt),
      join2("Scheduled: ", isolate("2026-04-15 14:30")),
      b"FAIL eventSchedule basic"
    )
  ) {{
    return 27u8
  }}
  val clk = en.clock12h(basic, dt)
  if (!assertEqStr(io.out, clk, "02:30 PM", b"FAIL clock12h basic")) {{ return 28u8 }}
  if (!assertEqU64(io.out, countFsi(clk), 0u64, b"FAIL clock12h FSI")) {{ return 29u8 }}
  if (!assertEqU64(io.out, countPdi(clk), 0u64, b"FAIL clock12h PDI")) {{ return 30u8 }}

  // 10. Transitive message reference forwarding formatter + nested bidi isolation (2 FSI, 2 PDI)
  val sumEn = en.summary(basic, amt)
  if (
    !assertEqStr(
      io.out,
      sumEn,
      join2("Summary: ", isolate(join2("Total: ", isolate("\$1,234.50")))),
      b"FAIL en summary basic"
    )
  ) {{
    return 31u8
  }}
  if (!assertEqU64(io.out, countFsi(sumEn), 2u64, b"FAIL summary FSI")) {{ return 32u8 }}
  if (!assertEqU64(io.out, countPdi(sumEn), 2u64, b"FAIL summary PDI")) {{ return 33u8 }}

  // 11. User parameter named `$formatter` alongside NUMBER($amount)
  if (
    !assertEqStr(
      io.out,
      en.formatterCollision(basic, "intl", amt),
      join3(join2("Formatter ", isolate("intl")), ": ", isolate("1,234.50")),
      b"FAIL formatterCollision"
    )
  ) {{
    return 34u8
  }}

  // 12. Custom host L10nFormatter: verify locale tag propagation ("en", "de" across fallback, "ru")
  if (
    !assertEqStr(
      io.out,
      en.invoiceTotal(host, amt),
      join2("Total: ", isolate("host:en:num:1234:USD")),
      b"FAIL en invoiceTotal host"
    )
  ) {{
    return 35u8
  }}
  if (
    !assertEqStr(
      io.out,
      de.invoiceTotal(host, amt),
      join2("Total: ", isolate("host:de:num:1234:USD")),
      b"FAIL de fallback invoiceTotal host"
    )
  ) {{
    return 36u8
  }}
  if (
    !assertEqStr(
      io.out,
      ru.invoiceTotal(host, amt),
      join2("Итого: ", isolate("host:ru:num:1234:USD")),
      b"FAIL ru invoiceTotal host"
    )
  ) {{
    return 37u8
  }}
  if (
    !assertEqStr(
      io.out,
      de.summary(host, amt),
      join2("Summary: ", isolate(join2("Total: ", isolate("host:de:num:1234:USD")))),
      b"FAIL de fallback summary host"
    )
  ) {{
    return 38u8
  }}
  if (
    !assertEqStr(
      io.out,
      de.eventSchedule(host, dt),
      join2("Scheduled: ", isolate("host:de:dt:2026")),
      b"FAIL de fallback eventSchedule host"
    )
  ) {{
    return 39u8
  }}
  if (!assertEqStr(io.out, ru.clock12h(host, dt), "host:ru:dt:2026:12h", b"FAIL ru clock12h host")) {{
    return 40u8
  }}

  // 13. Long wrapped generic signature / options / decimal exact selector runtime verification
  if (
    !assertEqStr(
      io.out,
      en.veryLongL3WrappedSummary(basic, decimalFromI64(0i64), dt, 5i64),
      "EUR 1234567890123456789.1235",
      b"FAIL wrapped 0 branch"
    )
  ) {{
    return 41u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.veryLongL3WrappedSummary(basic, decimalValue(false, 1u64, 50u64, 2u8), dt, 5i64),
      "Wednesday, 2026 April 15 CE 02:30:05 PM Z",
      b"FAIL wrapped 1.5 branch"
    )
  ) {{
    return 42u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.veryLongL3WrappedSummary(basic, decimalFromI64(2i64), dt, 7i64),
      join2("Many: ", isolate("007")),
      b"FAIL wrapped other branch"
    )
  ) {{
    return 43u8
  }}

  io.out.println(b"ok l3 formatting")
  0u8
}}
"#
    );
    package.write("tests/l3_test.clvr", &test_source);
    run_all_clever_checks(&package);
}

#[test]
fn receiver_lambda_and_impl_name_collisions_pass_real_clever_toolchain() {
    let package = TempPkg::new("recv_collisions");
    write_clever_toml(
        &package,
        "demo.collisions",
        "collisions",
        "tests/collisions.clvr",
    );

    let config = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en", "de"]
locales_dir = "locales"
use_isolating = true

[codegen]
package = "demo.collisions"
output = "src/i18n.clvr"
"#,
    );

    let english_ftl = r#"
collide = { $locale } / { $add } / { $add-isolated } / { $to-tag } / { $isolated ->
    [yes] { NUMBER($amount, minimumFractionDigits: 2) }
   *[no] none
}
"#;
    let german_ftl = r#"
collide = { $locale } | { $add } | { $add-isolated } | { $to-tag } | { $isolated ->
    [yes] { NUMBER($amount, minimumFractionDigits: 2) }
   *[no] keine
}
"#;
    package.write("locales/en/main.ftl", english_ftl);
    package.write("locales/de/main.ftl", german_ftl);

    let generated = generate_project(&config).expect("collision project should validate");
    assert!(generated.code.contains("val _locale = this"));
    assert!(generated.code.contains("val localeTag = this.toTag()"));
    assert!(generated.code.contains("this.add("));
    assert!(generated.code.contains("this.addIsolated("));
    assert!(generated.code.contains("this.isolated {"));
    write_generated_file(&generated.output_path, &generated.code);

    let test_source = format!(
        r#"import i18n.*
import demo.collisions.*

{CLEVER_ASSERT_HELPERS}
fun main(io: Io): U8 {{
  val fmt = basicFormatter()
  val gotEn = AppLocale.En.collide(
    fmt,
    "L",
    "A",
    "AI",
    "TT",
    CollideIsolated.Yes,
    decimalFromI64(5i64)
  )
  val expEn = buildString {{
    addIsolated("L")
    add(" / ")
    addIsolated("A")
    add(" / ")
    addIsolated("AI")
    add(" / ")
    addIsolated("TT")
    add(" / ")
    isolated {{ add("5.00") }}
  }}
  if (!assertEqStr(io.out, gotEn, expEn, b"FAIL collide en")) {{ return 1u8 }}

  val gotDe = AppLocale.De.collide(
    fmt,
    "L",
    "A",
    "AI",
    "TT",
    CollideIsolated.No,
    decimalFromI64(5i64)
  )
  val expDe = buildString {{
    addIsolated("L")
    add(" | ")
    addIsolated("A")
    add(" | ")
    addIsolated("AI")
    add(" | ")
    addIsolated("TT")
    add(" | ")
    isolated {{ add("keine") }}
  }}
  if (!assertEqStr(io.out, gotDe, expDe, b"FAIL collide de")) {{ return 2u8 }}

  io.out.println(b"ok recv collisions")
  0u8
}}
"#
    );
    package.write("tests/collisions.clvr", &test_source);
    run_all_clever_checks(&package);
}

/// The IR-free entry points used by the CLI must agree with the full ones on every example and
/// on every invalid fixture.
#[test]
fn summary_and_code_entry_points_match_full_project_output() {
    let root = repo_root();
    let mut configs = Vec::new();
    for directory in ["examples", "fixtures/phase1/invalid"] {
        for entry in fs::read_dir(root.join(directory)).expect("should read project directory") {
            let config = entry.expect("dir entry").path().join("clever-i18n.toml");
            if config.is_file() {
                configs.push(config);
            }
        }
    }

    let (mut valid, mut invalid) = (0, 0);
    for config in &configs {
        let summary = check_project_summary(config);
        let code = generate_project_code(config);
        match generate_project(config) {
            Ok(full) => {
                valid += 1;
                let expected = ProjectSummary {
                    locales: full.project.locales.len(),
                    entries: full.project.entries.len(),
                    enums: full.project.enums.len(),
                };
                assert_eq!(summary, Ok(expected), "{}", config.display());
                let code = code.expect("valid project should generate code");
                assert_eq!(code.summary, expected);
                assert_eq!(code.code, full.code);
                assert_eq!(code.output_path, full.output_path);
            }
            Err(diagnostics) => {
                invalid += 1;
                assert_eq!(summary, Err(diagnostics.clone()), "{}", config.display());
                assert_eq!(code, Err(diagnostics), "{}", config.display());
            }
        }
    }
    assert!(
        valid >= 3 && invalid >= 3,
        "{valid} valid, {invalid} invalid"
    );
}

#[test]
fn message_ref_calls_remapping_overrides_and_deep_branching_chain() {
    let package = TempPkg::new("msg_ref_calls_e2e");
    write_clever_toml(&package, "demo.msgcalls", "msgcalls", "tests/msgcalls.clvr");

    let config = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en", "ru"]
locales_dir = "locales"
use_isolating = true
missing_key_policy = "fallback"

[codegen]
package = "demo.msgcalls"
output = "src/i18n.clvr"
"#,
    );

    let mut english_ftl = String::from(
        r#"
role-name = { $role ->
    [admin] Administrator
   *[member] Member
}
dual-select = { $role ->
    [a] FirstA
   *[c] FirstC
} / { $role ->
    [c] SecondC
   *[a] SecondA
}
badge = { $role ->
    [owner] Owner: { role-name }
   *[other] Other: { role-name }
}
wrap-dual = { $role ->
    [x] X: { dual-select }
    [a] A: { dual-select }
   *[c] C: { dual-select }
}

leaf = { $k ->
    [b] B
   *[a] A
}
mid = { $k ->
    [a] MidA({ leaf })
   *[b] MidB({ leaf })
}
top = { $k ->
    [c] TopC({ mid })
   *[other] TopO({ mid })
}

plain-n = Val={ $n }
as-i64 = { $n ->
    [one] One({ plain-n })
   *[other] Many({ plain-n })
}
# @param n: U64
as-u64 = U64: { plain-n }
# @param n: Decimal
as-dec = Dec: { plain-n }
# @param n: DateTime
as-dt = Dt: { plain-n }

rank-base = { $n ->
    [one] { $n }st-or-one
    [two] { $n }nd
   *[other] { $n }th
}
# @plural n: ordinal
rank-ord = Place: { rank-base }

# @param role: String
str-role = Str: { role-name }

sub = EnSub({ $x })
items = EnItems({ sub })
summary = EnSum({ items })

m0 = { -big }
-big = ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789
"#,
    );
    for i in 1..=12 {
        let previous = i - 1;
        english_ftl.push_str(&format!(
            "m{i} = {{ $x{i} ->\n    [a] {{ m{previous} }}\n    [b] {{ m{previous} }}\n    [c] {{ m{previous} }}\n   *[d] {{ m{previous} }}\n}}\n"
        ));
    }

    package.write("locales/en/main.ftl", &english_ftl);
    package.write(
        "locales/ru/main.ftl",
        r#"
sub = RuSub({ $x })
summary = RuSum({ items })
"#,
    );

    let generated = generate_project(&config).expect("complex message-ref project must validate");
    write_generated_file(&generated.output_path, &generated.code);

    let test_source = format!(
        r#"import demo.msgcalls.*
import i18n.*

{CLEVER_JOIN_HELPERS}
{CLEVER_ASSERT_HELPERS}
fun main(io: Io): U8 {{
  val en = AppLocale.En
  val ru = AppLocale.Ru
  val fmt = basicFormatter()

  // 1. Enum superset & variant reordering (`EnumToTagRemap`)
  if (!assertEqStr(io.out, en.badge(BadgeRole.Owner), join2("Owner: ", isolate("Member")), b"FAIL badge owner")) {{
    return 1u8
  }}
  if (!assertEqStr(io.out, en.badge(BadgeRole.Admin), join2("Other: ", isolate("Administrator")), b"FAIL badge admin")) {{
    return 2u8
  }}
  if (!assertEqStr(io.out, en.badge(BadgeRole.Member), join2("Other: ", isolate("Member")), b"FAIL badge member")) {{
    return 3u8
  }}

  // 2. Contradictory defaults across multiple selects in callee
  if (
    !assertEqStr(
      io.out,
      en.wrapDual(WrapDualRole.X),
      join2("X: ", isolate(join3(isolate("FirstC"), " / ", isolate("SecondA")))),
      b"FAIL wrapDual X"
    )
  ) {{
    return 4u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.wrapDual(WrapDualRole.A),
      join2("A: ", isolate(join3(isolate("FirstA"), " / ", isolate("SecondA")))),
      b"FAIL wrapDual A"
    )
  ) {{
    return 5u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.wrapDual(WrapDualRole.C),
      join2("C: ", isolate(join3(isolate("FirstC"), " / ", isolate("SecondC")))),
      b"FAIL wrapDual C"
    )
  ) {{
    return 6u8
  }}

  // 3. 3-level helper-to-helper `TagToTagRemap` (`top -> mid -> leaf`)
  if (
    !assertEqStr(
      io.out,
      en.top(TopK.C),
      join3("TopC(", isolate(join3("MidB(", isolate("A"), ")")), ")"),
      b"FAIL top C"
    )
  ) {{
    return 7u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.top(TopK.A),
      join3("TopO(", isolate(join3("MidA(", isolate("A"), ")")), ")"),
      b"FAIL top A"
    )
  ) {{
    return 8u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.top(TopK.B),
      join3("TopO(", isolate(join3("MidB(", isolate("B"), ")")), ")"),
      b"FAIL top B"
    )
  ) {{
    return 9u8
  }}

  // 4. Scalar type & plural kind overrides across message calls
  if (!assertEqStr(io.out, en.plainN("hi"), join2("Val=", isolate("hi")), b"FAIL plainN")) {{
    return 10u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.asI64(1i64),
      join3("One(", isolate(join2("Val=", isolate("1"))), ")"),
      b"FAIL asI64 1"
    )
  ) {{
    return 11u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.asU64(42u64),
      join2("U64: ", isolate(join2("Val=", isolate("42")))),
      b"FAIL asU64"
    )
  ) {{
    return 12u8
  }}
  val dec = DecimalValue(false, 12u64, 50u64, 2u8)
  if (
    !assertEqStr(
      io.out,
      en.asDec(fmt, dec),
      join2("Dec: ", isolate(join2("Val=", isolate("12.50")))),
      b"FAIL asDec"
    )
  ) {{
    return 13u8
  }}
  val dt = DateTimeValue(2026i32, 4u8, 15u8, 14u8, 30u8, 0u8, 0i16)
  if (
    !assertEqStr(
      io.out,
      en.asDt(fmt, dt),
      join2("Dt: ", isolate(join2("Val=", isolate("2026-04-15")))),
      b"FAIL asDt"
    )
  ) {{
    return 14u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.rankBase(2i64),
      join2(isolate("2"), "th"),
      b"FAIL rankBase cardinal 2"
    )
  ) {{
    return 15u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.rankOrd(2i64),
      join2("Place: ", isolate(join2(isolate("2"), "nd"))),
      b"FAIL rankOrd ordinal 2"
    )
  ) {{
    return 16u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.strRole("admin"),
      join2("Str: ", isolate("Administrator")),
      b"FAIL strRole admin"
    )
  ) {{
    return 17u8
  }}
  if (
    !assertEqStr(
      io.out,
      en.strRole("other"),
      join2("Str: ", isolate("Member")),
      b"FAIL strRole other"
    )
  ) {{
    return 18u8
  }}

  // 5. Transitive fallback override (`ru` overrides `sub`, falls back to `en` for `items`)
  if (
    !assertEqStr(
      io.out,
      en.summary("hi"),
      join3("EnSum(", isolate(join3("EnItems(", isolate(join3("EnSub(", isolate("hi"), ")")), ")")), ")"),
      b"FAIL en summary"
    )
  ) {{
    return 19u8
  }}
  if (
    !assertEqStr(
      io.out,
      ru.summary("hi"),
      join3("RuSum(", isolate(join3("EnItems(", isolate(join3("RuSub(", isolate("hi"), ")")), ")")), ")"),
      b"FAIL ru summary override sub"
    )
  ) {{
    return 20u8
  }}

  // 6. 12-link 4-way branching chain executes cleanly and returns exact large static text
  val chainOut = en.m12(
    M12X12.A,
    M12X11.B,
    M12X10.C,
    M12X9.D,
    M12X8.A,
    M12X7.B,
    M12X6.C,
    M12X5.D,
    M12X4.A,
    M12X3.B,
    M12X2.C,
    M12X1.D,
  )
  if (!assertEqStr(io.out, chainOut, en.m0(), b"FAIL 12-link chain")) {{
    return 21u8
  }}

  io.out.println(b"ok msgcalls")
  0u8
}}
"#
    );
    package.write("tests/msgcalls.clvr", &test_source);
    run_all_clever_checks(&package);
}

#[test]
fn exact_plural_i64_min_emits_safe_expression_and_runs() {
    let package = TempPkg::new("i64_min_exact_plural");
    write_clever_toml(
        &package,
        "demo.i64min",
        "i64min",
        "tests/i64min_test.clvr",
    );

    let config_path = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
use_isolating = false

[codegen]
package = "demo.i64min"
output = "src/i18n.clvr"
"#,
    );

    package.write(
        "locales/en/main.ftl",
        r#"
# @param amount: I64
exact-min = { $amount ->
    [-9223372036854775808] Minimum I64
    [0] Zero
    [one] One
   *[other] Other { $amount }
}
"#,
    );

    let generated = generate_project(&config_path).expect("I64::MIN exact plural project should compile");
    assert!(
        generated.code.contains("(-9223372036854775807i64 -% 1i64)"),
        "expected safe I64::MIN expression in generated code:\n{}",
        generated.code
    );
    assert!(
        !generated.code.contains("-9223372036854775808i64"),
        "must not emit raw -9223372036854775808i64 literal:\n{}",
        generated.code
    );
    write_generated_file(&generated.output_path, &generated.code);

    let test_source = format!(
        r#"import i18n.*
import demo.i64min.*

{CLEVER_ASSERT_HELPERS}
fun main(io: Io): U8 {{
  val minimumI64: I64 = -9223372036854775807i64 -% 1i64
  if (!assertEqStr(io.out, AppLocale.En.exactMin(minimumI64), "Minimum I64", b"FAIL min")) {{
    return 1u8
  }}
  if (!assertEqStr(io.out, AppLocale.En.exactMin(0i64), "Zero", b"FAIL zero")) {{
    return 2u8
  }}
  if (!assertEqStr(io.out, AppLocale.En.exactMin(1i64), "One", b"FAIL one")) {{
    return 3u8
  }}
  if (!assertEqStr(io.out, AppLocale.En.exactMin(-42i64), "Other -42", b"FAIL -42")) {{
    return 4u8
  }}
  io.out.println(b"ok i64min")
  0u8
}}
"#
    );
    package.write("tests/i64min_test.clvr", &test_source);
    run_all_clever_checks(&package);
}

#[test]
fn portuguese_pt_pt_vs_pt_br_cardinal_plurals_compile_and_run() {
    let package = TempPkg::new("pt_pt_vs_pt_br");
    write_clever_toml(&package, "demo.pt", "pt_plurals", "tests/pt_test.clvr");

    let config_path = package.write(
        "clever-i18n.toml",
        r#"
[i18n]
default_locale = "pt-BR"
locales = ["pt-BR", "pt-PT", "pt"]
locales_dir = "locales"
use_isolating = false

[codegen]
package = "demo.pt"
output = "src/i18n.clvr"
"#,
    );

    let ftl = r#"
items = { $count ->
    [one] { $count } item
    [many] { $count } de itens
   *[other] { $count } itens
}

# @param amount: Decimal
decimal-items = { $amount ->
    [one] { NUMBER($amount) } unidade
    [many] { NUMBER($amount) } de unidades
   *[other] { NUMBER($amount) } unidades
}

const-zero = { 0 ->
    [one] singular
   *[other] plural
}
"#;
    package.write("locales/pt-BR/main.ftl", ftl);
    package.write("locales/pt-PT/main.ftl", ftl);
    package.write("locales/pt/main.ftl", ftl);

    let generated = generate_project(&config_path).expect("pt-PT/pt-BR project should compile");
    assert!(
        generated.code.contains("cardinalPt("),
        "expected cardinalPt in generated code:\n{}",
        generated.code
    );
    assert!(
        generated.code.contains("cardinalPtPt("),
        "expected cardinalPtPt in generated code:\n{}",
        generated.code
    );
    write_generated_file(&generated.output_path, &generated.code);

    let test_source = format!(
        r#"import i18n.*
import demo.pt.*

{CLEVER_ASSERT_HELPERS}
fun main(io: Io): U8 {{
  val formatter = basicFormatter()
  val ptBr = AppLocale.PtBr
  val ptPt = AppLocale.PtPt
  val pt = AppLocale.Pt

  // 0: `one` in pt-BR/pt, `other` in pt-PT
  if (!assertEqStr(io.out, ptBr.items(0i64), "0 item", b"FAIL pt-BR 0")) {{ return 1u8 }}
  if (!assertEqStr(io.out, pt.items(0i64), "0 item", b"FAIL pt 0")) {{ return 2u8 }}
  if (!assertEqStr(io.out, ptPt.items(0i64), "0 itens", b"FAIL pt-PT 0")) {{ return 3u8 }}

  // 1: `one` in all three
  if (!assertEqStr(io.out, ptBr.items(1i64), "1 item", b"FAIL pt-BR 1")) {{ return 4u8 }}
  if (!assertEqStr(io.out, ptPt.items(1i64), "1 item", b"FAIL pt-PT 1")) {{ return 5u8 }}

  // 1.0 (v=1): `one` in pt-BR, `other` in pt-PT
  val onePointZero = decimalValue(false, 1u64, 0u64, 1u8)
  if (
    !assertEqStr(
      io.out,
      ptBr.decimalItems(formatter, onePointZero),
      "1.0 unidade",
      b"FAIL pt-BR 1.0"
    )
  ) {{
    return 6u8
  }}
  if (
    !assertEqStr(
      io.out,
      ptPt.decimalItems(formatter, onePointZero),
      "1.0 unidades",
      b"FAIL pt-PT 1.0"
    )
  ) {{
    return 7u8
  }}

  // 1_000_000: `many` in both pt-BR and pt-PT
  if (
    !assertEqStr(
      io.out,
      ptBr.items(1_000_000i64),
      "1000000 de itens",
      b"FAIL pt-BR 1M"
    )
  ) {{
    return 8u8
  }}
  if (
    !assertEqStr(
      io.out,
      ptPt.items(1_000_000i64),
      "1000000 de itens",
      b"FAIL pt-PT 1M"
    )
  ) {{
    return 9u8
  }}

  // Compile-time constant select on 0
  if (!assertEqStr(io.out, ptBr.constZero(), "singular", b"FAIL pt-BR constZero")) {{ return 10u8 }}
  if (!assertEqStr(io.out, ptPt.constZero(), "plural", b"FAIL pt-PT constZero")) {{ return 11u8 }}

  io.out.println(b"ok pt plurals")
  0u8
}}
"#
    );
    package.write("tests/pt_test.clvr", &test_source);
    run_all_clever_checks(&package);
}
