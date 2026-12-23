# clever-i18n

`clever-i18n` is a standalone, general-purpose internationalization (i18n) runtime library and ahead-of-time (AOT) Mozilla Fluent (`.ftl`) compiler for [CleverLang](https://github.com/cleverlang/cleverlang).

It is completely independent of any UI/GUI framework, OS runtime, or external FFI library, and ships with a lightweight, formally verified CleverLang core runtime (`package i18n`), a CleverLang AOT compiler (`package i18n.compiler`), and a thin Rust CLI/host wrapper around mature Rust parsing crates (`fluent-syntax`, `toml`, `serde`, `clap`).

## Documentation

User documentation is published in English and Simplified Chinese at <https://eimsound.github.io/clever-i18n/> (source in [`docs/index.md`](docs/index.md) and [`docs/zh/index.md`](docs/zh/index.md)). With [`uv`](https://docs.astral.sh/uv/) installed, build the static site locally into `site/` via [`scripts/build-docs.sh`](./scripts/build-docs.sh) (`bash scripts/build-docs.sh`).

## Architecture Overview

`clever-i18n` separates compile-time translation analysis from runtime execution across three cleanly decoupled layers:

1. **CleverLang Core Runtime (`runtime/src/`, `package i18n`)**
   - Depends **only** on CleverLang's built-in standard library (`std`) — zero GUI/UI coupling, zero OS/FFI dependencies, zero floating-point arithmetic, zero runtime `.ftl` parser, and zero bundled CLDR formatting databases.
   - Pure integer/byte algorithms verified with `clever prove`:
     - `runtime/src/locale.clvr` — BCP-47 `Locale` parsing & canonicalization, `impl TextDirection` (`isRtl`) & `impl Locale` (`toTag`, `direction`, `specificity`, `parent`, `fallbackChain`), and locale negotiation (`matchLocale`).
     - `runtime/src/plural.clvr` — Float-free `PluralOperands` (`i`, `v`, `w`, `f`, `t`, `c`), `PluralCategory`, and CLDR cardinal & ordinal rule evaluators (`en`, `de`, `fr`, `ru`, `pl`, `cs`, `ar`, `zh`, `ja`, and more).
     - `runtime/src/bidi.clvr` — Unicode Bidi isolate helpers (FSI `U+2068`, PDI `U+2069`, LRI `U+2066`, RLI `U+2067`) with receiver-lambda `buildString { ... }` and `impl StringBuilder` (`isolated { ... }`, `isolatedDir(...) { ... }`, `addIsolated*`) plus backward-compatible `append*` wrappers.
     - `runtime/src/format.clvr` — Lightweight formatting seam (`trait L10nFormatter`), exact pure-integer fixed-point `DecimalValue` (`impl DecimalValue` with `toPluralOperands` / `toPluralOperandsWithOptions`, safe for `I64.MIN` and `-0.50`) and `DateTimeValue`, `NumberFormatOptions` / `DateTimeFormatOptions`, and zero-dependency `BasicFormatter`.

2. **CleverLang AOT Compiler (`compiler/src/`, `package i18n.compiler`)**
   - Directly depends on `i18n` (`runtime/`), reusing its formally verified BCP-47 `Locale`, CLDR plural evaluators, fixed-point `DecimalValue`, and L3 format option types with zero duplication.
   - Implements all compiler stages in pure CleverLang: Fluent AST lowering & `# @param` / `# @plural` annotation parsing, fallback graph & cycle detection, compile-time L2 partial evaluation & static expansion, L3 `NUMBER(...)` / `DATETIME(...)` option validation, cross-locale completeness & type unification, CleverLang identifier/keyword collision checks (`E1xxx`–`E5xxx`), `init` starter scaffolding, and deterministic `clever fmt`-compliant `.clvr` codegen.
   - Compiled at build time via `clever c --trap=return` + `clever rust --trap=return` into a static C11 library linked into the CLI binary.

3. **Thin Rust Host & CLI (`crates/clever-i18n-core` + `crates/clever-i18n-cli`)**
   - Uses mature Rust crates (`fluent-syntax` for `.ftl` parsing/Unicode unescaping, `toml` + `serde` for `clever-i18n.toml`, `clap` for CLI arguments, and `std::fs` for filesystem I/O & drift checks).
   - Encodes parsed Fluent ASTs over a compact binary wire protocol to `i18n.compiler` and writes the generated `.clvr` files to disk.

## Feature Matrix (L1 / L2 / L3)

| Tier | Capability | Compile-Time / Runtime Strategy |
|---|---|---|
| **L1 (Core)** | Static messages, widget attributes (`.label`), parameterless terms (`-brand`), variable interpolation (`$name`), Bidi FSI/PDI isolation (`use_isolating`), multi-hop locale fallback (`missing_key_policy`), CLDR cardinal/ordinal plurals (`I64`/`U64` + exact numeric overrides), enum & string selectors | AOT codegen to `when` dispatch + `StringBuilder`; pure integer CLDR plural & Bidi helpers in `package i18n` |
| **L2 (Advanced)** | Parameterized terms (`-brand(case: "genitive")`) with strict lexical scope isolation, term attributes as selectors (`-brand.gender`), acyclic message & attribute composition (`{ other }`, `{ other.attr }`) with transitive parameter propagation, arbitrary-depth nested selectors (up to depth 16) | 100% compile-time term partial evaluation & dead-branch elimination, call-based message references (no exponential expansion), cycle/depth/placeable-limit checking (`E3002`/`E3007`); **zero** runtime term tables |
| **L3 (Formatting)** | Built-in `NUMBER(...)` (decimal, currency `symbol`/`code`/`name`, percent, `useGrouping`, `minimumIntegerDigits`, `minimumFractionDigits`, `maximumFractionDigits`, constant literals) and `DATETIME(...)` (`dateStyle`/`timeStyle`, `hour12`, component options `weekday`/`era`/`year`/`month`/`day`/`hour`/`minute`/`second`/`timeZoneName`), `NUMBER(...)`-driven CLDR plural selection, transitive `<F: L10nFormatter>` propagation, fallback active-locale tag forwarding | Lightweight `trait L10nFormatter` seam; entries that do not format values (including pure L1/L2 and selector-only `NUMBER(...)`) emit **zero** `formatter` parameter overhead |

### Diagnostic Codes (`E1xxx`–`E5xxx`)

- **`E1001`–`E1005`** — Config schema/IO errors, invalid/duplicate BCP-47 locale tags, invalid `default_locale`, cyclic/unknown fallback graph, missing or conflicting `.ftl` files.
- **`E2001`, `E2101`–`E2105`, `E2201`** — Fluent syntax errors, feature gates, and unsupported/unknown Fluent function calls (only built-in `NUMBER(...)` and `DATETIME(...)` are permitted).
- **`E3001`–`E3008`** — Unknown term references, cyclic references (`E3002`), missing/multiple `*` default variants, duplicate IDs/keys, invalid `# @param` / `# @plural` annotations (`E3005`), invalid term arguments (`E3006`), max select/expansion depth exceeded or more than 100 placeables written by one message (Fluent's `MAX_PLACEABLES`) (`E3007`), and invalid `NUMBER(...)` / `DATETIME(...)` arguments or options (`E3008`, e.g., `minimumFractionDigits > maximumFractionDigits`, `style: "currency"` without `currency`, or mixing `dateStyle`/`timeStyle` with component options).
- **`E4001`–`E4005`** — Missing keys/attributes under `missing_key_policy = "error"`, orphan non-default keys, cross-locale parameter mismatches, parameter type conflicts (`E4004`), and unknown CLDR plural categories.
- **`E5001`–`E5002`** — Generated CleverLang symbol collisions and unresolvable reserved keyword collisions.

## Lightweight/Heavy Separation & `trait L10nFormatter`

To keep `package i18n` small, auditable, and free of multi-megabyte CLDR formatting tables, L3 formatting follows a **lightweight seam / pluggable host formatter** design:

```clever
// Defined in runtime/src/format.clvr (`package i18n`)
trait L10nFormatter {
  fun formatNumber(
    &this,
    locale: &String,
    value: &DecimalValue,
    options: &NumberFormatOptions,
  ): String
  fun formatDateTime(
    &this,
    locale: &String,
    value: &DateTimeValue,
    options: &DateTimeFormatOptions,
  ): String
}
```

- **Zero overhead for non-formatting messages**: Pure L1/L2 messages and messages that use `NUMBER(...)` solely as a CLDR plural selector never take a `formatter` parameter:
  ```clever
  val title = AppLocale.En.appTitle()                // no formatter parameter
  val settings = AppLocale.De.brandSettings()        // no formatter parameter
  val unit = AppLocale.En.fixedScaleSelector(1i64)   // NUMBER($count, minimumFractionDigits: 2) selector only
  ```
- **Monomorphized generic dispatch for L3 messages**: Entries using `NUMBER(...)` or `DATETIME(...)` (directly or transitively via message references) generate `<F: L10nFormatter>` extension methods:
  ```clever
  import i18n.*
  import l3_formatting.*

  val amount = decimalValue(false, 1234u64, 5u64, 1u8) // 1234.5 (exact, zero float)
  val dt = DateTimeValue(2026i32, 4u8, 15u8, 14u8, 30u8, 5u8, 0i16)

  // 1. Out-of-the-box pure-Clever BasicFormatter (zero external tables):
  val basic = basicFormatter()
  val enTotal = AppLocale.En.invoiceTotal(basic, amount)

  // 2. Host-injected custom formatter (e.g., ICU4X / platform Intl adapter):
  data HostIntlFormatter(val name: String)

  impl L10nFormatter for HostIntlFormatter {
    fun formatNumber(
      &this,
      locale: &String,
      value: &DecimalValue,
      options: &NumberFormatOptions,
    ): String {
      // Dispatch on `locale` ("en", "de", "ru", "zh-Hans", ...) and `options`
      BasicFormatter(",", ".").formatNumber(locale, value, options)
    }

    fun formatDateTime(
      &this,
      locale: &String,
      value: &DateTimeValue,
      options: &DateTimeFormatOptions,
    ): String {
      BasicFormatter(",", ".").formatDateTime(locale, value, options)
    }
  }

  val host = HostIntlFormatter("icu4x-sim")
  val deTotal = AppLocale.De.invoiceTotal(host, amount)
  // Even when `de` falls back to the `en` template for `audit-receipt`,
  // `AppLocale.De.auditReceipt` still passes `"de"` as `locale` to `host`.
  val deAudit = AppLocale.De.auditReceipt(host, amount, dt)
  ```

## Formal Verification (`clever prove`)

All four core runtime modules in `runtime/src/` are machine-checked with `clever prove` (0 `sorry` / `admit` / `axiom`, 0 `FAILED`, **71 / 71** user proof obligations `proven`):

| Module | User Proof Obligations | Status | Verified Properties |
|---|---|---|---|
| `runtime/src/locale.clvr` | 20 (`19` laws + `matchLocale.ensures.0`) | 20/20 `proven` | BCP-47 ASCII normalization idempotence & bounds, disjoint character classes, RTL/LTR resolution determinism, strict fallback specificity decrease & termination within 3 steps, `matchLocale` bounds contract |
| `runtime/src/plural.clvr` | 19 laws | 19/19 `proven` | `pluralOperandsI64` (`I64.MIN`-safe & sign symmetry), `pluralOperandsU64` / `pluralOperandsDecimal` invariants, CLDR cardinal & ordinal boundary specs (`en`, `fr`, `ru`, `pl`, `cs`, `ar`, `other`) |
| `runtime/src/bidi.clvr` | 12 laws | 12/12 `proven` | Exact 3-byte UTF-8 encodings for FSI/PDI/LRI/RLI, pairwise distinct codepoints, isolated length monotonicity & `+6` byte bound, isolate open/close pair & nested depth balance |
| `runtime/src/format.clvr` | 20 laws | 20/20 `proven` | `DecimalValue` construction/scale clamping/`I64.MIN` safety & zero-sign normalization, `effectiveMinFrac`/`effectiveMaxFrac` bounds, decimal-to-plural consistency, `DateTimeValue` field clamping & `hourTo12` range/period consistency, Sakamoto `gregorianWeekday` bounds & anchor dates |
| **Total** | **71** | **71/71 `proven`** | **0 `sorry`, 0 `admit`, 0 `axiom`, 0 `FAILED`** |

## Toolchain Requirements

- **CleverLang `0.4.2` (inherent `impl` blocks & receiver lambdas)**: Pinned at the repository root via `clever-toolchain` (`0.4.2`). Install a checksum-verified release via `scripts/install-clever.sh`, or use the `clever` shim in `~/.clever/bin` (with `~/.local/bin` kept as a fallback in scripts/tests).
- **Built-in `std`**: Uses CleverLang's built-in modular `std` package directly — no sibling `cleverlang` source checkout is required.
- **Rust `>= 1.99.1`**: Verified with Rust `1.99.1` (`rust-version = "1.99.1"` in `Cargo.toml`, matching CI) with `cargo` and `clippy` for `crates/clever-i18n-core` and `crates/clever-i18n-cli`.
- **Lean `v4.34.0` (for `scripts/verify.sh prove` / uncached `clever prove`)**: Clever `0.4.2`'s `toolchain.toml` requires external Lean `v4.34.0` to discharge uncached formal proofs. Install it via `scripts/install-lean.sh` (checksum-verified from `leanprover/lean4` releases), `elan toolchain install leanprover/lean4:v4.34.0`, or by setting `CLEVER_LEAN` to a Lean `v4.34.0` executable. Lean is **not** required when running non-prove steps only (for example, `./scripts/verify.sh prereqs fmt check clippy test examples`).
- **Testing & Proving Division of Labor**:
  - `clever test-pkg <dir>` compiles and executes the native C-backend `[[test]]` suites declared in `clever.toml` (`runtime`, `compiler`, `examples/basic`, `examples/l2_advanced`, `examples/l3_formatting`).
  - `clever prove runtime` (or `clever prove runtime/src/<mod>.clvr --incremental`) discharges machine-checked `law`s and `requires`/`ensures` contracts across the package or per module.
  - `clever test runtime` runs in-source `test "..."` blocks and property-tests laws under the Clever package test runner.

## Repository Layout

- `clever-toolchain` — Pins CleverLang toolchain version (`0.4.2`, with inherent `impl` blocks and receiver lambdas) for all packages in this repository
- `runtime/` — CleverLang core runtime package (`package i18n`) with `src/` directory module layout (`runtime/src/{locale,plural,bidi,format}.clvr`) and `runtime/tests/*.clvr`
- `compiler/` — CleverLang AOT compiler package (`package i18n.compiler`), one file per concern in `compiler/src/`, grouped by stage: `lower*` (Fluent AST → raw IR), `expand*` (compile-time evaluation), `typecheck*` (parameter inference → validated IR), `validate` (project checks), `codegen`; `api.clvr` is the entry point used by `build.rs`
- `crates/clever-i18n-core/` — Rust AOT compiler library (config, BCP-47 graph, Fluent parser, IR, CLDR plural evaluator, type checker, L2/L3 validator, CleverLang codegen)
- `crates/clever-i18n-cli/` — `clever-i18n` CLI binary (`init`, `check`, `gen`) and CLI integration tests
- `examples/basic/` — 6-locale L1 end-to-end CleverLang example (`examples/basic/src/i18n.clvr`, `en`, `zh-Hans`, `zh-Hant-TW`, `ar`, `ru`, `pl`)
- `examples/l2_advanced/` — 4-locale L2 advanced CleverLang example (`examples/l2_advanced/src/i18n.clvr`, `en`, `de`, `ru`, `zh-Hans`)
- `examples/l3_formatting/` — 4-locale L3 formatting CleverLang example (`examples/l3_formatting/src/i18n.clvr`, `en`, `de`, `ru`, `zh-Hans`) with `BasicFormatter` and custom `HostIntlFormatter`
- `fixtures/phase1/` — Curated valid and invalid Phase 1 test fixtures
- `fixtures/fluent-fixtures/` — Vendored Mozilla official `projectfluent/fluent` syntax fixture corpus (39 `.ftl` files, Apache-2.0)
- `scripts/install-clever.sh` — Checksum-pinned CleverLang release installer (reads `./clever-toolchain`)
- `scripts/install-lean.sh` — Checksum-pinned Lean 4 release installer (reads Clever's `toolchain.toml`)
- `scripts/verify.sh` — Single-entry verification script (same gates run by CI)
- `scripts/verify_phase1.sh` — Phase 1 verification gate
- `scripts/verify_phase2.sh` — Phase 1 + Phase 2 verification gate
- `scripts/verify_phase3.sh` — Full Phase 1 + Phase 2 + Phase 3 release verification gate

## Build Times

`crates/clever-i18n-core/build.rs` turns `compiler/src/api.clvr` into a static library and Rust declarations of its exports. It runs `clever rust --trap=return` on a second thread while `clever c --trap=return --cache`, the C compiler and `ar` run one after the other on the main thread, and it reports every failed step together once both threads have finished.

- **Clever's content cache**: `clever c --cache` stores the generated C under `$CLEVER_CACHE/units` when `CLEVER_CACHE` is set, else under `${XDG_CACHE_HOME:-~/.cache}/clever/units`, keyed by the compiler binary and the complete source. A clean target directory or a new worktree of an already compiled source state gets byte-identical C without running the Clever front end and optimizer. Each compiled source state adds one entry of about 12 MB; delete the directory to reclaim the space.
- **C optimization level**: unoptimized Cargo profiles (`dev`, `test`) compile the generated C at `-Og`, optimized profiles (`release`) at `-O2`. Generated C is one translation unit of about 350,000 lines; measured with gcc 14 on 16 cores:

  | C flags | `cc` time | `check` / `gen`, fluent-combo (2 locales, 814 entries) | `check` / `gen`, same catalog in 16 locales |
  |---|---|---|---|
  | `-O2` | about 22 s | 10 / 11 ms | 55–65 / 62 ms |
  | `-O1` | about 9 s | 10 / 11 ms | 56–58 / 63–66 ms |
  | `-Og` | about 7 s | 10 / 12 ms | 62 / 68 ms |
  | `-O0` | about 7 s | 36 / 44 ms | 228 / 276–315 ms |

- A cold `cargo build -p clever-i18n-cli` with an empty Clever cache spends most of its time in `clever c` (about 14 s) followed by `cc`. `clever rust` (about 10 s, it has no cache) overlaps both. With a warm cache, `clever rust` and `cc` bound the build script.

## CLI Quickstart

```sh
# 1. Scaffold a new i18n project
cargo run -p clever-i18n-cli -- init my-app --package my.app --default-locale en

# 2. Validate clever-i18n.toml and all .ftl locale resources
cargo run -p clever-i18n-cli -- check -c my-app/clever-i18n.toml

# 3. Generate strongly typed CleverLang (.clvr) code (only writes if changed)
cargo run -p clever-i18n-cli -- gen -c my-app/clever-i18n.toml

# 4. CI drift detection (exits 1 if generated file is missing or out of date)
cargo run -p clever-i18n-cli -- gen --check -c my-app/clever-i18n.toml
```

### `clever-i18n init` Options

- `DIR` — target directory (defaults to `.`; scaffolds `clever-i18n.toml` targeting `src/i18n.clvr` and `locales/<default-locale>/main.ftl`)
- `--package <NAME>` — optional CleverLang `package` header for generated code (e.g. `demo.basic`; leading `self` is rejected as reserved in CleverLang)
- `--default-locale <TAG>` — default BCP-47 locale tag (validated and canonicalized; defaults to `en`)
- `--force` — allow overwriting existing `clever-i18n.toml` or starter `.ftl` files

### Exit Codes

- `0` — success
- `1` — validation, parse, type, or completeness error; `gen --check` drift; or `init` refusing to overwrite existing files without `--force`
- `2` — CLI usage/argument error (e.g. invalid flags, `--default-locale`, or `--package`), missing/unreadable config path, or filesystem I/O error

## Configuration (`clever-i18n.toml`)

```toml
[i18n]
default_locale = "en"
locales = ["en", "de", "ru", "zh-Hans"]
locales_dir = "locales"          # supports <dir>/<locale>/*.ftl or <dir>/<locale>.ftl
use_isolating = true             # wrap compound interpolations with FSI/PDI isolates
missing_key_policy = "fallback"  # "error" (strict) | "fallback" (compile-time static binding)

[fallbacks]
# Optional explicit fallback chains (default falls back to default_locale)

[codegen]
package = "l3_formatting"        # optional CleverLang package header
output = "src/i18n.clvr"         # relative to clever-i18n.toml
locale_enum = "AppLocale"        # generated locale enum name
```

## Fluent Comment Annotations (`# @param` & `# @plural`)

Most parameter types are inferred automatically from usage across locales (`DecimalValue` for `NUMBER(...)`, `DateTimeValue` for `DATETIME(...)`, `I64` for integer plural selectors, generated `enum` for discrete string selectors, `&String` for text interpolation). Explicit overrides are supported via message comments:

```fluent
# Explicit integer, decimal, or date-time parameter types:
# @param bytes: U64
# @param count: Decimal
# @param at: DateTime

# Explicit discrete enum variants:
# @param role: Enum(admin, editor, guest)

# Explicit string-matched select (keeps `&String` instead of generating an enum):
# @param tier: String

# Ordinal plural rules (unscoped `# @plural ordinal` or scoped `# @plural rank: ordinal`):
# @plural ordinal
```

## End-to-End Examples

1. **L1 Multi-Locale Example (`examples/basic/`)**
   - 6 locales (`en`, `zh-Hans`, `zh-Hant-TW`, `ar`, `ru`, `pl`): parameterless terms, widget attributes, multi-hop fallback (`zh-Hant-TW` → `zh-Hans` → `en`), cardinal/ordinal CLDR plurals, strongly typed enum selectors, RTL `TextDirection`, and exact FSI/PDI bytes.
2. **L2 Advanced Multilingual Example (`examples/l2_advanced/`)**
   - 4 locales (`en`, `de`, `ru`, `zh-Hans`, `missing_key_policy = "error"`): grammatical case declension via parameterized terms, compile-time `-brand.gender` agreement with zero dead branches, acyclic message/attribute composition with transitive parameter propagation, and 2-level nested `Gender × Plural` selectors.
3. **L3 Full Formatting Example (`examples/l3_formatting/`)**
   - 4 locales (`en`, `de`, `ru`, `zh-Hans`, `missing_key_policy = "fallback"`):
     - Pure L1/L2 messages and selector-only `NUMBER($count, minimumFractionDigits: 2)` coexisting with zero `formatter` parameter overhead
     - Currency (`USD`/`EUR`/`RUB`/`CNY`, `symbol` and `code`), percentage (`style: "percent", maximumFractionDigits: 1`), grouping/fraction control (`useGrouping: "false"`, `minimumFractionDigits`/`maximumFractionDigits`), `NUMBER(...)` driving both CLDR plural selection and formatted output, and constant literal `NUMBER(1234.5, ...)`
     - `DATETIME(...)` preset styles (`dateStyle`/`timeStyle` + `hour12: "true"` / `"false"`) and component options (`weekday`, `year`, `month`, `day`)
     - Transitive message references automatically forwarding `<F: L10nFormatter>`, plus fallback locale tag propagation (`AppLocale.De.auditReceipt` inherits the `en` template while still passing `"de"` to `L10nFormatter`)
     - End-to-end test suite (`examples/l3_formatting/tests/l3_e2e_test.clvr`) exercising both built-in `BasicFormatter` and a custom `HostIntlFormatter` with 100% coverage of all generated public APIs.

Quick run:

```sh
cargo run -p clever-i18n-cli -- check -c examples/l3_formatting/clever-i18n.toml
cargo run -p clever-i18n-cli -- gen --check -c examples/l3_formatting/clever-i18n.toml
clever test-pkg examples/l3_formatting
```

## Verification Gates

Run the single-entry verification script (the same steps executed by CI) or any phase verification script from either the repository root or an external working directory:

```sh
# Full verification suite (prereqs, fmt, check, clippy, test, examples, prove)
./scripts/verify.sh

# Run specific steps only (see `./scripts/verify.sh --list`)
./scripts/verify.sh fmt check clippy test

# Phase-by-phase verification scripts
./scripts/verify_phase1.sh
./scripts/verify_phase2.sh
./scripts/verify_phase3.sh
```

## License

`clever-i18n` is licensed under the MIT License ([`LICENSE`](LICENSE)). Third-party material and notices (including the vendored Mozilla Fluent test fixtures under Apache-2.0) are documented in [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md).
