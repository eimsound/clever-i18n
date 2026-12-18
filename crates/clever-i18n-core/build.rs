//! Compiles the Clever i18n compiler (`compiler/src/api.clvr`) into a static library and Rust
//! declarations of its exports.
//!
//! Two independent `clever` processes run at the same time: `clever rust` (the declarations) on a
//! second thread, and `clever c` followed by the C compiler and the archiver on this one, so the
//! declarations overlap the whole C pipeline. `clever c` runs with `--cache`, the compiler's
//! content-addressed cache (`$CLEVER_CACHE/units` when `CLEVER_CACHE` is set, else the user cache
//! directory): a source state compiled before, in any target directory, skips the Clever front end
//! and optimizer and writes byte-identical C.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

fn should_skip_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|file_name| file_name.to_str())
        .is_some_and(|name| name.starts_with('.') || matches!(name, "target" | "build" | "out"))
}

fn collect_watches(directory: &Path, watched: &mut BTreeSet<PathBuf>) {
    if !directory.is_dir() {
        return;
    }
    let manifest = directory.join("clever.toml");
    if manifest.is_file() {
        watched.insert(manifest);
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|item| item.path()))
        .collect();
    paths.sort();

    for path in paths {
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            if !should_skip_dir(&path) {
                collect_watches(&path, watched);
            }
        } else if metadata.is_file()
            && path.extension().and_then(|extension| extension.to_str()) == Some("clvr")
        {
            watched.insert(path);
        }
    }
}

fn resolve_clever_bin() -> PathBuf {
    if let Ok(raw) = env::var("CLEVER_BIN")
        && !raw.trim().is_empty()
    {
        return PathBuf::from(raw);
    }
    if Command::new("clever")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
    {
        return PathBuf::from("clever");
    }
    if let Ok(home) = env::var("HOME") {
        let home_directory = PathBuf::from(home);
        for relative_path in [".clever/bin/clever", ".local/bin/clever"] {
            let candidate = home_directory.join(relative_path);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("clever")
}

/// The C optimization level for Cargo's `OPT_LEVEL` of the profile being built.
///
/// Unoptimized Cargo profiles (`dev`, `test`) compile the generated C at `-Og`: on this single large
/// translation unit it takes about a third of the time of `-O2`, and `check` and `gen` run as fast
/// as with `-O2` (README, "Build Times"). Every optimized profile uses `-O2`.
fn c_optimization_flag() -> &'static str {
    match env::var("OPT_LEVEL").as_deref() {
        Ok("0") => "-Og",
        _ => "-O2",
    }
}

/// Runs `command` to completion with its output captured, so the output of concurrent steps never
/// interleaves.
///
/// On success the output (warnings) is copied to this script's standard error, never to standard
/// output, where Cargo reads `cargo:` directives. When the command cannot start or exits
/// unsuccessfully, the returned description of the failure (the full command line, its exit status)
/// carries the output instead.
fn run_step(command: &mut Command) -> Result<(), String> {
    let output = command
        .output()
        .map_err(|error| format!("{command:?}: failed to start: {error}"))?;
    let mut captured = output.stdout;
    captured.extend_from_slice(&output.stderr);
    if output.status.success() {
        let mut standard_error = io::stderr().lock();
        let _ = standard_error.write_all(&captured);
        let _ = standard_error.flush();
        Ok(())
    } else {
        Err(format!(
            "{command:?}: exited with {}\n{}",
            output.status,
            String::from_utf8_lossy(&captured).trim_end()
        ))
    }
}

struct LibraryPaths {
    c_source: PathBuf,
    object: PathBuf,
    library: PathBuf,
}

/// `clever c`, the C compiler and the archiver, one after the other.
fn build_static_library(
    clever_binary: &Path,
    repository_root: &Path,
    entry_source_path: &Path,
    paths: &LibraryPaths,
) -> Result<(), String> {
    run_step(
        Command::new(clever_binary)
            .current_dir(repository_root)
            .arg("c")
            .arg(entry_source_path)
            .arg("--trap=return")
            .arg("--cache")
            .arg("-o")
            .arg(&paths.c_source),
    )?;

    let c_compiler_binary = env::var("CC").unwrap_or_else(|_| "cc".to_owned());
    run_step(
        Command::new(&c_compiler_binary)
            .arg("-std=c11")
            .arg(c_optimization_flag())
            .arg("-Wno-unknown-pragmas")
            .arg("-Wno-unused-function")
            .arg("-Wno-unused-variable")
            .arg("-c")
            .arg(&paths.c_source)
            .arg("-o")
            .arg(&paths.object),
    )?;

    let _ = fs::remove_file(&paths.library);
    let archiver_binary = env::var("AR").unwrap_or_else(|_| "ar".to_owned());
    run_step(
        Command::new(&archiver_binary)
            .arg("rcs")
            .arg(&paths.library)
            .arg(&paths.object),
    )
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CLEVER_BIN");
    println!("cargo:rerun-if-env-changed=CLEVER_TOOLCHAIN_VERSION");
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=AR");

    let manifest_directory =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"));
    let repository_root = manifest_directory
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf();

    let mut watched = BTreeSet::new();
    let toolchain_file = repository_root.join("clever-toolchain");
    if toolchain_file.is_file() {
        watched.insert(toolchain_file);
    }
    collect_watches(&repository_root.join("runtime"), &mut watched);
    collect_watches(&repository_root.join("compiler"), &mut watched);
    for path in watched {
        println!("cargo:rerun-if-changed={}", path.display());
    }

    // Relative to the repository root, where `clever` runs: the source level of its content cache
    // is keyed by this path, so every checkout of the same sources shares one entry.
    let entry_source_path = Path::new("compiler/src/api.clvr");
    assert!(
        repository_root.join(entry_source_path).is_file(),
        "expected Clever compiler entry at {}",
        repository_root.join(entry_source_path).display()
    );

    let output_directory = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR must be set"));
    let library_paths = LibraryPaths {
        c_source: output_directory.join("i18n_compiler.c"),
        object: output_directory.join("i18n_compiler.o"),
        library: output_directory.join("libi18n_compiler.a"),
    };
    let rust_bindings_path = output_directory.join("i18n_compiler_bindings.rs");

    let clever_binary = resolve_clever_bin();

    let (bindings_result, library_result) = thread::scope(|scope| {
        let bindings = scope.spawn(|| {
            run_step(
                Command::new(&clever_binary)
                    .current_dir(&repository_root)
                    .arg("rust")
                    .arg(entry_source_path)
                    .arg("--trap=return")
                    .arg("-o")
                    .arg(&rust_bindings_path),
            )
        });
        let library = build_static_library(
            &clever_binary,
            &repository_root,
            entry_source_path,
            &library_paths,
        );
        let bindings = bindings
            .join()
            .unwrap_or_else(|_| Err("the `clever rust` thread panicked".to_owned()));
        (bindings, library)
    });

    let results = [library_result, bindings_result];
    let step_count = results.len();
    let failures: Vec<String> = results.into_iter().filter_map(Result::err).collect();
    if !failures.is_empty() {
        panic!(
            "building the Clever i18n compiler failed ({} of {step_count} concurrent steps):\n\n{}",
            failures.len(),
            failures.join("\n\n")
        );
    }

    println!(
        "cargo:rustc-link-search=native={}",
        output_directory.display()
    );
    println!("cargo:rustc-link-lib=static=i18n_compiler");
}
