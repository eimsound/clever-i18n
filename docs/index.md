# clever-i18n

`clever-i18n` is an ahead-of-time (AOT) Mozilla Fluent (`.ftl`) compiler and internationalization runtime for [CleverLang](https://github.com/cleverlang/cleverlang). It compiles `.ftl` translation catalogs and a `clever-i18n.toml` manifest into typed CleverLang source code, paired with a core runtime (`package i18n`) that depends only on CleverLang's standard library (`std`).

Applications using `package i18n` link no UI framework, no OS internationalization library, no runtime `.ftl` parser, no floating-point arithmetic, and no bundled CLDR formatting database. All four core runtime modules in `runtime/src/` are machine-checked with `clever prove` across 71 user proof obligations.

## Architecture

```mermaid
flowchart LR
  subgraph Inputs["Project inputs"]
    TOML["clever-i18n.toml"]
    FTL["locales/**/*.ftl"]
  end

  subgraph Host["Rust host and CLI (clever-i18n-cli)"]
    PARSE["fluent-syntax, toml, serde, clap"]
    WIRE["Compact binary wire encoder"]
  end

  subgraph Compiler["CleverLang AOT compiler (package i18n.compiler)"]
    LOWER["AST lowering and @param / @plural parsing"]
    EXPAND["Fallback graph, L2 term evaluation, limit checks"]
    TYPE["Cross-locale type inference and L3 option validation"]
    CODEGEN["Deterministic clever fmt codegen"]
  end

  subgraph Output["Application code"]
    GEN["Generated src/i18n.clvr"]
    RUNTIME["Core runtime (package i18n)"]
    APP["CleverLang application"]
  end

  TOML --> PARSE
  FTL --> PARSE
  PARSE --> WIRE
  WIRE --> LOWER
  LOWER --> EXPAND
  EXPAND --> TYPE
  TYPE --> CODEGEN
  CODEGEN --> GEN
  GEN --> APP
  RUNTIME --> APP
```

The repository separates compile-time analysis from runtime execution across three layers:

- **Core runtime (`runtime/src/`, `package i18n`).** Implements BCP-47 `Locale` parsing and negotiation, CLDR cardinal and ordinal plural rules, Unicode UAX #9 Bidi isolate helpers, exact integer fixed-point `DecimalValue` and `DateTimeValue` types, `trait L10nFormatter`, and `BasicFormatter`. It depends only on CleverLang `std`.
- **AOT compiler (`compiler/src/`, `package i18n.compiler`).** Imports `package i18n` directly so compile-time locale canonicalization, CLDR plural rules, and format option types match the runtime with a single implementation. `crates/clever-i18n-core/build.rs` compiles `compiler/src/api.clvr` into a static C11 archive (`libi18n_compiler.a`) linked into the Rust CLI.
- **Rust host and CLI (`crates/clever-i18n-core` and `crates/clever-i18n-cli`).** Parses `.ftl` files with `fluent-syntax`, reads `clever-i18n.toml` with `toml` and `serde`, handles CLI flags with `clap`, sends parsed ASTs to `package i18n.compiler`, and writes generated `.clvr` output to disk.

## Feature tiers

`clever-i18n` organizes Fluent support into three tiers.

| Tier | Capabilities | Compile-time and runtime execution |
| --- | --- | --- |
| L1 (Core) | Static messages, message attributes (`.label`), parameterless terms (`-brand`), variable interpolation (`$name`), Bidi FSI/PDI isolation (`use_isolating`), multi-hop locale fallback (`missing_key_policy`), CLDR cardinal and ordinal plurals (`I64` or `U64` with exact numeric overrides), enum and string selectors | Generates `when` dispatch and `StringBuilder` calls; uses pure-integer CLDR plural and Bidi helpers in `package i18n` |
| L2 (Advanced) | Parameterized terms (`-brand(case: "genitive")`) with lexical scope isolation, term attributes as selectors (`-brand.gender`), acyclic message and attribute references (`{ other }`, `{ other.attr }`) with transitive parameter propagation, nested selectors up to depth 16 | Evaluates terms and eliminates dead branches at compile time, emits helper calls for message references to avoid exponential expansion, checks cycles (`E3002`) and limits (`E3007`); zero runtime term tables |
| L3 (Formatting) | Built-in `NUMBER(...)` (decimal, currency, percent, grouping, integer and fraction digit bounds, constant literals) and `DATETIME(...)` (`dateStyle`, `timeStyle`, `hour12`, component options), `NUMBER(...)` as a CLDR plural selector, transitive `<F: L10nFormatter>` propagation, active-locale tag forwarding on fallback | Uses generic `<F: L10nFormatter>` dispatch only on entries that format values; pure L1/L2 entries and selector-only `NUMBER(...)` entries take no `formatter` parameter |

## Formal verification and testing

All four core modules in `runtime/src/` pass `clever prove` with 0 `sorry`, 0 `admit`, 0 `axiom`, 0 `FAILED` verdicts, and 71 of 71 user proof obligations `proven`. `scripts/verify.sh prove` allows compiler-derived `Eq` and `Ord` obligations to remain `unproven` while requiring every user `law` and contract obligation to be `proven`.

| Module | Proven user obligations | Verified properties |
| --- | --- | --- |
| `runtime/src/locale.clvr` | 20 (19 laws and `matchLocale.ensures.0`) | ASCII case normalization idempotence and bounds, disjoint character classes, RTL and LTR direction resolution, strict fallback specificity decrease and termination within 3 steps, `matchLocale` return bounds |
| `runtime/src/plural.clvr` | 19 laws | `I64.MIN`-safe and sign-symmetric `pluralOperandsI64`, `pluralOperandsU64` and `pluralOperandsDecimal` invariants, CLDR cardinal and ordinal boundary rules (`en`, `fr`, `ru`, `pl`, `cs`, `ar`, `other`) |
| `runtime/src/bidi.clvr` | 12 laws | Exact 3-byte UTF-8 encodings for LRI, RLI, FSI, and PDI, pairwise distinct code points, `+6` byte length bound and monotonicity, open/close and nested isolate depth balance |
| `runtime/src/format.clvr` | 20 laws | `DecimalValue` scale clamping, `I64.MIN` safety, zero-sign normalization, `effectiveMinFrac` and `effectiveMaxFrac` bounds, decimal-to-plural consistency, `DateTimeValue` clamping, `hourTo12` range, Sakamoto `gregorianWeekday` bounds and anchor dates |
| Total | 71 of 71 user obligations proven | 0 `sorry`, 0 `admit`, 0 `axiom`, 0 `FAILED` |

The repository pins CleverLang `0.4.2` in `clever-toolchain` and requires Rust `>= 1.99.1` (`rust-version = "1.99.1"` in `Cargo.toml`). Running `scripts/verify.sh prove` or uncached `clever prove` also requires Lean `v4.34.0`. Non-proof checks (`scripts/verify.sh prereqs fmt check clippy test examples`) run without Lean.

## Documentation map

| Guide | Contents |
| --- | --- |
| [Quickstart](quickstart.md) | Install prerequisites, build `clever-i18n`, initialize a project, generate typed CleverLang code, and run the repository examples |
| [Fluent and type annotations](ftl-and-types.md) | Supported L1, L2, and L3 Fluent syntax, automatic type inference, `# @param` and `# @plural` directives, fallback graphs, and compile-time error codes (`E1001` through `E5002`) |
| [CLI and configuration](cli-and-config.md) | Complete reference for `init`, `check`, `gen`, exit codes, `clever-i18n.toml`, locale file discovery, and `scripts/verify.sh` |
| [Runtime and formatting](runtime-and-formatting.md) | `package i18n` APIs for locales, CLDR plurals, UAX #9 Bidi isolation, `DecimalValue`, `DateTimeValue`, `L10nFormatter`, `BasicFormatter`, and proven invariants |
| [License](https://github.com/eimsound/clever-i18n/blob/main/LICENSE) | MIT license covering `clever-i18n` source code |
| [Third-party notices](https://github.com/eimsound/clever-i18n/blob/main/THIRD-PARTY-NOTICES.md) | Notices for vendored Mozilla Fluent fixtures (Apache-2.0), CLDR plural rules (Unicode-3.0), Rust crates, and CleverLang runtime components |
