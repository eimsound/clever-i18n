# CLI and configuration

The `clever-i18n` CLI binary (crate `clever-i18n-cli`) provides three subcommands (`init`, `check`, and `gen`) backed by `clever-i18n-core` and `package i18n.compiler`.

## CLI commands

Run the binary directly once installed, or via Cargo from the repository root:

```bash
cargo run -p clever-i18n-cli -- --help
```

### `clever-i18n init`

Creates a minimal `clever-i18n.toml` and starter `.ftl` file under the target directory.

```bash
clever-i18n init [DIR] [--package <NAME>] [--default-locale <TAG>] [--force]
```

| Argument or option | Default | Description |
| --- | --- | --- |
| `DIR` | `.` | Target directory where `clever-i18n.toml` and `locales/<canonical-locale>/main.ftl` are written |
| `--package <NAME>` | None | Optional CleverLang `package` header written to `[codegen].package` (for example `app.i18n`). Leading `self` and invalid or reserved identifier segments are rejected with exit code `2` |
| `--default-locale <TAG>` | `en` | Default BCP-47 locale tag, validated and canonicalized before creating files. Invalid tags exit with code `2` |
| `--force` | `false` | Overwrite an existing `clever-i18n.toml` or starter `main.ftl`. Without `--force`, existing files abort with exit code `1` |

### `clever-i18n check`

Validates `clever-i18n.toml`, the BCP-47 fallback graph, `.ftl` file discovery, Fluent syntax, L2 term evaluation, L3 format options, cross-locale completeness, parameter types, and CleverLang identifier collisions without writing output files.

```bash
clever-i18n check [-c|--config <PATH>]
```

| Option | Default | Description |
| --- | --- | --- |
| `-c`, `--config <PATH>` | `clever-i18n.toml` | Path to the manifest file |

On success, `check` prints a summary line to standard output:

```text
ok: 6 locales, 9 entries, 1 enum (examples/basic/clever-i18n.toml)
```

### `clever-i18n gen`

Runs full validation and generates formatted CleverLang source code at `[codegen].output` (resolved relative to the directory containing `clever-i18n.toml` unless absolute).

```bash
clever-i18n gen [-c|--config <PATH>] [--check]
```

| Option | Default | Description |
| --- | --- | --- |
| `-c`, `--config <PATH>` | `clever-i18n.toml` | Path to the manifest file |
| `--check` | `false` | Compare generated output against the existing file without writing. Prints `up to date: ...` and exits `0` on an exact byte match; prints an out-of-date message and exits `1` if the file is missing or differs |

Without `--check`, `gen` creates parent directories if needed and writes the file only when its bytes differ from disk (`wrote: ...` when updated, `unchanged: ...` when already identical).

## Exit codes

| Exit code | Meaning |
| --- | --- |
| `0` | Command succeeded (`check` passed, `gen` wrote or matched existing file, `gen --check` is up to date, or `init` scaffolded files) |
| `1` | Compiler or validation diagnostic error (`E1001` through `E5002`, including unreadable or invalid UTF-8 `.ftl` files which emit `E1005`), `gen --check` detected missing or drifted output, or `init` refused to overwrite existing files without `--force` |
| `2` | CLI argument or usage error (including invalid `--default-locale` or `--package`), missing or unreadable config file (`error: failed to read config`, without `E1001`), or filesystem I/O failure when reading or writing generated output or creating output directories |

## Configuration file (`clever-i18n.toml`)

`clever-i18n.toml` uses strict schema deserialization (`deny_unknown_fields`). Any unrecognized section or key fails with `E1001`.

```toml title="clever-i18n.toml"
[i18n]
default_locale = "en"
locales = ["en", "zh-Hans", "zh-Hant-TW", "ar", "ru", "pl"]
locales_dir = "locales"
use_isolating = true
missing_key_policy = "fallback"

[fallbacks]
"zh-Hant-TW" = ["zh-Hans", "en"]

[codegen]
package = "demo.basic"
output = "src/i18n.clvr"
locale_enum = "AppLocale"
```

### `[i18n]` section

| Key | Type | Required or default | Description |
| --- | --- | --- | --- |
| `default_locale` | String | Required | Canonicalized BCP-47 tag of the primary locale; must be listed in `locales` (`E1003`) |
| `locales` | Array of strings | Required | All configured BCP-47 locale tags; duplicate canonical tags fail with `E1002` |
| `locales_dir` | Path string | `"locales"` | Directory containing locale `.ftl` resources, resolved relative to `clever-i18n.toml` unless absolute; cannot be empty (`E1001`) |
| `use_isolating` | Boolean | `true` | Wrap interpolated placeables in compound patterns with Unicode FSI (`U+2068`) and PDI (`U+2069`) |
| `missing_key_policy` | `"fallback"` or `"error"` | `"fallback"` | `"fallback"` statically binds missing keys to the nearest ancestor in the fallback chain; `"error"` rejects missing keys or attributes with `E4001` |

### `[fallbacks]` section

Optional table mapping a configured BCP-47 locale tag to an ordered list of fallback target locale tags.

- Every source and target tag must be valid BCP-47 (`E1002`) and present in `i18n.locales` (`E1004`).
- Duplicate canonical fallback sources (for example `de = ["fr"]` and `DE = ["fr"]`) fail with `E1004`; duplicate fallback targets (for example `["fr", "FR"]`) are accepted and deduplicated.
- `default_locale` is appended automatically at the end of every non-default chain. It cannot have custom targets of its own and cannot appear before another target in a fallback list (`E1004`).
- Cycles across explicit rules and implicit BCP-47 parent relationships fail with `E1004`.

### `[codegen]` section

| Key | Type | Required or default | Description |
| --- | --- | --- | --- |
| `package` | String | Omitted (none) | Optional CleverLang `package <name>` header at the top of the generated file; cannot be empty when set (`E1001`) |
| `output` | Path string | `"src/i18n.clvr"` | Output file path, resolved relative to `clever-i18n.toml` unless absolute; cannot be empty (`E1001`) |
| `locale_enum` | String | `"AppLocale"` | Name of the generated `@derive(Eq, Show) enum <Name>: U16`; cannot be empty (`E1001`) |

## Locale file discovery

For each canonical locale tag in `i18n.locales`, `clever-i18n` looks under `i18n.locales_dir` for one of two layouts:

1. **Directory layout.** Place files under `<locales_dir>/<canonical-tag>/**/*.ftl`. The CLI scans directories recursively in sorted path order and ignores non-`.ftl` files. Each locale directory must contain at least one `.ftl` file.
2. **Single-file layout.** Place a single file at `<locales_dir>/<canonical-tag>.ftl`.

Path names must match canonical BCP-47 casing (for example `zh-Hans`, not `zh_hans`). Having neither layout, an empty locale directory, unreadable or invalid UTF-8 `.ftl` files, or both layouts for the same locale emits `E1005` (exit `1`). An empty `.ftl` file is valid and succeeds (`exit 0`, `0 entries`).

## Generated module API

A generated `.clvr` file imports `i18n.*` and exports:

- `@derive(Eq, Show) enum <LocaleEnum>: U16` with one PascalCase variant per configured locale in declaration order.
- `@derive(Eq, Show) enum <Entry><Param>: U16` for each discrete non-plural select parameter. Adding `# @param tier: String` emits `tier: &String` with zero generated selector enums.
- `fun resolve<LocaleEnum>(locale: &Locale): <LocaleEnum>` matching a parsed `Locale` by walking its `parent()` chain and returning the default locale if no configured tag matches.
- `fun parse<LocaleEnum>(tag: &String): <LocaleEnum>` parsing a raw BCP-47 string via `parseLocale` and returning the default locale on parse error or unknown tag.
- `impl <LocaleEnum>` defines the locale methods:
    - `fun toTag(&this): String` returns the canonical BCP-47 tag.
    - `fun direction(&this): TextDirection` returns `TextDirection.Rtl` or `TextDirection.Ltr`.
    - One method is generated per message value or attribute. Methods that format values via `NUMBER(...)`, `DATETIME(...)`, or plain `Decimal` or `DateTime` interpolation (for example `# @param price: Decimal` with `total = { $price }`), directly or through a referenced message, have the signature `fun <F: L10nFormatter> methodName(&this, formatter: &F, ...): String` (for example `fun <F: L10nFormatter> total(&this, formatter: &F, price: &DecimalValue): String`). All other methods, including selector-only `NUMBER(...)`, omit `<F: L10nFormatter>` and `formatter`.

## Verification scripts

Run the repository verification gates with `scripts/verify.sh`:

```bash
# Run all 7 steps in order
./scripts/verify.sh

# List available steps
./scripts/verify.sh --list

# Run selected steps only (does not require Lean)
./scripts/verify.sh prereqs fmt check clippy test examples
```

| Step | What it checks |
| --- | --- |
| `prereqs` | Required system tools, pinned `clever` matching `clever-toolchain` (`0.3.0`), `rustc`, `cargo`, `clippy`, and `lean` when `prove` is requested or `CLEVER_I18N_VERIFY_REQUIRE_LEAN=1` |
| `fmt` | `clever fmt --check` on all tracked `.clvr` files under `runtime/`, `compiler/`, and `examples/` |
| `check` | Parallel `clever check` on all `.clvr` files under `runtime/`, `compiler/`, and `examples/` |
| `clippy` | `cargo clippy --locked --workspace --all-targets -- -D warnings` |
| `test` | `cargo test --locked --workspace` (core unit tests, 39 vendored Mozilla Fluent conformance fixtures, codegen tests, CLI integration tests) |
| `examples` | CLI `check` and `gen --check` on the three example packages (`examples/basic`, `examples/l2_advanced`, `examples/l3_formatting`), plus `clever lock` and `clever test-pkg` across all five packages (`runtime`, `compiler`, `examples/basic`, `examples/l2_advanced`, `examples/l3_formatting`) |
| `prove` | Zero `sorry`/`admit`/`axiom` scan plus `clever prove --incremental` across all four core runtime modules (minimum 71 proven user obligations, allowing derived `Eq`/`Ord` obligations to remain `unproven`) |

Supported environment variables for `scripts/verify.sh`:

| Variable | Behavior |
| --- | --- |
| `CLEVER_I18N_VERIFY_JOBS` | Parallel worker count for `clever check` (default: `min(nproc, 4)`) |
| `CLEVER_I18N_VERIFY_REQUIRE_LEAN` | Set to `1` to require Lean `v4.34.0` during `prereqs` even if `prove` is not listed |
| `CLEVER_I18N_VERIFY_LOG_DIR` | Keep per-step logs in a subdirectory instead of a temporary directory removed on success |
| `CLEVER_I18N_TIMEOUT_<STEP>` | Per-command timeout override in seconds for that step (for example `CLEVER_I18N_TIMEOUT_TEST=1800`) |
| `CLEVER`, `CLEVER_BIN` | Explicit `clever` executable path (verified against `clever-toolchain`) |
| `CLEVER_LEAN` | Explicit `lean` executable path for `prove` |

Phase-scoped wrappers are also available at `scripts/verify_phase1.sh`, `scripts/verify_phase2.sh`, and `scripts/verify_phase3.sh`.
