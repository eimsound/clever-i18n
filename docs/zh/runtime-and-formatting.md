# 运行时与格式化

CleverLang 运行时包 `i18n`（`runtime/`）提供生成代码与应用程序共用的数据类型和纯整数算法。它仅依赖 CleverLang 内置的 `std` 包，不包含浮点运算、操作系统调用或内置 CLDR 格式化数据库。

## 模块划分

| 文件 | 职责 |
| --- | --- |
| `runtime/src/locale.clvr` | BCP-47 `Locale` 解析与规范化、`TextDirection`、父标签剥离、回退链与 `matchLocale` |
| `runtime/src/plural.clvr` | 纯整数 `PluralOperands`、`PluralCategory` 以及 CLDR 基数与序数复数求值器 |
| `runtime/src/bidi.clvr` | Unicode UAX #9 Bidi 隔离常量、`StringBuilder` 隔离方法、`isolate` 与 `isolateDir` |
| `runtime/src/format.clvr` | `DecimalValue`、`DateTimeValue`、`NumberFormatOptions`、`DateTimeFormatOptions`、`trait L10nFormatter` 与 `BasicFormatter` |
| `runtime/src/string_util.clvr` | `buildString` 接收者 Lambda 辅助函数，并重导出 `std.strings.StringBuilder` |

## 语言区域标签、书写方向与匹配

`parseLocale(tag: &String): Result<Locale, LocaleError>` 解析以 `-` 或 `_` 分隔的 BCP-47 子集标签：必填的 2 或 3 字母 ASCII 语言子标签、可选的 4 字母 ASCII 文字子标签、可选的 2 字母或 3 数字地区子标签，以及最多 4 个不重复的变体子标签（`MAX_VARIANTS = 4`，每个变体为 5 至 8 位 ASCII 字母数字或以数字开头的 4 位字符）。函数会规范化大小写（语言小写、文字首字母大写、地区大写、变体小写），并拒绝扩展与私用序列（如 `-u-nu-latn` 或 `-x-private`），返回 `LocaleError.InvalidSubtag`。

```clever
import i18n.*

fun parseExample(): Result<Locale, LocaleError> {
  parseLocale("zh_hant_tw") // Ok(Locale("zh", "Hant", "TW", ""))
}
```

`LocaleError` 包含五种错误变体：`Empty`、`InvalidChar(offset)`、`InvalidLanguage`、`InvalidSubtag(offset)` 和 `TooManyVariants`。

### `Locale` 方法与协商函数

| 符号 | 签名 | 行为 |
| --- | --- | --- |
| `Locale.toTag` | `fun toTag(&this): String` | 输出规范化连字符 BCP-47 标签（如 `"zh-Hant-TW"`） |
| `Locale.direction` | `fun direction(&this): TextDirection` | 返回 `TextDirection.Rtl` 或 `TextDirection.Ltr`。显式文字子标签优先级高于语言子标签；内置 12 个 RTL 文字代码（`Arab`、`Hebr`、`Syrc`、`Thaa`、`Nkoo`、`Adlm`、`Tfng`、`Mend`、`Rohg`、`Samr`、`Mand`、`Yezi`）与 20 个 RTL 语言代码（`ar`、`he`、`iw`、`fa`、`ur`、`ps`、`sd`、`yi`、`ji`、`ug`、`dv`、`syr`、`ckb`、`azb`、`glk`、`mzn`、`nqo`、`pnb`、`prs`、`arc`） |
| `TextDirection.isRtl` | `fun isRtl(&this): Bool` | `TextDirection.Rtl` 返回 `true`，`TextDirection.Ltr` 返回 `false`（同时提供自由函数 `isRtl(direction)`） |
| `Locale.specificity` | `fun specificity(&this): U8` | 统计非空可选子标签（`script`、`region`、`variant`）个数，范围 `0..=3` |
| `Locale.parent` | `fun parent(&this): Locale?` | 依次剥离最具体子标签（`variant` → `region` → `script`），仅含语言子标签时返回 `null` |
| `Locale.fallbackChain` | `fun fallbackChain(&this, defaultLocale: &Locale): Buf<Locale>` | 沿 `parent()` 最多回退 3 步去重收集标签，若链中尚未包含 `defaultLocale`，则追加 |
| `matchLocale` | `fun matchLocale(requested: &Locale, supported: &Buf<Locale>, defaultIndex: U64): U64` | 按 `requested.fallbackChain(supported[defaultIndex])` 顺序查找首个存在于 `supported` 中的索引，未命中返回 `defaultIndex`。已证明契约：`requires defaultIndex < supported.len` 且 `ensures result < supported.len` |

## CLDR 基数与序数复数

`runtime/src/plural.clvr` 以纯整数方式表示 CLDR LDML TR35 复数操作数，不依赖浮点数：

- `PluralCategory`：`Zero`、`One`、`Two`、`Few`、`Many`、`Other`。
- `PluralOperands(integerDigits, fractionDigitCount, fractionDigitCountWithoutTrailingZeros, fractionDigits, fractionDigitsWithoutTrailingZeros, compactDecimalExponent)`：与 CLDR TR35 操作数 `i`、`v`、`w`、`f`、`t`、`c` 一一对应，最大小数位数 `MAX_DECIMAL_SCALE = 18`。
- 构造函数：`pluralOperandsU64(value: U64)`、`pluralOperandsI64(value: I64)`（使用 `uabs`，兼容 `I64.MIN` 无溢出）以及 `pluralOperandsDecimal(integerPart: I64, fractionalDigits: U64, scale: U8)`。

动态分发函数 `selectCardinal(language: &String, operands: &PluralOperands)` 与 `selectOrdinal(language: &String, operands: &PluralOperands)` 通过 `resolveCardinalRule` 和 `resolveOrdinalRule` 路由到对应规则。生成的 `.clvr` 代码直接调用目标语言规则函数（如 `cardinalEn`、`cardinalRu`、`cardinalPl`、`cardinalAr`、`ordinalEn`），运行时无需按语言字符串查表。

- **基数规则族（23 个 `CardinalRuleId` 变体）。** 覆盖 `en`/`de`/`nl`/`sv`/`fi`/`et`/`gl`/`sw`/`ur`/`ast`/`fy`（`En`）、`no`/`nb`/`nn`/`el`/`bg`/`eu`/`af`/`sq`/`ta`/`te`/`ml`/`mr`/`lb`（`OneN`）、`pa`（`ZeroOneN`）、`hy`/`ff`/`kab`（`Hy`）、`da`（`Da`）、`fr`（`Fr`）、`pt`（`Pt`）、`es`（`Es`）、`it`/`ca`（`It`）、`ru`/`uk`（`Ru`）、`be`（`Be`）、`pl`（`Pl`）、`cs`/`sk`（`Cs`）、`ar`（`Ar`）、`sl`（`Sl`）、`lt`（`Lt`）、`lv`/`prg`（`Lv`）、`he`/`iw`（`He`）、`cy`（`Cy`）、`ga`（`Ga`）、`ro`/`mo`（`Ro`）、`mk`（`Mk`），以及供 `zh`、`ja`、`ko` 等无复数变化语言使用的 `Other`。
- **序数规则族（13 个 `OrdinalRuleId` 变体）。** 覆盖 `en`（`En`）、`fr`/`ga`/`hy`/`lo`/`ms`/`mo`/`ro`/`tl`/`vi`（`Fr`）、`cy`（`Cy`）、`hu`（`Hu`）、`it`/`sc`（`It`）、`scn`（`Scn`）、`sv`（`Sv`）、`uk`（`Uk`）、`az`（`Az`）、`ka`（`Ka`）、`sq`（`Sq`）、`ca`（`Ca`）以及 `Other`。

## Unicode Bidi 隔离

`runtime/src/bidi.clvr` 定义了 Unicode UAX #9 的四个双向隔离码点及其精确 3 字节 UTF-8 编码：

| 常量 | 码点 | UTF-8 字节 | 含义 |
| --- | --- | --- | --- |
| `LRI_CP` | `U+2066` | `0xE2 0x81 0xA6` | 左到右隔离（Left-to-Right Isolate） |
| `RLI_CP` | `U+2067` | `0xE2 0x81 0xA7` | 右到左隔离（Right-to-Left Isolate） |
| `FSI_CP` | `U+2068` | `0xE2 0x81 0xA8` | 首强字符隔离（First Strong Isolate） |
| `PDI_CP` | `U+2069` | `0xE2 0x81 0xA9` | 结束方向隔离（Pop Directional Isolate） |

在 `clever-i18n.toml` 启用 `use_isolating = true` 后，复合消息模式会自动用 FSI 和 PDI 包裹插值内容，避免嵌入的 LTR 名称或数字扰乱外层 RTL 文本顺序。

公开 API：

- `impl StringBuilder`：`addFsi()`、`addPdi()`、`addLri()`、`addRli()`、`isolated { ... }`、`isolatedDir(direction) { ... }`、`addIsolated(text)`、`addIsolatedI64(value)`、`addIsolatedU64(value)`。
- 自由函数：`isolate(text)`、`isolateDir(text, direction)`，以及 `appendFsi`、`appendPdi`、`appendLri`、`appendRli`、`appendIsolated`、`appendIsolatedI64`、`appendIsolatedU64`。

## 定点十进制与日期时间类型

### `DecimalValue`

```clever
data DecimalValue(
  val negative: Bool,
  val integerPart: U64,
  val fractionalDigits: U64,
  val scale: U8,
)
```

`DecimalValue` 以纯整数表示十进制数，最多支持 18 位小数（`MAX_DECIMAL_SCALE = 18`），避免二进制浮点误差。

- `decimalFromI64(value: I64)`：安全转换有符号整数，兼容 `I64.MIN`。
- `decimalFromU64(value: U64)`：转换无符号整数。
- `decimalValue(negative, integerPart, fractionalDigits, scale)`：将 `scale` 钳制到 `18`，按 `10^scale` 对 `fractionalDigits` 取模，保留 `-0.50` 的负号（`negative = true, integerPart = 0, fractionalDigits = 50, scale = 2`），并将零值（`integerPart == 0 && fractionalDigits == 0`）规范化为 `negative = false`。
- `DecimalValue.toPluralOperands(&this)`：将定点数直接转换为 CLDR `PluralOperands`。
- `DecimalValue.toPluralOperandsWithOptions(&this, options: &NumberFormatOptions)`：在生成 CLDR 操作数前先执行百分比放大（用宽整型 `U128` 乘以 100）、按 `minimumFractionDigits` 补零，或按 `maximumFractionDigits` 四舍五入（half-up）。因此 `{ NUMBER($count, minimumFractionDigits: 2) -> ... }` 可以按 `"1.00"`（`v = 2`，英文落入 `other`）求值，而无需引入 `L10nFormatter`。

### `DateTimeValue`

```clever
data DateTimeValue(
  val year: I32,
  val month: U8,
  val day: U8,
  val hour: U8,
  val minute: U8,
  val second: U8,
  val offsetMinutes: I16,
)
```

运行时提供无陷阱钳制函数处理越界输入：`clampMonth`（`1..=12`）、`clampDay`（`1..=31`）、`clampHour`（`0..=23`）、`clampMinute`（`0..=59`）、`clampSecond`（`0..=59`）、`clampOffsetMinutes`（`-1439..=1439`）和 `hourTo12`（`1..=12`）。

## 格式化器接口与内置选项

L3 格式化通过可插拔 trait 解耦，保持 `package i18n` 精简，同时允许应用层接入 ICU4X、平台 `Intl` 或自定义格式化器：

```clever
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

### 内置 `BasicFormatter`

`basicFormatter()` 返回 `BasicFormatter(",", ".")`，使用纯 CleverLang 实现 `L10nFormatter`，不依赖外部数据表：

- 数字：支持 `Decimal`、`Currency`（`USD`/`EUR`/`GBP`/`JPY`/`CNY` 映射 `$`/`€`/`£`/`¥`，其他 ISO 4217 代码及 `Code`/`Name` 模式输出代码前缀）和 `Percent`（乘 100 并加 `%`），支持千分位分组、`minimumIntegerDigits`、half-up 舍入与负零归一化。
- 日期与时间：设置 `dateStyle` 或不指定选项时输出 ISO 日期（`YYYY-MM-DD`），支持 12 小时制（`AM`/`PM`）与 24 小时制，使用 Sakamoto 算法计算公历星期，输出 UTC 偏移（`Z` 或 `+HH:MM`/`-HH:MM`），并支持组件选项（`weekday`、`era`、`year`、`month`、`day`、`hour`、`minute`、`second`、`timeZoneName`）。

### `NUMBER(...)` 选项

所有选项值都在编译期校验（`E3008`）。

| 选项 | 允许取值 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `style` | `"decimal"`、`"currency"`、`"percent"` | `"decimal"` | 选 `"currency"` 时必须提供 `currency` |
| `useGrouping` | `"true"`、`"false"` | `"true"` | 必须为字符串字面量 |
| `minimumIntegerDigits` | 整数字面量 `1..=21` | `1` | 整数部分不足位数时前补零 |
| `minimumFractionDigits` | 整数字面量 `0..=18` | `0` | 不能大于 `maximumFractionDigits` |
| `maximumFractionDigits` | 整数字面量 `0..=18` | 未设置（`hasMaximumFractionDigits = false`） | 输入小数位更多时按 half-up 舍入 |
| `currency` | 3 位 ASCII 字母（ISO 4217） | `""` | 编译期转为大写；仅在 `style: "currency"` 时允许 |
| `currencyDisplay` | `"symbol"`、`"code"`、`"name"` | `"symbol"` | 仅在 `style: "currency"` 时允许 |

### `DATETIME(...)` 选项

所有选项值都在编译期校验（`E3008`）。同时指定 `dateStyle`/`timeStyle` 与任意单独组件选项（`weekday`、`era`、`year`、`month`、`day`、`hour`、`minute`、`second`、`timeZoneName`）会触发 `E3008`。

| 选项 | 允许取值 | 默认值 |
| --- | --- | --- |
| `dateStyle` | `"full"`、`"long"`、`"medium"`、`"short"` | `DateTimeStyle.None` |
| `timeStyle` | `"full"`、`"long"`、`"medium"`、`"short"` | `DateTimeStyle.None` |
| `hour12` | `"true"`、`"false"` | 未设置（`hasHour12 = false`） |
| `weekday` | `"narrow"`、`"short"`、`"long"` | `TextWidth.None` |
| `era` | `"narrow"`、`"short"`、`"long"` | `TextWidth.None` |
| `year` | `"numeric"`、`"2-digit"` | `NumericStyle.None` |
| `month` | `"numeric"`、`"2-digit"`、`"narrow"`、`"short"`、`"long"` | `MonthStyle.None` |
| `day` | `"numeric"`、`"2-digit"` | `NumericStyle.None` |
| `hour` | `"numeric"`、`"2-digit"` | `NumericStyle.None` |
| `minute` | `"numeric"`、`"2-digit"` | `NumericStyle.None` |
| `second` | `"numeric"`、`"2-digit"` | `NumericStyle.None` |
| `timeZoneName` | `"short"`、`"long"` | `TextWidth.None` |

### 实现自定义格式化器

在自定义类型上实现 `L10nFormatter`，即可按规范化 `locale` 标签（`"en"`、`"de"`、`"ru"`、`"zh-Hans"`）分发语言区域格式规则：

```clever
import i18n.*

data CustomFormatter(val name: String)

impl L10nFormatter for CustomFormatter {
  fun formatNumber(
    &this,
    locale: &String,
    value: &DecimalValue,
    options: &NumberFormatOptions,
  ): String {
    val groupSep = if (locale == "de") { "." } else if (locale == "ru") { " " } else { "," }
    val decSep = if (locale == "de" || locale == "ru") { "," } else { "." }
    BasicFormatter(groupSep, decSep).formatNumber(locale, value, options)
  }

  fun formatDateTime(
    &this,
    locale: &String,
    value: &DateTimeValue,
    options: &DateTimeFormatOptions,
  ): String = basicFormatter().formatDateTime(locale, value, options)
}
```

当语言区域通过 `missing_key_policy = "fallback"` 继承祖先模板时，生成方法仍会把当前请求语言区域的规范化标签传给 `L10nFormatter`。例如在 `examples/l3_formatting/` 中，`AppLocale.De.auditReceipt(host, amount, dt)` 虽然复用了 `en` 的模板，但传给 `host` 的 `locale` 参数仍是 `"de"`，因此数字与日期按德语格式渲染。

## 已证明的运行时不变量

`scripts/verify.sh prove` 会先检查 `runtime/src/*.clvr` 不含 `sorry`、`admit` 或 `axiom`，再对四个核心运行时模块运行 `clever prove --incremental`：

```bash
./scripts/verify.sh prove
```

| 模块 | 已证明用户义务 | 验证不变量 |
| --- | --- | --- |
| `runtime/src/locale.clvr` | 20（19 条 `law` + `matchLocale.ensures.0`） | ASCII 大小写转换幂等性与字符类保持、7 位字符类互不相交、文字子标签优先于语言的 RTL/LTR 判定、`specificityBits <= 3`、`parent()` 每次严格减 1 且 3 步内归零、`matchLocale` 返回值严格小于 `supported.len` |
| `runtime/src/plural.clvr` | 19 条 `law` | `pluralOperandsI64` 的 `I64.MIN` 安全性与符号对称性、`pluralOperandsU64` 与 `pluralOperandsDecimal` 边界及小数位钳制、`en`/`fr`/`ru`/`pl`/`cs`/`ar`/`other` 的 CLDR 基数与序数边界契约 |
| `runtime/src/bidi.clvr` | 12 条 `law` | LRI、RLI、FSI、PDI 的精确 3 字节 UTF-8 编码与合法性、码点与字节三元组两两相异、UTF-8 3 字节编解码往返一致、`isolatedByteLen` 单调性与 `+6`/`+12` 字节界、单层及嵌套隔离深度平衡 |
| `runtime/src/format.clvr` | 20 条 `law` | `clampScale` 上界（`<= 18`）与幂等性、`effectiveMinFrac <= effectiveMaxFrac <= 18`、`decimalFromU64`/`decimalFromI64`/`decimalValue` 不变量（含 `I64.MIN` 与零值符号规范化）、`toPluralOperands` 一致性、`DateTimeValue` 字段钳制上界、`hourTo12` 范围（`1..=12`）、Sakamoto `gregorianWeekday` 范围（`0..=6`）与日历锚点日期 |

所有运行时辅助函数对越界输入执行钳制，并采用宽整型或防溢出整数运算（`uabs`、`U128` 与显式边界检查），避免在 `I64.MIN` 或非法日历字段等边界值上触发运行时陷阱。
