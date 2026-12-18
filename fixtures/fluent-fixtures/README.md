# Vendored Mozilla Official `fluent-fixtures` Corpus

This directory contains the official Mozilla Fluent syntax fixture suite vendored verbatim (byte-for-byte) from upstream `projectfluent/fluent`.

- **Upstream Repository**: https://github.com/projectfluent/fluent
- **Upstream Path**: `test/fixtures/*.ftl` (plus root `LICENSE` and `NOTICE`)
- **Pinned Commit SHA**: `3dbb402ed5af6b64f5c09faeb067acff127a0f34` (`main`, 2026-01-02)
- **Fetch Date**: `2026-12-06`
- **Upstream License**: Apache-2.0 (see [`LICENSE`](./LICENSE) and [`NOTICE`](./NOTICE))
- **Vendored Fixture Count**: 39 `.ftl` files

## Conformance Testing

All 39 `.ftl` files in this directory are discovered deterministically and exercised by:

```sh
cargo test -p clever-i18n-core --test fluent_fixtures_conformance
```

`crates/clever-i18n-core/tests/fluent_fixtures_conformance.rs` verifies:

1. **Zero-panic full corpus parsing**: every upstream `.ftl` file parses through `clever_i18n_core::parser::parse_ftl` without panicking, with valid 1-based source spans (`line >= 1`, `column >= 1`) on every diagnostic.
2. **Explicit corpus classification**:
   - Clean L1/L2 syntax fixtures parse with zero diagnostics.
   - Fixtures exercising Fluent function calls (`NUMBER(...)`, `FOO(...)`, etc.) emit `DiagCode::E2201` (Phase 3 gate).
   - Fixtures exercising invalid syntax, junk entries, malformed CR/EOF cases, or duplicate/missing-default syntax errors emit expected structured diagnostics (`E2001`, `E3003`, `E3004`, `E3006`).
3. **End-to-end L2 semantic conformance**: curated Fluent specification scenarios run through `check_loaded_project` and `generate_code` to verify parameterized term partial evaluation, strict term scope isolation, term attribute selectors with dead-branch elimination, acyclic message/attribute references with Bidi FSI/PDI isolation, cycle (`E3002`) and expansion depth and placeable limit (`E3007`) diagnostics, multiline indentation, and Unicode escapes (`\uXXXX` / `\UXXXXXX`).
