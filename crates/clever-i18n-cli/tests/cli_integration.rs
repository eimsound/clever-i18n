use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

static TEMPORARY_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEMPORARY_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "clever_i18n_cli_it_{label}_{}_{}",
            std::process::id(),
            id
        ));
        if path.exists() {
            let _ = fs::remove_dir_all(&path);
        }
        fs::create_dir_all(&path).expect("should create temp directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_clever-i18n")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn run_cli(arguments: &[&str], current_directory: Option<&Path>) -> Output {
    let mut command = Command::new(cli_bin());
    command.args(arguments);
    if let Some(directory) = current_directory {
        command.current_dir(directory);
    }
    command.output().expect("should spawn clever-i18n binary")
}

fn stdout_str(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_str(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn init_check_gen_drift_and_mtime_preservation_workflow() {
    let temporary = TempDir::new("workflow");
    let project_directory = temporary.path().join("starter");
    let directory_string = project_directory.to_str().unwrap();

    // 1. init
    let output = run_cli(&["init", directory_string, "--package", "starter.l10n"], None);
    assert!(
        output.status.success(),
        "init should succeed:\nstdout: {}\nstderr: {}",
        stdout_str(&output),
        stderr_str(&output)
    );
    assert!(project_directory.join("clever-i18n.toml").is_file());
    assert!(project_directory.join("locales/en/main.ftl").is_file());

    let config_path = project_directory.join("clever-i18n.toml");
    let config_string = config_path.to_str().unwrap();
    let output_file = project_directory.join("src/i18n.clvr");
    assert!(
        fs::read_to_string(&config_path)
            .unwrap()
            .contains("output = \"src/i18n.clvr\""),
        "init should default codegen.output to src/i18n.clvr"
    );

    // 2. check (default config lookup via cwd)
    let output = run_cli(&["check"], Some(&project_directory));
    assert!(
        output.status.success(),
        "check should succeed:\nstdout: {}\nstderr: {}",
        stdout_str(&output),
        stderr_str(&output)
    );
    let check_stdout = stdout_str(&output);
    assert!(check_stdout.contains("1 locale"), "stdout: {check_stdout}");
    assert!(check_stdout.contains("3 entries"), "stdout: {check_stdout}");
    assert!(check_stdout.contains("0 enums"), "stdout: {check_stdout}");

    // 3. gen --check before first gen must report drift and exit 1
    let output = run_cli(&["gen", "-c", config_string, "--check"], None);
    assert_eq!(output.status.code(), Some(1));
    let drift_stderr = stderr_str(&output);
    assert!(
        drift_stderr.contains("generated file is out of date:"),
        "stderr: {drift_stderr}"
    );
    assert!(
        drift_stderr.contains("run clever-i18n gen to update"),
        "stderr: {drift_stderr}"
    );
    assert!(!output_file.exists(), "gen --check must not write files");

    // 4. gen writes file and exits 0
    let output = run_cli(&["gen", "-c", config_string], None);
    assert!(
        output.status.success(),
        "gen should succeed:\nstdout: {}\nstderr: {}",
        stdout_str(&output),
        stderr_str(&output)
    );
    assert!(stdout_str(&output).contains("wrote:"));
    assert!(output_file.is_file());
    assert!(
        !project_directory.join("l10n.clvr").exists()
            && !project_directory.join("i18n.clvr").exists(),
        "gen should write to src/i18n.clvr without leaving a flat file in package root"
    );
    let original_content = fs::read_to_string(&output_file).unwrap();
    assert!(original_content.contains("package starter.l10n"));

    // 5. gen --check now exits 0
    let output = run_cli(&["gen", "-c", config_string, "--check"], None);
    assert!(
        output.status.success(),
        "gen --check should succeed:\nstdout: {}\nstderr: {}",
        stdout_str(&output),
        stderr_str(&output)
    );
    assert!(stdout_str(&output).contains("up to date:"));

    // 6. Modify generated file -> gen --check exits 1
    fs::write(&output_file, format!("{original_content}// manual edit\n")).unwrap();
    let output = run_cli(&["gen", "-c", config_string, "--check"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_str(&output).contains("generated file is out of date:"));

    // 7. gen restores file -> gen --check exits 0
    let output = run_cli(&["gen", "-c", config_string], None);
    assert!(output.status.success());
    assert!(stdout_str(&output).contains("wrote:"));
    assert_eq!(fs::read_to_string(&output_file).unwrap(), original_content);

    let output = run_cli(&["gen", "-c", config_string, "--check"], None);
    assert!(output.status.success());

    // 8. Re-running gen when unchanged preserves file mtime
    let modified_time_before = fs::metadata(&output_file).unwrap().modified().unwrap();
    thread::sleep(Duration::from_millis(50));
    let output = run_cli(&["gen", "-c", config_string], None);
    assert!(output.status.success());
    assert!(
        stdout_str(&output).contains("unchanged:"),
        "expected unchanged message, got: {}",
        stdout_str(&output)
    );
    let modified_time_after = fs::metadata(&output_file).unwrap().modified().unwrap();
    assert_eq!(
        modified_time_before, modified_time_after,
        "idempotent `gen` must not rewrite file or change mtime"
    );
}

#[test]
fn init_refuses_overwrite_without_force_and_validates_flags() {
    let temporary = TempDir::new("init_flags");
    let directory = temporary.path();
    let directory_string = directory.to_str().unwrap();

    // Invalid --default-locale rejected with exit code 2 without creating files
    let output = run_cli(
        &["init", directory_string, "--default-locale", "not!valid"],
        None,
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_str(&output).contains("invalid --default-locale"));
    assert!(!directory.join("clever-i18n.toml").exists());

    // Invalid --package values rejected with exit code 2 without creating files
    for bad_package in ["123bad", "a..b", "", "app.fun", "self", "self.app"] {
        let output = run_cli(&["init", directory_string, "--package", bad_package], None);
        assert_eq!(
            output.status.code(),
            Some(2),
            "invalid --package `{bad_package}` should exit 2"
        );
        assert!(
            stderr_str(&output).contains("invalid --package"),
            "invalid --package `{bad_package}` stderr: {}",
            stderr_str(&output)
        );
        assert!(!directory.join("clever-i18n.toml").exists());
    }

    // Non-leading `self` segment (`app.self`) is valid under Clever 0.2.0 manifest rules
    let app_self_directory = temporary.path().join("app_self_pkg");
    let app_self_output = run_cli(
        &[
            "init",
            app_self_directory.to_str().unwrap(),
            "--package",
            "app.self",
        ],
        None,
    );
    assert!(
        app_self_output.status.success(),
        "init --package app.self should succeed:\nstderr: {}",
        stderr_str(&app_self_output)
    );
    let app_self_config = app_self_directory.join("clever-i18n.toml");
    let app_self_check = run_cli(&["check", "-c", app_self_config.to_str().unwrap()], None);
    assert!(
        app_self_check.status.success(),
        "check for package `app.self` should succeed:\nstderr: {}",
        stderr_str(&app_self_check)
    );

    // Valid non-English locale canonicalized (`zh_hans` -> `zh-Hans`) and immediately checkable
    let output = run_cli(
        &["init", directory_string, "--default-locale", "zh_hans"],
        None,
    );
    assert!(
        output.status.success(),
        "init zh_hans failed:\nstderr: {}",
        stderr_str(&output)
    );
    let ftl_path = directory.join("locales/zh-Hans/main.ftl");
    assert!(ftl_path.is_file());
    let config_path = directory.join("clever-i18n.toml");
    let check_output = run_cli(&["check", "-c", config_path.to_str().unwrap()], None);
    assert!(
        check_output.status.success(),
        "scaffolded zh-Hans project must pass check:\nstderr: {}",
        stderr_str(&check_output)
    );

    // Customize starter file, then confirm init without --force refuses and keeps customization
    let sentinel = "# custom sentinel\nhello = 你好\n";
    fs::write(&ftl_path, sentinel).unwrap();

    let output = run_cli(
        &["init", directory_string, "--default-locale", "zh-Hans"],
        None,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_str(&output).contains("refusing to overwrite"));
    assert_eq!(fs::read_to_string(&ftl_path).unwrap(), sentinel);

    // With --force, overwrite succeeds and passes check + gen
    let output = run_cli(
        &[
            "init",
            directory_string,
            "--default-locale",
            "zh-Hans",
            "--force",
        ],
        None,
    );
    assert!(
        output.status.success(),
        "init --force failed:\nstderr: {}",
        stderr_str(&output)
    );
    assert_ne!(fs::read_to_string(&ftl_path).unwrap(), sentinel);

    let generate_output = run_cli(&["gen", "-c", config_path.to_str().unwrap()], None);
    assert!(
        generate_output.status.success(),
        "gen after init --force failed:\nstderr: {}",
        stderr_str(&generate_output)
    );
}

#[test]
fn gen_creates_nested_output_directories() {
    let temporary = TempDir::new("nested_out");
    let directory = temporary.path();
    fs::create_dir_all(directory.join("locales/en")).unwrap();
    fs::write(
        directory.join("clever-i18n.toml"),
        r#"[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"

[codegen]
output = "generated/deep/l10n.clvr"
"#,
    )
    .unwrap();
    fs::write(directory.join("locales/en/main.ftl"), "hello = Hello!\n").unwrap();

    let config_path = directory.join("clever-i18n.toml");
    let output = run_cli(&["gen", "-c", config_path.to_str().unwrap()], None);
    assert!(
        output.status.success(),
        "gen with nested output dir failed:\nstderr: {}",
        stderr_str(&output)
    );
    assert!(directory.join("generated/deep/l10n.clvr").is_file());
}

#[test]
fn curated_phase1_fixtures_valid_and_invalid() {
    let fixtures = repo_root().join("fixtures/phase1");

    // Valid fixture passes `check`
    let valid_config = fixtures.join("valid/clever-i18n.toml");
    let output = run_cli(&["check", "-c", valid_config.to_str().unwrap()], None);
    assert!(
        output.status.success(),
        "valid fixture should pass check:\nstdout: {}\nstderr: {}",
        stdout_str(&output),
        stderr_str(&output)
    );
    let stdout = stdout_str(&output);
    assert!(stdout.contains("2 locales"), "stdout: {stdout}");
    assert!(stdout.contains("4 entries"), "stdout: {stdout}");

    // Invalid fixtures exit 1 with expected structured error code & file location on stderr
    let invalid_cases = [
        ("broken_syntax", "E2001", "main.ftl:2:1"),
        ("l3_function_call", "E2201", "main.ftl:1:"),
        ("cycle_ref", "E3002", "main.ftl:2:"),
        ("missing_key_strict", "E4001", "fr/main.ftl"),
        ("type_conflict", "E4004", "fr/main.ftl:1:3"),
    ];

    for (name, expected_code, expected_location) in invalid_cases {
        let config_path = fixtures.join("invalid").join(name).join("clever-i18n.toml");
        let config_string = config_path.to_str().unwrap();

        let check_output = run_cli(&["check", "-c", config_string], None);
        assert_eq!(
            check_output.status.code(),
            Some(1),
            "fixture `{name}` check should exit 1"
        );
        let stderr = stderr_str(&check_output);
        assert!(
            stderr.contains(expected_code),
            "fixture `{name}` stderr should contain `{expected_code}`:\n{stderr}"
        );
        assert!(
            stderr.contains(expected_location),
            "fixture `{name}` stderr should contain `{expected_location}`:\n{stderr}"
        );

        let generate_output = run_cli(&["gen", "-c", config_string], None);
        assert_eq!(
            generate_output.status.code(),
            Some(1),
            "fixture `{name}` gen should exit 1"
        );
        assert!(
            stderr_str(&generate_output).contains(expected_code),
            "fixture `{name}` gen stderr should contain `{expected_code}`"
        );
        assert!(
            !fixtures
                .join("invalid")
                .join(name)
                .join("l10n.clvr")
                .exists(),
            "failed gen must not create output file for `{name}`"
        );
    }
}

#[test]
fn io_and_config_read_errors_exit_2() {
    let temporary = TempDir::new("io_exit_2");
    let directory = temporary.path();

    // 1. Missing config file -> exit 2 for both `check` and `gen`
    let missing_config = directory.join("nonexistent.toml");
    let missing_string = missing_config.to_str().unwrap();
    for arguments in [
        vec!["check", "-c", missing_string],
        vec!["gen", "-c", missing_string],
        vec!["gen", "-c", missing_string, "--check"],
    ] {
        let output = run_cli(&arguments, None);
        assert_eq!(
            output.status.code(),
            Some(2),
            "args `{arguments:?}` on missing config should exit 2\nstderr: {}",
            stderr_str(&output)
        );
        assert!(
            stderr_str(&output).contains("failed to read config"),
            "stderr: {}",
            stderr_str(&output)
        );
    }

    // 2. Directory passed as config path -> exit 2 for both `check` and `gen`
    let directory_as_config = directory.join("cfg_dir");
    fs::create_dir_all(&directory_as_config).unwrap();
    let directory_config_string = directory_as_config.to_str().unwrap();
    for arguments in [
        vec!["check", "-c", directory_config_string],
        vec!["gen", "-c", directory_config_string],
    ] {
        let output = run_cli(&arguments, None);
        assert_eq!(
            output.status.code(),
            Some(2),
            "args `{arguments:?}` on directory config should exit 2\nstderr: {}",
            stderr_str(&output)
        );
        assert!(
            stderr_str(&output).contains("failed to read config"),
            "stderr: {}",
            stderr_str(&output)
        );
    }

    // 3. Output path colliding with an existing directory -> exit 2 on `gen --check` and `gen`
    let project_directory = directory.join("out_dir_collision");
    fs::create_dir_all(project_directory.join("locales/en")).unwrap();
    fs::write(
        project_directory.join("clever-i18n.toml"),
        r#"[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"

[codegen]
output = "l10n.clvr"
"#,
    )
    .unwrap();
    fs::write(
        project_directory.join("locales/en/main.ftl"),
        "hello = Hello!\n",
    )
    .unwrap();
    // Create a directory at the configured output file path
    fs::create_dir_all(project_directory.join("l10n.clvr")).unwrap();

    let config_path = project_directory.join("clever-i18n.toml");
    let config_string = config_path.to_str().unwrap();

    let output = run_cli(&["gen", "-c", config_string, "--check"], None);
    assert_eq!(
        output.status.code(),
        Some(2),
        "gen --check with directory at output path should exit 2\nstderr: {}",
        stderr_str(&output)
    );
    assert!(
        stderr_str(&output).contains("failed to read generated file"),
        "stderr: {}",
        stderr_str(&output)
    );

    let output = run_cli(&["gen", "-c", config_string], None);
    assert_eq!(
        output.status.code(),
        Some(2),
        "gen with directory at output path should exit 2\nstderr: {}",
        stderr_str(&output)
    );
    assert!(
        stderr_str(&output).contains("failed to read existing output file"),
        "stderr: {}",
        stderr_str(&output)
    );
}

#[test]
fn init_default_locale_ar_and_ru_pass_check_gen_and_gen_check() {
    for locale in ["ar", "ru"] {
        let temporary = TempDir::new(&format!("init_{locale}"));
        let project_directory = temporary.path().join(locale);
        let directory_string = project_directory.to_str().unwrap();

        let init_output = run_cli(&["init", directory_string, "--default-locale", locale], None);
        assert!(
            init_output.status.success(),
            "init --default-locale {locale} failed:\nstdout: {}\nstderr: {}",
            stdout_str(&init_output),
            stderr_str(&init_output)
        );

        let config_path = project_directory.join("clever-i18n.toml");
        let config_string = config_path.to_str().unwrap();

        let check_output = run_cli(&["check", "-c", config_string], None);
        assert!(
            check_output.status.success(),
            "check for `{locale}` failed:\nstdout: {}\nstderr: {}",
            stdout_str(&check_output),
            stderr_str(&check_output)
        );

        let generate_output = run_cli(&["gen", "-c", config_string], None);
        assert!(
            generate_output.status.success(),
            "gen for `{locale}` failed:\nstdout: {}\nstderr: {}",
            stdout_str(&generate_output),
            stderr_str(&generate_output)
        );
        assert!(
            project_directory.join("src/i18n.clvr").is_file(),
            "gen for `{locale}` should create src/i18n.clvr"
        );

        let generate_check_output = run_cli(&["gen", "-c", config_string, "--check"], None);
        assert!(
            generate_check_output.status.success(),
            "gen --check for `{locale}` failed:\nstdout: {}\nstderr: {}",
            stdout_str(&generate_check_output),
            stderr_str(&generate_check_output)
        );
    }
}

#[test]
fn l2_param_terms_term_attrs_message_refs_and_nested_selects_pass_check_and_gen() {
    let temporary = TempDir::new("l2_valid");
    let directory = temporary.path();
    fs::create_dir_all(directory.join("locales/en")).unwrap();
    fs::create_dir_all(directory.join("locales/de")).unwrap();
    fs::write(
        directory.join("clever-i18n.toml"),
        r#"[i18n]
default_locale = "en"
locales = ["en", "de"]
locales_dir = "locales"
missing_key_policy = "error"

[codegen]
package = "demo.l2"
output = "l10n.clvr"
"#,
    )
    .unwrap();
    fs::write(
        directory.join("locales/en/main.ftl"),
        r#"-brand = CleverLang
    .gender = neuter

title = { -brand }
about = Powered by { -brand(case: "accusative") }
article = { -brand.gender ->
    [masculine] the { -brand }
   *[neuter] the { -brand }
}
banner = Welcome to { title }!
summary = { $gender ->
    [male] { $count ->
        [one] He has 1 item
       *[other] He has { $count } items
    }
   *[female] { $count ->
        [one] She has 1 item
       *[other] She has { $count } items
    }
}
"#,
    )
    .unwrap();
    fs::write(
        directory.join("locales/de/main.ftl"),
        r#"-brand = { $case ->
    [accusative] den CleverLang
   *[nominative] der CleverLang
}
    .gender = masculine

title = { -brand }
about = Unterstützt von { -brand(case: "accusative") }
article = { -brand.gender ->
    [masculine] { -brand }
   *[neuter] das { -brand }
}
banner = Willkommen bei { title }!
summary = { $gender ->
    [male] { $count ->
        [one] Er hat 1 Element
       *[other] Er hat { $count } Elemente
    }
   *[female] { $count ->
        [one] Sie hat 1 Element
       *[other] Sie hat { $count } Elemente
    }
}
"#,
    )
    .unwrap();

    let config_path = directory.join("clever-i18n.toml");
    let config_string = config_path.to_str().unwrap();

    let check_output = run_cli(&["check", "-c", config_string], None);
    assert!(
        check_output.status.success(),
        "L2 check should succeed:\nstdout: {}\nstderr: {}",
        stdout_str(&check_output),
        stderr_str(&check_output)
    );

    let generate_output = run_cli(&["gen", "-c", config_string], None);
    assert!(
        generate_output.status.success(),
        "L2 gen should succeed:\nstdout: {}\nstderr: {}",
        stdout_str(&generate_output),
        stderr_str(&generate_output)
    );
    let generated = fs::read_to_string(directory.join("l10n.clvr")).unwrap();
    assert!(generated.contains("Unterstützt von den CleverLang"));
    assert!(generated.contains("Welcome to \u{2068}CleverLang\u{2069}!"));
}

/// `m1` .. `m{links}`, each selecting among four references to the previous one, so `m{k}` expands
/// to `4^k` copies of `-big`: 64 KiB of control characters, each escaped to four bytes of code.
fn exploding_chain(links: usize) -> String {
    let mut ftl = format!("-big = {}\nm0 = {{ -big }}\n", "\u{1}".repeat(64 * 1024));
    for i in 1..=links {
        let previous = i - 1;
        ftl.push_str(&format!(
            "m{i} = {{ $x{i} ->\n    [a] {{ m{previous} }}\n    [b] {{ m{previous} }}\n    [c] {{ m{previous} }}\n   *[d] {{ m{previous} }}\n}}\n"
        ));
    }
    ftl
}

/// Writes a project of `locales` (the first is the default) and returns its config path.
fn write_project(directory: &Path, locales: &[(&str, &str)]) -> String {
    let tags: Vec<String> = locales
        .iter()
        .map(|(locale, _)| format!("\"{locale}\""))
        .collect();
    fs::write(
        directory.join("clever-i18n.toml"),
        format!(
            "[i18n]\ndefault_locale = \"{}\"\nlocales = [{}]\nlocales_dir = \"locales\"\n\n[codegen]\noutput = \"out.clvr\"\n",
            locales[0].0,
            tags.join(", ")
        ),
    )
    .unwrap();
    fs::create_dir_all(directory.join("locales")).unwrap();
    for (locale, ftl) in locales {
        fs::write(directory.join("locales").join(format!("{locale}.ftl")), ftl).unwrap();
    }
    directory
        .join("clever-i18n.toml")
        .to_str()
        .unwrap()
        .to_owned()
}

/// Codes and first lines of the errors `check` and `gen` report, which must agree and fail.
fn failing_check_and_gen(directory: &Path, config: &str) -> Vec<String> {
    let mut reports = Vec::new();
    for subcommand in ["check", "gen"] {
        let output = run_cli(&[subcommand, "-c", config], None);
        let stderr = stderr_str(&output);
        assert_eq!(
            output.status.code(),
            Some(1),
            "`{subcommand}` must fail:\n{stderr}"
        );
        assert!(
            !directory.join("out.clvr").exists(),
            "`{subcommand}` must not write code"
        );
        reports.push(
            stderr
                .lines()
                .filter(|line| line.starts_with("error["))
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(reports[0], reports[1], "`check` and `gen` must agree");
    reports.swap_remove(0)
}

#[test]
fn message_ref_calls_avoid_exponential_expansion_and_skip_expansion_on_syntax_error() {
    let temporary = TempDir::new("message_ref_calls");
    let directory = temporary.path();

    // Twelve links would be 4^12 copies if inlined, and 25 links would be 4^25 (~10^15). Calling
    // referenced messages keeps compilation and generated code linear in the source size.
    let config = write_project(directory, &[("en", &exploding_chain(25))]);
    for subcommand in ["check", "gen"] {
        let output = run_cli(&[subcommand, "-c", &config], None);
        assert!(
            output.status.success(),
            "`{subcommand}` must succeed on exploding_chain(25):\n{}",
            stderr_str(&output)
        );
    }
    let generated = fs::read_to_string(directory.join("out.clvr")).expect("generated file");
    assert!(
        generated.len() < 1024 * 1024,
        "generated code must stay linear (< 1 MiB), got {} bytes",
        generated.len()
    );
    fs::remove_file(directory.join("out.clvr")).unwrap();

    // A syntax error in another locale skips expansion completely and reports only E2001.
    let start = std::time::Instant::now();
    let config = write_project(
        directory,
        &[
            ("en", &exploding_chain(25)),
            ("de", "m0 = { $unterminated\n"),
        ],
    );
    let errors = failing_check_and_gen(directory, &config);
    let elapsed = start.elapsed();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("error[E2001]"), "{errors:?}");
    assert!(
        elapsed.as_secs_f64() < 2.0,
        "syntax error must short-circuit before expansion (took {elapsed:?})"
    );

    // 31 locales falling back to `en` share `en`'s arms via `else` / helpers with zero blowup.
    let others = "de nl sv da nb fi it es pt el hu tr bg et ca eu gl af sq is fo lb sw zu az ka kk ky uz tk mn";
    let mut locales = vec![("en", exploding_chain(12))];
    locales.extend(others.split(' ').map(|locale| (locale, "m0 = x\n".to_owned())));
    let locales: Vec<(&str, &str)> = locales
        .iter()
        .map(|(locale, ftl)| (*locale, ftl.as_str()))
        .collect();
    let config = write_project(directory, &locales);
    for subcommand in ["check", "gen"] {
        let output = run_cli(&[subcommand, "-c", &config], None);
        assert!(
            output.status.success(),
            "`{subcommand}` must succeed on 32-locale fallback chain:\n{}",
            stderr_str(&output)
        );
    }
    let generated_fallback =
        fs::read_to_string(directory.join("out.clvr")).expect("generated fallback file");
    assert!(
        generated_fallback.len() < 1024 * 1024,
        "32-locale fallback code must stay linear (< 1 MiB), got {} bytes",
        generated_fallback.len()
    );
}
