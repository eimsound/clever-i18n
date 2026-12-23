# CLI 与配置参考

`clever-i18n` CLI 二进制（crate `clever-i18n-cli`）提供三个子命令：`init`、`check` 和 `gen`，底层调用 `clever-i18n-core` 与 `package i18n.compiler`。

## CLI 子命令

安装后可直接运行 `clever-i18n`，或在仓库根目录通过 Cargo 调用：

```bash
cargo run -p clever-i18n-cli -- --help
```

### `clever-i18n init`

在目标目录下创建最小化的 `clever-i18n.toml` 和初始 `.ftl` 文件。

```bash
clever-i18n init [DIR] [--package <NAME>] [--default-locale <TAG>] [--force]
```

| 参数或选项 | 默认值 | 说明 |
| --- | --- | --- |
| `DIR` | `.` | 目标目录，写入 `clever-i18n.toml` 与 `locales/<canonical-locale>/main.ftl` |
| `--package <NAME>` | 无 | 可选的 CleverLang `package` 声明，写入 `[codegen].package`（如 `app.i18n`）。以 `self` 开头或含非法、保留标识符片段时会以退出码 `2` 报错 |
| `--default-locale <TAG>` | `en` | 默认 BCP-47 语言区域标签，写入前会校验并规范化；无效标签退出码为 `2` |
| `--force` | `false` | 允许覆盖已存在的 `clever-i18n.toml` 或初始 `main.ftl`。未传 `--force` 时遇到已有文件会以退出码 `1` 终止 |

### `clever-i18n check`

校验 `clever-i18n.toml`、BCP-47 回退图、`.ftl` 文件发现、Fluent 语法、L2 术语求值、L3 格式化选项、跨语言区域完整性、参数类型与 CleverLang 标识符冲突，不写入任何输出文件。

```bash
clever-i18n check [-c|--config <PATH>]
```

| 选项 | 默认值 | 说明 |
| --- | --- | --- |
| `-c`, `--config <PATH>` | `clever-i18n.toml` | 配置文件路径 |

校验通过后向标准输出打印摘要：

```text
ok: 6 locales, 9 entries, 1 enum (examples/basic/clever-i18n.toml)
```

### `clever-i18n gen`

执行完整校验，并将格式化后的 CleverLang 代码生成到 `[codegen].output`（若为相对路径，则相对于 `clever-i18n.toml` 所在目录解析）。

```bash
clever-i18n gen [-c|--config <PATH>] [--check]
```

| 选项 | 默认值 | 说明 |
| --- | --- | --- |
| `-c`, `--config <PATH>` | `clever-i18n.toml` | 配置文件路径 |
| `--check` | `false` | 不写入文件，仅将生成结果与磁盘文件逐字节比对。一致时打印 `up to date: ...` 并退出 `0`；文件缺失或内容漂移时报错并退出 `1` |

不带 `--check` 时，`gen` 会按需创建父目录，且仅在内容变化时写盘（更新时打印 `wrote: ...`，内容未变时打印 `unchanged: ...`）。

## 退出码

| 退出码 | 含义 |
| --- | --- |
| `0` | 命令执行成功（`check` 通过、`gen` 写入或无变更、`gen --check` 同步，或 `init` 创建成功） |
| `1` | 编译器或校验诊断错误（`E1001` 至 `E5002`，包含不可读或无效 UTF-8 `.ftl` 文件触发的 `E1005`）、`gen --check` 检测到缺失或漂移，或 `init` 在未指定 `--force` 时拒绝覆盖已有文件 |
| `2` | CLI 参数或用法错误（包括无效的 `--default-locale` 或 `--package`）、缺失或不可读的配置文件（输出 `error: failed to read config`，不发出 `E1001`），或读写生成输出、创建目录时的文件系统 I/O 失败 |

## 配置文件（`clever-i18n.toml`）

`clever-i18n.toml` 启用了严格反序列化（`deny_unknown_fields`），任何未识别的节或字段都会触发 `E1001`。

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

### `[i18n]` 节

| 字段 | 类型 | 必填或默认值 | 说明 |
| --- | --- | --- | --- |
| `default_locale` | 字符串 | 必填 | 默认语言区域的 BCP-47 标签；必须出现在 `locales` 中（`E1003`） |
| `locales` | 字符串数组 | 必填 | 所有配置的 BCP-47 语言区域标签；规范化后重复会报 `E1002` |
| `locales_dir` | 路径字符串 | `"locales"` | `.ftl` 资源目录，相对路径基于 `clever-i18n.toml` 所在目录解析；不能为空（`E1001`） |
| `use_isolating` | 布尔值 | `true` | 是否在复合模式中用 Unicode FSI（`U+2068`）与 PDI（`U+2069`）包裹插值占位符 |
| `missing_key_policy` | `"fallback"` 或 `"error"` | `"fallback"` | `"fallback"` 在编译期将缺键静态绑定到回退链中最近的祖先语言区域；`"error"` 对缺失的消息或属性报 `E4001` |

### `[fallbacks]` 节

可选映射表，将某个已配置的 BCP-47 标签映射到按优先级排列的回退目标列表。

- 源标签和目标标签都必须是合法的 BCP-47 标签（`E1002`）且列在 `i18n.locales` 中（`E1004`）。
- 重复的规范化回退源（例如 `de = ["fr"]` 与 `DE = ["fr"]`）会报 `E1004`；同一列表中的重复目标（例如 `["fr", "FR"]`）会被接受并去重。
- 每条非默认回退链末尾会自动附加 `default_locale`。`default_locale` 不能声明自己的回退目标，也不能放在其他目标之前（`E1004`）。
- 显式规则与隐式 BCP-47 父标签关系共同构成环路时触发 `E1004`。

### `[codegen]` 节

| 字段 | 类型 | 必填或默认值 | 说明 |
| --- | --- | --- | --- |
| `package` | 字符串 | 省略（无） | 生成文件顶部的可选 `package <name>` 声明；设置时不能为空（`E1001`） |
| `output` | 路径字符串 | `"src/i18n.clvr"` | 输出文件路径，相对路径基于 `clever-i18n.toml` 所在目录解析；不能为空（`E1001`） |
| `locale_enum` | 字符串 | `"AppLocale"` | 生成的 `@derive(Eq, Show) enum <Name>: U16` 名称；不能为空（`E1001`） |

## 语言区域文件发现规则

对于 `i18n.locales` 中的每个规范化语言区域标签，`clever-i18n` 在 `i18n.locales_dir` 下查找以下两种布局之一：

1. **目录布局：** `<locales_dir>/<canonical-tag>/**/*.ftl`。递归扫描子目录并按路径排序，忽略非 `.ftl` 文件；目录内至少需要包含一个 `.ftl` 文件。
2. **单文件布局：** `<locales_dir>/<canonical-tag>.ftl`。

目录名或文件名必须与规范化 BCP-47 大小写完全一致（例如 `zh-Hans`，而非 `zh_hans`）。如果两种布局都不存在、语言区域目录为空、`.ftl` 文件不可读或包含无效 UTF-8，或同一语言区域同时存在目录与单文件布局，会报 `E1005`（退出码 `1`）。空 `.ftl` 文件合法，会正常通过（退出码 `0` 且 `0 entries`）。

## 生成模块的公开 API

生成的 `.clvr` 文件自动导入 `i18n.*` 并导出以下符号：

- `@derive(Eq, Show) enum <LocaleEnum>: U16`：按配置声明顺序为每个语言区域生成一个大驼峰变体。
- `@derive(Eq, Show) enum <Entry><Param>: U16`：为每个离散非复数选择器参数生成枚举。添加 `# @param tier: String` 时生成 `tier: &String`，不生成任何选择器枚举。
- `fun resolve<LocaleEnum>(locale: &Locale): <LocaleEnum>`：沿已解析 `Locale` 的 `parent()` 链匹配已配置语言区域，未命中时返回默认语言区域。
- `fun parse<LocaleEnum>(tag: &String): <LocaleEnum>`：通过 `parseLocale` 解析原始 BCP-47 字符串，解析失败或未匹配时返回默认语言区域。
- `impl <LocaleEnum>` 包含：
    - `fun toTag(&this): String`：返回规范化 BCP-47 标签。
    - `fun direction(&this): TextDirection`：返回 `TextDirection.Rtl` 或 `TextDirection.Ltr`。
    - 每条消息主体或属性对应一个方法。直接或经引用通过 `NUMBER(...)`、`DATETIME(...)` 或直接插值 `Decimal` / `DateTime` 参数（例如 `# @param price: Decimal` 配合 `total = { $price }`）格式化输出的方法，签名为 `fun <F: L10nFormatter> methodName(&this, formatter: &F, ...): String`（例如 `fun <F: L10nFormatter> total(&this, formatter: &F, price: &DecimalValue): String`）；其余方法（包括仅作选择器的 `NUMBER(...)`）不带 `<F: L10nFormatter>` 与 `formatter`。

## 验证脚本

仓库的统一验证入口为 `scripts/verify.sh`：

```bash
# 按顺序执行全部 7 个门禁步骤
./scripts/verify.sh

# 查看可用步骤列表
./scripts/verify.sh --list

# 仅运行指定步骤（不要求安装 Lean）
./scripts/verify.sh prereqs fmt check clippy test examples
```

| 步骤 | 检查内容 |
| --- | --- |
| `prereqs` | 系统必需工具、与 `clever-toolchain`（`0.4.2`）一致的 `clever`、`rustc`、`cargo`、`clippy`；请求 `prove` 或设置 `CLEVER_I18N_VERIFY_REQUIRE_LEAN=1` 时一并检查 `lean` |
| `fmt` | 对 `runtime/`、`compiler/`、`examples/` 下所有受跟踪 `.clvr` 文件执行 `clever fmt --check` |
| `check` | 对 `runtime/`、`compiler/`、`examples/` 下所有 `.clvr` 文件并发执行 `clever check` |
| `clippy` | `cargo clippy --locked --workspace --all-targets -- -D warnings` |
| `test` | `cargo test --locked --workspace`（核心单元测试、39 份 Mozilla Fluent 语法一致性用例、代码生成测试与 CLI 集成测试） |
| `examples` | 对三个示例包（`examples/basic`、`examples/l2_advanced`、`examples/l3_formatting`）执行 CLI `check` 与 `gen --check`，并对全部五个包（`runtime`、`compiler`、`examples/basic`、`examples/l2_advanced`、`examples/l3_formatting`）执行 `clever lock` 和 `clever test-pkg` |
| `prove` | 扫描 `runtime/src/*.clvr` 确保零 `sorry`/`admit`/`axiom`，并对四个核心运行时模块运行 `clever prove --incremental`（基线不少于 71 条已证明用户义务，允许编译器派生的 `Eq`/`Ord` 义务保持 `unproven`） |

`scripts/verify.sh` 支持的环境变量：

| 环境变量 | 作用 |
| --- | --- |
| `CLEVER_I18N_VERIFY_JOBS` | `clever check` 并发度（默认 `min(nproc, 4)`） |
| `CLEVER_I18N_VERIFY_REQUIRE_LEAN` | 设为 `1` 时，即使未指定 `prove` 步骤也在 `prereqs` 中强制检查 Lean `v4.34.0` |
| `CLEVER_I18N_VERIFY_LOG_DIR` | 将各步骤日志保留在指定目录的子目录中（默认写入临时目录并在成功后清理） |
| `CLEVER_I18N_TIMEOUT_<STEP>` | 覆盖该步骤中每条命令的超时秒数（例如 `CLEVER_I18N_TIMEOUT_TEST=1800`） |
| `CLEVER`、`CLEVER_BIN` | 显式指定 `clever` 可执行文件路径（会与 `clever-toolchain` 核对版本） |
| `CLEVER_LEAN` | 显式指定用于 `prove` 的 `lean` 可执行文件路径 |

仓库还提供按阶段划分的封装脚本：`scripts/verify_phase1.sh`、`scripts/verify_phase2.sh` 和 `scripts/verify_phase3.sh`。
