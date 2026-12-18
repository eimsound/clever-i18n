# clever-i18n Axiomatic Design Baseline

This document establishes the MIT Axiomatic Design baseline (Independence Axiom + Information Axiom) for `clever-i18n`. It defines the L1–L2 functional requirements (FRs), hard constraints (Cs), design parameters (DPs), lower-triangular dependency matrix, and explicit module/FFI boundaries.

---

## 1. Hard Constraints (Cs)

| ID | Constraint | Enforcement |
|---|---|---|
| **C1** | **Zero runtime Fluent parsing or dynamic lookup**: all `.ftl` parsing, expansion, type checking, and fallback binding happen ahead of time at build time. | Generated CleverLang code contains only static `enum`/`when` dispatch and `StringBuilder` formatting. |
| **C2** | **Verified runtime kernel**: `runtime/` (`package i18n`) has zero OS/FS/IO dependencies and discharges all formal proof obligations with zero `sorry`/`admit`/`axiom`. | `clever prove runtime/src/*.clvr --incremental` (>= 71 proven user obligations). |
| **C3** | **Deterministic, `clever fmt`-compliant codegen**: identical inputs produce byte-identical `.clvr` output passing `clever fmt --check` and `clever check`. | `clever-i18n gen --check` drift gates and `codegen_clever_integration` tests. |
| **C4** | **Bounded streaming memory for large catalogs**: at most one locale's raw `AstArena`, at most one non-fallback-target locale's `RawArena`, and (when `!keepIr`) at most one entry's `ValidatedArena` live in memory at once. | Per-locale AST decoding in `api.clvr`, raw truncation in `validate.clvr`, per-entry streaming into `CodeEmitter`. |
| **C5** | **Fail-fast FFI wire protocol**: versioned binary protocol (`WIRE_PROTOCOL_VERSION`) with explicit discriminant checking, bounds checks, and exact-EOF checks across the Rust ↔ Clever C ABI. | `WireReader.expectVersion` / `expectEnd` and Rust `WireReader::new_checked`. |
| **C6** | **Zero UI/GUI-framework coupling**: `runtime/`, `compiler/`, and `crates/` remain completely standalone with no GUI framework references. | Phase 1–3 verification scripts (`rg` gate). |

---

## 2. L1–L2 FR → DP Mapping

| FR | Functional Requirement | L2 Breakdown | DP (Primary Owner) |
|---|---|---|---|
| **FR1** | **Verified runtime localization primitives** | FR1.1 String building helpers<br>FR1.2 BCP-47 locale parsing, canonicalization, direction, fallback chain, matching<br>FR1.3 Exact integer CLDR cardinal/ordinal plural rules<br>FR1.4 Unicode UAX #9 Bidi isolate helpers<br>FR1.5 Pure Clever `L10nFormatter` & `BasicFormatter` | **DP1**: `runtime/` (`package i18n`: `string_util.clvr`, `locale.clvr`, `plural.clvr`, `bidi.clvr`, `format.clvr`) |
| **FR2** | **Project locale graph & fallback validation** | FR2.1 Validate `default_locale`, `locales`, `[fallbacks]` (`E1002`–`E1004`)<br>FR2.2 Detect cycles and compute deterministic fallback chains once | **DP2**: `compiler/src/locale_graph.clvr` (`buildLocaleGraph`), exposed via `i18nBuildLocaleGraph` |
| **FR3** | **Fluent AST lowering & static partial evaluation** | FR3.1 Decode & lower Fluent AST into `RawArena` (`E2001`, `E3004`, `E3005`, `E3006`, `E3008`)<br>FR3.2 Expand parameterized terms, memoize message DAG, scope annotations (`E3001`, `E3002`, `E3007`) | **DP3**: `compiler/src/lower*.clvr`, `catalog.clvr`, `expand*.clvr` (with arena types in `index.clvr`, `ir.clvr`, `types.clvr`) |
| **FR4** | **Cross-locale validation & static type inference** | FR4.1 Completeness, fallback binding, orphan checks (`E4001`, `E4002`)<br>FR4.2 Cross-locale parameter unification, plural/enum inference (`E4003`–`E4005`)<br>FR4.3 Clever identifier collision & reserved-name checks (`E5001`, `E5002`) | **DP4**: `compiler/src/typecheck*.clvr`, `project.clvr`, `validate.clvr` (wire-free streaming session API) |
| **FR5** | **Deterministic CleverLang code generation** | FR5.1 Emit locale/selector enums, `toTag`, `direction`, `resolveLocale`, `parseLocale`<br>FR5.2 Stream-emit entry methods and deduplicated `_i18nMsg*` helpers (`CodeSections`) | **DP5**: `compiler/src/codegen.clvr` (`CodeEmitter`, `emitFileHead`, `emitEntryMethod`, `emitHelperFun`) |
| **FR6** | **FFI wire boundary & pipeline orchestration** | FR6.1 Fail-fast binary wire encoding/decoding (`WIRE_PROTOCOL_VERSION`)<br>FR6.2 Single-locale streaming decode adapter & per-entry pipeline orchestration (`validate` → `CodeEmitter`) | **DP6**: `compiler/src/wire.clvr`, `compiler/src/lower_ast.clvr`, `compiler/src/api.clvr` |
| **FR7** | **Host CLI, manifest I/O & `fluent-syntax` bridge** | FR7.1 `clever-i18n.toml` parsing, locale file discovery (`E1001`, `E1005`), file I/O<br>FR7.2 Thin `fluent-syntax` AST wire encoder (`fluent_bridge.rs`) & C ABI client (`ffi.rs`)<br>FR7.3 `check` / `gen` (`--check`) / `init` CLI UX | **DP7**: `crates/clever-i18n-core/` + `crates/clever-i18n-cli/` |

---

## 3. Lower-Triangular FR–DP Dependency Matrix

Entries marked `X` indicate direct satisfaction on the diagonal; `x` indicates a permitted one-way lower-triangular dependency; `.` indicates zero dependency. There are **no upper-triangular couplings**.

| FR \ DP | DP1 (`runtime`) | DP2 (`locale_graph`) | DP3 (`lower`/`expand`) | DP4 (`typecheck`/`validate`) | DP5 (`codegen`) | DP6 (`wire`/`api`) | DP7 (Rust host) |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| **FR1** Runtime primitives | **X** | . | . | . | . | . | . |
| **FR2** Locale graph | x | **X** | . | . | . | . | . |
| **FR3** Lower & expand | x | x | **X** | . | . | . | . |
| **FR4** Typecheck & validate | x | x | x | **X** | . | . | . |
| **FR5** Code generation | x | . | . | x | **X** | . | . |
| **FR6** Wire & orchestration | x | x | x | x | x | **X** | . |
| **FR7** Host CLI & FTL bridge | . | . | . | . | . | x | **X** |

Key decoupled invariants enforced by this matrix:
- **No `FR4 → DP6` coupling**: `validate.clvr` has zero dependency on `wire: &Bytes`, `WireReader`, `LocaleAstGroup`, or `readLocaleAstFiles`. `api.clvr` owns the streaming per-locale wire decode adapter (`streamInlineLocales` / `decodeAndLowerLocale`) and feeds decoded `AstFile`s into `validate.clvr`'s `LocaleInliningSession` in `localeIngestOrder` (dropping each locale's `AstArena` before non-target inlining and dropping `session` before entry validation/codegen).
- **No `FR2 ↔ DP6/DP4` double-build cycle**: `LocaleGraph` is built once via `i18nBuildLocaleGraph` (`DP2`) during host project loading (`config.rs`), and the already-validated canonical `LocaleGraph` (default index, canonical `Locale` subtags, and verified fallback chains) is passed into `i18nCompileProject` (`DP6` → `DP4`). `validate.clvr` never calls `buildLocaleGraph`.
- **No `FR4 → DP5` coupling**: `validate.clvr` and `typecheck_helpers.clvr` never call `codegen.clvr`. `api.clvr` orchestrates per-entry validation steps and pending helper queues into `CodeEmitter`.

---

## 4. Intra-Package Module Layering

Cross-layer dependencies are strictly **acyclic** (lower-triangular: Layer $k$ only depends on Layer $\le k$). Within `runtime/src/`, file dependencies are completely acyclic. Within `compiler/src/`, three pre-existing intra-stage mutually-recursive SCCs exist intentionally where a single recursive compiler stage is split across files for readability:
- **Layer 2 (AST lowering)**: `lower.clvr` ↔ `lower_{directives,expr,calls,literals}.clvr`
- **Layer 3 (expansion)**: `expand.clvr` ↔ `expand_select.clvr`
- **Layer 4 (typecheck & helper lowering)**: `typecheck.clvr` ↔ `typecheck_helpers.clvr`

### 4.1 `runtime/src/` (`package i18n`)

```text
Layer 0 (neutral utilities):  string_util.clvr (`buildString`, `public import std.strings.StringBuilder`)
Layer 1 (independent core):   locale.clvr (`Locale`, `TextDirection`, `parseLocale`, `matchLocale`)
                              plural.clvr (`PluralCategory`, `PluralOperands`, CLDR rules)
Layer 2 (composed helpers):   bidi.clvr (`FSI`/`PDI`/`LRI`/`RLI`, uses `string_util` + `TextDirection`)
                              format.clvr (`L10nFormatter`, `BasicFormatter`, uses `string_util` + `locale` + `plural`)
```

### 4.2 `compiler/src/` (`package i18n.compiler`)

```text
Layer 0 (base data & utils):  index.clvr (`ArenaRange`, `StrU64Index`, `HashRangeIndex`, `U64Set`)
                              text.clvr, ident.clvr, plural_meta.clvr, diagnostics.clvr, wire.clvr
Layer 1 (IR & options):       ir.clvr (`RawArena`, `MessageAnnotations`), format_options.clvr
                              types.clvr (`InlinedArena` + encapsulated text dedup/free methods,
                                          `ValidatedArena`, `SelectStructure`, `classifySelectStructure`,
                                          `VariantLookupEntry`, `ParamResolution`, `TypedEntryOutput`)
Layer 2 (locale & lowering):  locale_graph.clvr, lower_text.clvr (`sliceEqAscii`, ...),
                              lower_call_context.clvr, lower_literals.clvr, lower_directives.clvr,
                              lower_ast.clvr (`FluentWireErrorKind`, fail-fast AST decoder),
                              lower_calls.clvr, lower_expr.clvr, lower.clvr, catalog.clvr
Layer 3 (expansion):          expand_scope.clvr (`MsgLookupRes` / `TermLookupRes` ADTs),
                              expand_annotations.clvr, expand_const_select.clvr,
                              expand_select.clvr, expand.clvr
Layer 4 (typecheck/validate): typecheck_usage.clvr, typecheck_plural.clvr, typecheck_params.clvr,
                              typecheck_helpers.clvr, typecheck.clvr, project.clvr, validate.clvr
Layer 5 (codegen & starter):  codegen.clvr (`CodeEmitter`, uses only public `StringBuilder` API),
                              starter.clvr
Layer 6 (FFI boundary):       api.clvr (`i18nCompilerPing`, `i18nBuildLocaleGraph`,
                                        `i18nInitStarter`, `i18nLowerFtl`, `i18nCompileProject`)
```

---

## 5. Boundary & Review Gate Rules

Any future change is blocking if it introduces:
1. **Upper-triangular reverse dependencies**: e.g., `validate.clvr` reading wire buffers, `expand_*` depending on `typecheck_*`, `types.clvr` depending on `typecheck_*`, or `runtime/src/locale.clvr` depending on `bidi.clvr`.
2. **Cross-layer white-box access**: e.g., mutating `InlinedArena`'s internal deduplication/truncation state outside `types.clvr`, or reading/writing `std.strings.StringBuilder.bytes` directly instead of using its public API.
3. **Magic sentinel values or silent fallbacks**: use explicit `enum` discriminants, `Option<T>` (`U64?` / `U16?`), and explicit invariant assertions (`!!`) rather than bare `U8` tags, `65535u16`, `U64::MAX`, or silent `?: 0u64`.
4. **Silent wire corruption**: every `WireReader` consumer must reject unknown tags/discriminants (`reader.fail()`) and assert version/validity/EOF (`expectVersion` / `expectEnd`) before processing decoded payloads.
5. **Duplicate validation across FFI**: canonicalization and graph validation remain single-owner in `DP2` (`i18nBuildLocaleGraph`) and are consumed as pre-validated data by `DP4`/`DP6`.
