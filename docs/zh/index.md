# clever-i18n

`clever-i18n` 是面向 [CleverLang](https://github.com/cleverlang/cleverlang) 的提前编译（AOT）Mozilla Fluent（`.ftl`）编译器与国际化运行时。它将 `.ftl` 翻译资源和 `clever-i18n.toml` 清单编译为强类型 CleverLang 源码，并配套仅依赖 CleverLang 标准库（`std`）的核心运行时（`package i18n`）。

使用 `package i18n` 的应用程序不链接任何 UI 框架、操作系统国际化库、运行时 `.ftl` 解析器、浮点运算或内置 CLDR 格式化数据库。`runtime/src/` 中的四个核心运行时模块全部通过 `clever prove` 机器验证，涵盖 71 条用户证明义务。

## 架构总览

```mermaid
flowchart LR
  subgraph Inputs["项目输入"]
    TOML["clever-i18n.toml"]
    FTL["locales/**/*.ftl"]
  end

  subgraph Host["Rust 宿主与 CLI (clever-i18n-cli)"]
    PARSE["fluent-syntax、toml、serde、clap"]
    WIRE["紧凑二进制线协议编码"]
  end

  subgraph Compiler["CleverLang AOT 编译器 (package i18n.compiler)"]
    LOWER["AST 转换为中间表示与 @param / @plural 解析"]
    EXPAND["回退图、L2 术语求值与上限检查"]
    TYPE["跨语言区域类型推导与 L3 选项校验"]
    CODEGEN["符合 clever fmt 的确定性代码生成"]
  end

  subgraph Output["应用产物"]
    GEN["生成的 src/i18n.clvr"]
    RUNTIME["核心运行时 (package i18n)"]
    APP["CleverLang 应用程序"]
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

仓库将编译期翻译分析与运行期执行拆分为三层：

- **核心运行时（`runtime/src/`，`package i18n`）。** 实现 BCP-47 `Locale` 解析与协商、CLDR 基数与序数复数规则、Unicode UAX #9 Bidi 隔离辅助函数、纯整数定点 `DecimalValue` 与 `DateTimeValue` 类型、`trait L10nFormatter` 以及 `BasicFormatter`。它仅依赖 CleverLang `std`。
- **AOT 编译器（`compiler/src/`，`package i18n.compiler`）。** 直接导入 `package i18n`，使编译期语言区域标签规范化、CLDR 复数规则和格式化选项类型与运行时保持单一实现。`crates/clever-i18n-core/build.rs` 在构建期将 `compiler/src/api.clvr` 编译为静态 C11 归档（`libi18n_compiler.a`）并链接到 Rust CLI。
- **Rust 宿主与 CLI（`crates/clever-i18n-core` 与 `crates/clever-i18n-cli`）。** 使用 `fluent-syntax` 解析 `.ftl` 文件，用 `toml` 和 `serde` 读取 `clever-i18n.toml`，用 `clap` 处理命令行参数，将解析后的 AST 传给 `package i18n.compiler`，并将生成的 `.clvr` 文件写入磁盘。

## 功能分层

`clever-i18n` 将 Fluent 支持划分为三个层级。

| 层级 | 能力范围 | 编译期与运行期策略 |
| --- | --- | --- |
| L1（核心） | 静态消息、消息属性（`.label`）、无参术语（`-brand`）、变量插值（`$name`）、Bidi FSI/PDI 隔离（`use_isolating`）、多跳语言区域回退（`missing_key_policy`）、CLDR 基数与序数复数（`I64` 或 `U64` 及精确数值覆盖）、枚举与字符串选择器 | 生成 `when` 分发与 `StringBuilder` 调用；复数和 Bidi 逻辑调用 `package i18n` 中的纯整数函数 |
| L2（进阶） | 带词法作用域隔离的参数化术语（`-brand(case: "genitive")`）、术语属性选择器（`-brand.gender`）、无环消息与属性引用（`{ other }`、`{ other.attr }`）及参数传递、最多 16 层嵌套选择器 | 编译期完成术语部分求值与死分支消除；消息引用编译为内部辅助调用以避免指数展开；检查环引用（`E3002`）与上限（`E3007`）；运行时无术语表 |
| L3（格式化） | 内置 `NUMBER(...)`（小数、货币、百分比、分组、整数与小数位数限制、常量字面量）与 `DATETIME(...)`（`dateStyle`、`timeStyle`、`hour12`、组件选项）、用 `NUMBER(...)` 驱动 CLDR 复数选择、`<F: L10nFormatter>` 跨引用传递、回退时保留当前语言区域标签 | 仅对实际格式化输出的条目生成 `<F: L10nFormatter>` 泛型方法；纯 L1/L2 条目及仅作选择器的 `NUMBER(...)` 条目不带 `formatter` 参数 |

## 形式化验证与测试

`runtime/src/` 中的四个核心模块全部通过 `clever prove`，0 条 `sorry`、`admit`、`axiom`，0 条 `FAILED`，71 条用户证明义务全部为 `proven`。`scripts/verify.sh prove` 允许编译器派生的 `Eq` 与 `Ord` 义务保持 `unproven`，同时要求所有用户 `law` 与契约义务均已证明。

| 模块 | 已证明用户义务 | 验证性质 |
| --- | --- | --- |
| `runtime/src/locale.clvr` | 20（19 条 `law` 与 `matchLocale.ensures.0`） | ASCII 大小写规范化幂等性与边界、互不相交的字符类、RTL/LTR 方向判定、回退特异度严格递减并在 3 步内终止、`matchLocale` 返回索引上界 |
| `runtime/src/plural.clvr` | 19 条 `law` | 兼容 `I64.MIN` 且符号对称的 `pluralOperandsI64`、`pluralOperandsU64` 与 `pluralOperandsDecimal` 不变量、CLDR 基数与序数边界规则（`en`、`fr`、`ru`、`pl`、`cs`、`ar`、`other`） |
| `runtime/src/bidi.clvr` | 12 条 `law` | LRI、RLI、FSI、PDI 的精确 3 字节 UTF-8 编码、码点两两相异、`+6` 字节长度上界与单调性、单层与嵌套隔离深度平衡 |
| `runtime/src/format.clvr` | 20 条 `law` | `DecimalValue` 小数位数钳制、`I64.MIN` 安全性与零值符号规范化、`effectiveMinFrac` 与 `effectiveMaxFrac` 上下界、小数转复数操作数一致性、`DateTimeValue` 字段钳制、`hourTo12` 范围、Sakamoto `gregorianWeekday` 边界与锚点日期 |
| 合计 | 71 / 71 条用户义务已证明 | 0 `sorry`、0 `admit`、0 `axiom`、0 `FAILED` |

仓库在 `clever-toolchain` 中锁定了 CleverLang `0.3.0`，要求 Rust `>= 1.99.1`（`Cargo.toml` 中的 `rust-version = "1.99.1"`）。运行 `scripts/verify.sh prove` 或未命中缓存的 `clever prove` 还需要 Lean `v4.34.0`。仅运行非证明门禁（`scripts/verify.sh prereqs fmt check clippy test examples`）无需安装 Lean。

## 文档导航

| 文档 | 内容范围 |
| --- | --- |
| [快速上手](quickstart.md) | 安装工具链、构建 `clever-i18n`、初始化项目、生成强类型 CleverLang 代码并运行仓库示例 |
| [Fluent 语法与类型注解](ftl-and-types.md) | L1、L2、L3 支持的 Fluent 语法、自动类型推导、`# @param` 与 `# @plural` 注解、回退图以及编译期错误码（`E1001` 至 `E5002`） |
| [CLI 与配置参考](cli-and-config.md) | `init`、`check`、`gen` 子命令、退出码、`clever-i18n.toml` 字段、语言区域文件发现规则与 `scripts/verify.sh` |
| [运行时与格式化](runtime-and-formatting.md) | `package i18n` 的语言区域匹配、CLDR 复数、UAX #9 Bidi 隔离、`DecimalValue`、`DateTimeValue`、`L10nFormatter`、`BasicFormatter` 与已证明不变量 |
| [许可证](https://github.com/eimsound/clever-i18n/blob/main/LICENSE) | 覆盖 `clever-i18n` 自有源码的 MIT 许可证 |
| [第三方声明](https://github.com/eimsound/clever-i18n/blob/main/THIRD-PARTY-NOTICES.md) | 内置 Mozilla Fluent 语法测试集（Apache-2.0）、CLDR 复数规则（Unicode-3.0）、Rust 依赖包与 CleverLang 运行时组件的许可说明 |
