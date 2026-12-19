# Quickstart

This guide installs the required toolchains, builds the `clever-i18n` CLI, initializes a new localization project, generates typed CleverLang code, and runs the repository examples.

## Prerequisites

`clever-i18n` requires two toolchains for building and code generation, plus an optional third toolchain for formal proofs:

- **CleverLang `0.3.0`.** Pinned in `clever-toolchain` at the repository root. Install the checksum-verified release with `scripts/install-clever.sh`, or place the `clever` shim in `~/.clever/bin` (with `~/.local/bin` supported as a fallback).
- **Rust `>= 1.99.1`.** Matches `rust-version = "1.99.1"` in `Cargo.toml`. Install `cargo`, `rustc`, `clippy`, a C compiler (`cc`), and an archiver (`ar`) so `crates/clever-i18n-core/build.rs` can compile the CleverLang AOT compiler into a static C11 library.
- **Lean `v4.34.0` (optional).** Needed only for uncached `clever prove` or `scripts/verify.sh prove`. Install it via `scripts/install-lean.sh`, `elan toolchain install leanprover/lean4:v4.34.0`, or by setting `CLEVER_LEAN` to a Lean `v4.34.0` binary.

Clone the repository first so the bundled installer scripts are available, then install the toolchains and export their `bin` directories in your shell session. Both `scripts/install-clever.sh` and `scripts/install-lean.sh` print the installed `bin` directory on stdout without modifying shell profiles or the caller's `PATH`:

```bash
git clone https://github.com/eimsound/clever-i18n.git
cd clever-i18n

clever_bin_dir=$(./scripts/install-clever.sh)
export PATH="$clever_bin_dir:$PATH"

# Optional, needed only for `clever prove` or `scripts/verify.sh prove`:
lean_bin_dir=$(./scripts/install-lean.sh)
export PATH="$lean_bin_dir:$PATH"
export CLEVER_LEAN="$lean_bin_dir/lean"
```

Verify the installed tools before building:

```bash
clever --version
rustc --version
cargo clippy --version
```

## Build the CLI

From the repository root, build `clever-i18n-cli`:

```bash
cargo build -p clever-i18n-cli
```

During the build, `crates/clever-i18n-core/build.rs` compiles `compiler/src/api.clvr` with `clever c --trap=return --cache` and `clever rust --trap=return`, compiles the generated C translation unit (`-Og` in `dev` and `test` profiles, `-O2` in `release`), and archives it into `libi18n_compiler.a`.

Clever's `--cache` option stores compiled C units under `$CLEVER_CACHE/units` if `CLEVER_CACHE` is set, or under `${XDG_CACHE_HOME:-~/.cache}/clever/units` otherwise. Each distinct compiler and source state adds about 12 MB; subsequent clean builds reuse the cached C output.

## Initialize a project

Run `clever-i18n init` to create a starter configuration and default locale file:

```bash
cargo run -p clever-i18n-cli -- init my-app --package my.app --default-locale en
```

This creates two files under `my-app/`:

```toml title="my-app/clever-i18n.toml"
[i18n]
default_locale = "en"
locales = ["en"]
locales_dir = "locales"
use_isolating = true
missing_key_policy = "fallback"

[codegen]
package = "my.app"
output = "src/i18n.clvr"
locale_enum = "AppLocale"
```

```fluent title="my-app/locales/en/main.ftl"
-brand = CleverLang

app-title = { -brand }
welcome = Welcome to { -brand }, { $name }!

items-count = { $count ->
    [0] No items
    [one] One item
   *[other] { $count } items
}
```

When `--default-locale` is a language without a CLDR `one` cardinal category (such as `zh-Hans` or `ja`), `init` omits the `[one]` branch automatically so the starter file passes validation immediately.

To add a second locale, add `"zh-Hans"` to `locales` in `my-app/clever-i18n.toml` and create `my-app/locales/zh-Hans/main.ftl`:

```fluent title="my-app/locales/zh-Hans/main.ftl"
-brand = CleverLang

app-title = { -brand }
welcome = 欢迎使用 { -brand }，{ $name }！

items-count = { $count ->
    [0] 没有项目
   *[other] { $count } 个项目
}
```

## Validate and generate code

Validate the configuration, locale graph, Fluent syntax, and cross-locale parameter types:

```bash
cargo run -p clever-i18n-cli -- check -c my-app/clever-i18n.toml
```

Expected output:

```text
ok: 2 locales, 3 entries, 0 enums (my-app/clever-i18n.toml)
```

Generate `my-app/src/i18n.clvr`:

```bash
cargo run -p clever-i18n-cli -- gen -c my-app/clever-i18n.toml
```

In CI, check that the committed `.clvr` file matches the current `.ftl` sources without modifying files on disk:

```bash
cargo run -p clever-i18n-cli -- gen --check -c my-app/clever-i18n.toml
```

## Call generated APIs from CleverLang

Declare `i18n` in your package's `clever.toml` so generated code can import `i18n.*`:

```toml title="my-app/clever.toml"
[package]
name = "my.app"

[deps]
i18n = { path = "../runtime" }
```

Import both `i18n.*` and your generated package (`my.app.*`) in CleverLang source files:

```clever
import i18n.*
import my.app.*

fun demo(): String {
  val locale = parseAppLocale("zh-Hans-CN") // resolves to AppLocale.ZhHans
  val tag = locale.toTag()                  // "zh-Hans"
  val isRightToLeft = locale.direction().isRtl() // false
  val greeting = locale.welcome("Alice")
  val countText = locale.itemsCount(3i64)
  buildString {
    add(tag)
    add(": ")
    add(greeting)
    add(" (")
    add(countText)
    add(")")
  }
}
```

Messages that format numbers or dates (through `NUMBER(...)`, `DATETIME(...)`, or plain `Decimal` / `DateTime` interpolation) accept an extra `formatter: &F` argument where `F: L10nFormatter`. The following example uses the repository's `examples/l3_formatting` package (which generates `package l3_formatting` with `invoice-total`), rather than the starter `my.app` project created above:

```clever
// Run inside examples/l3_formatting (which generates `package l3_formatting`)
import i18n.*
import l3_formatting.*

fun demoL3(): String {
  val formatter = basicFormatter()
  val amount = decimalValue(false, 1234u64, 5u64, 1u8) // 1234.5
  AppLocale.En.invoiceTotal(formatter, amount)
}
```

Messages that do not format values never take a `formatter` argument.

## Run the repository examples

The repository ships three complete CleverLang packages under `examples/`.

| Example | Locales | Policy | What it demonstrates |
| --- | --- | --- | --- |
| `examples/basic/` | `en`, `zh-Hans`, `zh-Hant-TW`, `ar`, `ru`, `pl` | `fallback` | L1 messages, widget attributes, multi-hop fallback (`zh-Hant-TW` to `zh-Hans` to `en`), cardinal and ordinal CLDR plurals, generated enum selectors, RTL direction, and exact FSI/PDI bytes |
| `examples/l2_advanced/` | `en`, `de`, `ru`, `zh-Hans` | `error` | L2 parameterized terms for grammatical case declension, compile-time `-brand.gender` selectors, acyclic message and attribute references with transitive parameters, and 2-level nested selectors |
| `examples/l3_formatting/` | `en`, `de`, `ru`, `zh-Hans` | `fallback` | L3 `NUMBER(...)` and `DATETIME(...)` formatting with both `BasicFormatter` and a custom `HostIntlFormatter`, selector-only `NUMBER(...)` with zero formatter overhead, and active-locale tag forwarding on fallback |

Validate and execute `examples/basic` from the repository root:

```bash
cargo run -p clever-i18n-cli -- check -c examples/basic/clever-i18n.toml
cargo run -p clever-i18n-cli -- gen --check -c examples/basic/clever-i18n.toml
clever test-pkg examples/basic
```

Run the same three commands with `examples/l2_advanced` or `examples/l3_formatting` to test the L2 and L3 packages. To run every repository gate in one command, execute `./scripts/verify.sh` (or `./scripts/verify.sh prereqs fmt check clippy test examples` when Lean is not installed).
