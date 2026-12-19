# 快速上手

本页介绍如何准备工具链、构建 `clever-i18n` CLI、初始化本地化项目、生成强类型 CleverLang 代码，并运行仓库内置示例。

## 前置依赖

构建与代码生成需要两套工具链，运行形式化证明时另需 Lean：

- **CleverLang `0.3.0`。** 仓库根目录的 `clever-toolchain` 锁定了该版本。可通过 `scripts/install-clever.sh` 安装带校验和验证的发布版，或使用 `~/.clever/bin` 下的 `clever`（脚本与测试也兼容 `~/.local/bin`）。
- **Rust `>= 1.99.1`。** 与 `Cargo.toml` 中的 `rust-version = "1.99.1"` 一致。需要安装 `cargo`、`rustc`、`clippy`、C 编译器（`cc`）和归档工具（`ar`），供 `crates/clever-i18n-core/build.rs` 将 CleverLang AOT 编译器编译为静态 C11 库。
- **Lean `v4.34.0`（可选）。** 仅在运行未命中缓存的 `clever prove` 或 `scripts/verify.sh prove` 时需要。可通过 `scripts/install-lean.sh`、`elan toolchain install leanprover/lean4:v4.34.0` 安装，或通过 `CLEVER_LEAN` 指定 Lean `v4.34.0` 可执行文件路径。

请先克隆仓库以获取内置安装脚本，再安装工具链并在当前 shell 中导出它们的 `bin` 目录。`scripts/install-clever.sh` 和 `scripts/install-lean.sh` 只会在标准输出打印安装后的 `bin` 目录路径，不会修改 shell 配置文件或当前 `PATH`：

```bash
git clone https://github.com/eimsound/clever-i18n.git
cd clever-i18n

clever_bin_dir=$(./scripts/install-clever.sh)
export PATH="$clever_bin_dir:$PATH"

# 可选，仅在运行 `clever prove` 或 `scripts/verify.sh prove` 时需要：
lean_bin_dir=$(./scripts/install-lean.sh)
export PATH="$lean_bin_dir:$PATH"
export CLEVER_LEAN="$lean_bin_dir/lean"
```

构建前可先确认工具版本：

```bash
clever --version
rustc --version
cargo clippy --version
```

## 构建 CLI

在仓库根目录构建 `clever-i18n-cli`：

```bash
cargo build -p clever-i18n-cli
```

构建期间，`crates/clever-i18n-core/build.rs` 会调用 `clever c --trap=return --cache` 与 `clever rust --trap=return` 编译 `compiler/src/api.clvr`，再编译生成的 C 翻译单元（`dev` 和 `test` 配置使用 `-Og`，`release` 使用 `-O2`）并打包为 `libi18n_compiler.a`。

`clever c --cache` 会将生成的 C 代码缓存在 `$CLEVER_CACHE/units`（若未设置 `CLEVER_CACHE`，则为 `${XDG_CACHE_HOME:-~/.cache}/clever/units`）。每个不同的编译器与源码状态约占 12 MB，后续清理构建目录后可直接复用缓存。

## 初始化项目

执行 `clever-i18n init` 创建初始配置文件和默认语言区域文件：

```bash
cargo run -p clever-i18n-cli -- init my-app --package my.app --default-locale en
```

该命令会在 `my-app/` 下生成两个文件：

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

当 `--default-locale` 指向不包含 CLDR `one` 基数类别的语言（如 `zh-Hans` 或 `ja`）时，`init` 会自动省略 `[one]` 分支，使模板文件开箱即通过校验。

要添加第二个语言区域，在 `my-app/clever-i18n.toml` 的 `locales` 中加入 `"zh-Hans"`，并新建 `my-app/locales/zh-Hans/main.ftl`：

```fluent title="my-app/locales/zh-Hans/main.ftl"
-brand = CleverLang

app-title = { -brand }
welcome = 欢迎使用 { -brand }，{ $name }！

items-count = { $count ->
    [0] 没有项目
   *[other] { $count } 个项目
}
```

## 校验与生成代码

校验配置、回退图、Fluent 语法及跨语言区域参数类型：

```bash
cargo run -p clever-i18n-cli -- check -c my-app/clever-i18n.toml
```

预期输出：

```text
ok: 2 locales, 3 entries, 0 enums (my-app/clever-i18n.toml)
```

生成 `my-app/src/i18n.clvr`：

```bash
cargo run -p clever-i18n-cli -- gen -c my-app/clever-i18n.toml
```

在 CI 中使用 `--check` 检测已提交的 `.clvr` 文件是否与当前 `.ftl` 资源同步（不写入磁盘）：

```bash
cargo run -p clever-i18n-cli -- gen --check -c my-app/clever-i18n.toml
```

## 在 CleverLang 中调用生成代码

在项目的 `clever.toml` 中声明对 `i18n` 的依赖，供生成文件导入 `i18n.*`：

```toml title="my-app/clever.toml"
[package]
name = "my.app"

[deps]
i18n = { path = "../runtime" }
```

在 CleverLang 源码中导入 `i18n.*` 与生成包（`my.app.*`）：

```clever
import i18n.*
import my.app.*

fun demo(): String {
  val locale = parseAppLocale("zh-Hans-CN") // 解析为 AppLocale.ZhHans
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

格式化数字或日期的消息（通过 `NUMBER(...)`、`DATETIME(...)`，或直接插值 `Decimal` / `DateTime` 参数）会额外接收一个 `formatter: &F` 参数（`F: L10nFormatter`）。下面的示例针对仓库中的 `examples/l3_formatting` 包（该包生成 `package l3_formatting` 并定义 `invoice-total`），而非上文新建的 `my.app` 初始项目：

```clever
// 在 examples/l3_formatting 包中运行（该包生成 `package l3_formatting`）
import i18n.*
import l3_formatting.*

fun demoL3(): String {
  val formatter = basicFormatter()
  val amount = decimalValue(false, 1234u64, 5u64, 1u8) // 1234.5
  AppLocale.En.invoiceTotal(formatter, amount)
}
```

不涉及格式化的消息不会带有 `formatter` 参数。

## 运行仓库示例

仓库在 `examples/` 下包含三个完整的 CleverLang 示例包。

| 示例 | 语言区域 | 缺键策略 | 演示内容 |
| --- | --- | --- | --- |
| `examples/basic/` | `en`、`zh-Hans`、`zh-Hant-TW`、`ar`、`ru`、`pl` | `fallback` | L1 消息、组件属性、多跳回退（`zh-Hant-TW` → `zh-Hans` → `en`）、CLDR 基数与序数复数、生成枚举选择器、RTL 方向和精确 FSI/PDI 字节 |
| `examples/l2_advanced/` | `en`、`de`、`ru`、`zh-Hans` | `error` | L2 参数化术语变格、编译期 `-brand.gender` 选择器、无环消息与属性引用及参数传递、两层嵌套选择器 |
| `examples/l3_formatting/` | `en`、`de`、`ru`、`zh-Hans` | `fallback` | L3 `NUMBER(...)` 与 `DATETIME(...)` 格式化（含 `BasicFormatter` 和自定义 `HostIntlFormatter`）、无 `formatter` 开销的选择器专用 `NUMBER(...)`、回退时保留当前语言区域标签 |

在仓库根目录校验并运行 `examples/basic`：

```bash
cargo run -p clever-i18n-cli -- check -c examples/basic/clever-i18n.toml
cargo run -p clever-i18n-cli -- gen --check -c examples/basic/clever-i18n.toml
clever test-pkg examples/basic
```

将路径替换为 `examples/l2_advanced` 或 `examples/l3_formatting` 即可测试 L2 与 L3 示例。运行仓库全部验证门禁可执行 `./scripts/verify.sh`（未安装 Lean 时可执行 `./scripts/verify.sh prereqs fmt check clippy test examples`）。
