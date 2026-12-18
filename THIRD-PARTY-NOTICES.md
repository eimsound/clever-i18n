# Third-Party Notices

`clever-i18n`'s own code is licensed under the MIT License ([`LICENSE`](LICENSE)). This file lists
the material in, or built into, `clever-i18n` that is not `clever-i18n`'s own, under the license
that material carries. Nothing here relicenses third-party material under the MIT License.

This file is an inventory maintained by the project maintainers. It is not legal advice. Where
upstream provenance (such as an exact specification or data release version) is not recorded, the
entry says so instead of guessing.

There are two ways `clever-i18n` is distributed, and they carry different material:

- **Source** (this repository). Sections 1 and 2 apply.
- **Binaries** (the `clever-i18n` CLI binary, a Rust executable or library linking
  `clever-i18n-core`, or a CleverLang application compiled with `package i18n`). These also contain
  code compiled from sources outside this repository. Section 3 lists them and how to gather their
  notices.

## 1. Third-party material in this repository

### 1.1 Vendored Mozilla Fluent syntax fixture corpus (Apache License 2.0)

| Files | `fixtures/fluent-fixtures/*.ftl` (39 files), `fixtures/fluent-fixtures/LICENSE`, `fixtures/fluent-fixtures/NOTICE` |
|---|---|
| Upstream | Project Fluent (`projectfluent/fluent`), <https://github.com/projectfluent/fluent>, `test/fixtures/*.ftl` plus root `LICENSE` and `NOTICE`, pinned at commit `3dbb402ed5af6b64f5c09faeb067acff127a0f34` (2026-01-02), fetched 2026-12-06. |
| License | Apache-2.0 ([`LICENSES/Apache-2.0.txt`](LICENSES/Apache-2.0.txt) and [`fixtures/fluent-fixtures/LICENSE`](fixtures/fluent-fixtures/LICENSE)); upstream NOTICE ("Copyright 2019 Mozilla Foundation and others") is preserved verbatim in [`fixtures/fluent-fixtures/NOTICE`](fixtures/fluent-fixtures/NOTICE). |
| Changes | None; vendored verbatim (byte-for-byte). |
| Built into | Tests only (`crates/clever-i18n-core/tests/fluent_fixtures_conformance.rs`). Not compiled into `clever-i18n-cli` binaries or `package i18n` runtime libraries. |

### 1.2 Unicode CLDR plural rules (Unicode License v3, included as a precaution)

| Files | `runtime/src/plural.clvr` (cardinal and ordinal plural rule predicates and language-to-rule dispatch tables) and `compiler/src/plural_meta.clvr` (valid `PluralCategory` sets per rule). (`crates/clever-i18n-core/src/plural.rs` defines the six `PluralCategory` enum variants along with `as_keyword`/`from_keyword` conversions and `fmt::Display`, without CLDR rule predicates or language tables.) |
|---|---|
| Upstream | Unicode CLDR LDML plural rules (`plurals.xml` and `ordinals.xml`, UTS #35), <https://cldr.unicode.org/>. The exact CLDR release version followed is not recorded. |
| License | Unicode-3.0 ([`LICENSES/Unicode-3.0.txt`](LICENSES/Unicode-3.0.txt)) |
| Built into | `package i18n` (`runtime/`), `package i18n.compiler` (`compiler/`), and binaries linking `clever-i18n-core` (including `clever-i18n-cli`). |

These files are hand-written Clever implementations encoding CLDR cardinal and ordinal plural rule
conditions and language groupings rather than copied XML data files. Whether hand-written rule
implementations derived from CLDR plural tables require this notice is not established; the Unicode
License v3 notice is included as a precaution, and the surrounding Clever code stays under
`clever-i18n`'s MIT License.

### 1.3 Cuju CI and verification scripts (MIT License)

| Files | `scripts/install-clever.sh`, `scripts/install-lean.sh`, `scripts/verify.sh`, `.github/workflows/ci.yml` |
|---|---|
| Upstream | Cuju (CleverLang ecosystem UI project). Adapted from Cuju's checksum-pinned Clever installer, verification driver, and Linux CI workflow prior to Cuju's public release history (no upstream commit SHA recorded). |
| License | MIT (`Copyright (c) 2026 Cuju contributors`, notice reproduced below) |
| Changes | Adapted for `clever-i18n`'s Rust + CleverLang workspace, formal-proof gate (`clever prove` + Lean 4 toolchain installation), and verification steps. |
| Built into | Developer and CI tooling only. Not compiled into `clever-i18n-cli` binaries or `package i18n` runtime libraries. |

Cuju's MIT notice:

```text
MIT License

Copyright (c) 2026 Cuju contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## 2. Specifications and references (no copied code identified)

This section records external specifications and algorithms referenced by `clever-i18n`'s library
and compiler sources. Vendored, adapted, or attributed upstream material (Mozilla Fluent fixtures,
Unicode CLDR plural rules, and the Cuju CI/verification scripts) is recorded in section 1; apart
from section 1, no copied, vendored, or ported third-party code has been identified in this
repository. Anything later found to be copied or ported moves to section 1 with its upstream notice.

- **Mozilla Fluent specification and `fluent-bundle`.** `clever-i18n` implements the Fluent syntax
  and L1–L3 formatting semantics, including Fluent's `MAX_PLACEABLES = 100` limit
  (`compiler/src/expand_scope.clvr`, matching `fluent-bundle`'s `resolver/pattern.rs` behavior) and
  Bidi isolate wrapping. No source code from `fluent-rs` or `fluent.js` is copied into this
  repository; `.ftl` parsing and Unicode unescaping are delegated to the `fluent-syntax` crate
  (section 3.1).
- **Unicode Standard Annex #9 (UAX #9).** `runtime/src/bidi.clvr` encodes the four standard Unicode
  Bidi Isolate code points (`LRI` U+2066, `RLI` U+2067, `FSI` U+2068, `PDI` U+2069) and their
  3-byte UTF-8 byte sequences.
- **BCP-47 (RFC 5646), ISO 15924, ISO 639, and ISO 4217.** `runtime/src/locale.clvr` implements
  BCP-47 tag parsing and canonicalization alongside a small hand-maintained list of 12 RTL script
  codes and 20 RTL language codes; `compiler/src/format_options.clvr` validates 3-letter ASCII
  ISO 4217 currency codes.
- **ECMA-402 and Sakamoto's algorithm.** `runtime/src/format.clvr` defines `NUMBER(...)` and
  `DATETIME(...)` option types aligned with Fluent / ECMA-402 and implements Gregorian day-of-week
  using Tomohiko Sakamoto's (1993) formula (`gregorianWeekday`).

## 3. Material compiled into binaries

A binary built from `clever-i18n` contains, besides `clever-i18n`'s own code and section 1.2's
material, the components below. Each keeps its own license. A binary distribution needs the notices
of the components that are actually in that binary, which depend on the target platform and build
options, so this file says where they come from rather than reproducing every crate's notice text.

### 3.1 Rust crates

`Cargo.lock` pins every crates.io dependency of the 2-crate workspace (`clever-i18n-core` and
`clever-i18n-cli`), including `fluent-syntax`, `clap`, `serde`, `toml`, and their transitive
dependencies. All dependencies come from crates.io and none from git. Because `Cargo.lock` spans
all target platforms, a given binary contains only a subset.

To list the crates and licenses for one target:

```sh
cargo metadata --locked --format-version 1 \
  --filter-platform x86_64-unknown-linux-gnu
```

Each package's `license` (an SPDX expression) and `license_file` fields state what applies; the
license texts and copyright lines live in each crate's source package. (In the current lockfile,
direct and transitive crates carry `MIT`, `MIT OR Apache-2.0`, `Apache-2.0 OR MIT`,
`Unlicense OR MIT`, and `(MIT OR Apache-2.0) AND Unicode-3.0` for `unicode-ident`.) Proc-macro
crates (such as `clap_derive`, `serde_derive`, `thiserror-impl`) and dev-only dependencies run on
the build machine and are not linked into the binary. A tool such as `cargo about` or `cargo deny`
can collect or check notices from the lockfile.

### 3.2 Rust standard library

`core`, `alloc`, and `std` are linked into every Rust library and executable: `MIT OR Apache-2.0`,
with parts under their own licenses (`Unicode-3.0` among them). The complete notices are in
`share/doc/rust/COPYRIGHT-library.html` of the Rust toolchain used for the build.

### 3.3 Clever standard library and runtime

`crates/clever-i18n-core/build.rs` compiles `compiler/src/api.clvr` (which imports `runtime/` and
Clever's standard library) via `clever c --trap=return` into a static C11 archive
(`libi18n_compiler.a`) linked into `clever-i18n-core` and `clever-i18n-cli`. Applications that
import `package i18n` (`runtime/`) also compile Clever's standard library and runtime into the
resulting program.

CleverLang is licensed under `Apache-2.0 WITH LLVM-exception`. Its `NOTICE` states that, under the
LLVM Exceptions, the parts of the standard library or runtime that the compiler embeds in a
compiled program may be redistributed in that program without carrying CleverLang's license or
notice, and that third-party material keeps its own license. It lists one such item that a compiled
program can contain:

> simdutf (MIT License, Copyright 2021 The simdutf authors): the UTF-8 classification tables
> of the Keiser-Lemire lookup algorithm, used in the standard library's vector UTF-8
> validator. A program that compiles in this validator contains material under simdutf's MIT
> license.

Compiled `clever-i18n` binaries (`libi18n_compiler.a`, `clever-i18n`) have not been byte-scanned to
establish whether the linker retains or eliminates those tables across targets and profiles. A
binary distribution of `clever-i18n` or of a Clever application using `package i18n` should
therefore include `simdutf`'s MIT notice, which is in CleverLang's `bench/utf8/NOTICE` and reads:

```text
Copyright 2021 The simdutf authors

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies
of the Software, and to permit persons to whom the Software is furnished to do
so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Check the CleverLang release you build with for its current `NOTICE`.

### 3.4 Section 1 material in binaries

- **Mozilla Fluent syntax fixture corpus (1.1).** Used only by the Rust conformance test suite and
  not compiled into `clever-i18n-cli` or `package i18n` binaries.
- **Unicode CLDR plural rules (1.2).** Compiled into `clever-i18n-cli` (via `libi18n_compiler.a`)
  and into Clever applications that use `package i18n`, so a binary distribution carries
  [`LICENSES/Unicode-3.0.txt`](LICENSES/Unicode-3.0.txt) as a precaution.
- **Cuju CI and verification scripts (1.3).** Developer and CI scripts only; not compiled into
  `clever-i18n-cli` or `package i18n` binaries.

### 3.5 Not included

- **System libraries** (such as the C standard library) are linked dynamically and are not shipped
  by a `clever-i18n` build. A distribution that bundles any of them takes on that library's license.
- **Build tools** (`cc`, `ar`, and the `clever` compiler binary) run on the build machine; only
  their compiled output is in the binary, and section 3.3 covers Clever's embedded runtime material.

## 4. Keeping this file current

- When adding a file that was not written for `clever-i18n` (a test fixture, data table, or code
  from another project), add it to section 1 with its upstream, version or commit, license, and
  notice, and place the license text under `LICENSES/` if it is not already there.
- When code is ported from another project, even into another language, record it in section 1, not
  section 2.
- Keep `fixtures/fluent-fixtures/LICENSE` and `fixtures/fluent-fixtures/NOTICE` intact alongside
  the vendored fixture corpus.
- Keep `rust-version` in `[workspace.package]` of `Cargo.toml` aligned with the verified toolchain,
  and raise it when the code starts to require a newer Rust version.
- After changing Rust dependencies in `Cargo.lock`, regenerate the target crate list of section 3.1
  for each platform you distribute binaries for.
