# Fluent 语法与类型注解

`clever-i18n` 通过 `fluent-syntax` 解析 `.ftl` 文件，再由 `package i18n.compiler` 转换为中间表示（IR）并完成求值与类型检查。所有消息、属性、术语引用、复数规则和格式化选项都在编译期解析并验证。

## 各层级支持的 Fluent 语法

### L1：核心消息、属性、术语与选择器

- **静态消息与消息属性。** 消息主体（`app-title = CleverLang`）与属性（`login-btn` 下的 `.label`、`.placeholder`、`.tooltip`）编译为生成语言区域枚举上的方法（`appTitle(&this)`、`loginBtnLabel(&this)`）。
- **无参术语。** 术语（`-brand = CleverLang`）在编译期直接内联到引用它的消息中。
- **变量插值。** 占位表达式（`{ $name }`）将值写入 `StringBuilder`。默认 `use_isolating = true` 时，复合模式会用 Unicode FSI（`U+2068`）与 PDI（`U+2069`）包裹每个插值占位符。
- **复数选择器。** 使用 CLDR 类别键（`zero`、`one`、`two`、`few`、`many`、`other`）和精确数字键（`[0]`、`[1]`、`[42]`）的选择表达式直接编译为目标语言区域的 CLDR 规则函数调用（如 `cardinalEn`、`cardinalAr`、`cardinalRu`、`cardinalPl`、`ordinalEn`）。每个选择表达式必须有且仅有一个 `*` 默认分支（Fluent 解析器以 `E2001` 拒绝缺失或重复默认分支，编译器层另以 `E3003` 兜底校验）。
- **离散字符串与枚举选择器。** 使用非复数字符串键（如 `[admin]`、`[editor]`、`*[guest]`）的选择表达式会自动生成 `@derive(Eq, Show) enum <Name>: U16`。添加 `# @param tier: String` 后，生成 `tier: &String` 参数且不生成任何选择器枚举。

### L2：参数化术语、组合引用与嵌套选择器

- **参数化术语。** 术语可接受命名静态字面量参数（`-brand(case: "genitive")`）并在术语体内按参数选择分支：

    ```fluent
    -brand = { $case ->
        [accusative] den CleverSync-Dienst
        [dative] dem CleverSync-Dienst
        [genitive] des CleverSync-Dienstes
       *[nominative] der CleverSync-Dienst
    }
        .gender = masculine

    settings-title = Einstellungen { -brand(case: "genitive") }
    ```

    术语求值采用严格的词法作用域隔离。术语体内只能访问自身的命名静态字面量参数；位置参数、非常量参数、重复命名参数或未绑定变量会触发 `E3006`。

- **术语属性选择器。** 选择表达式可按术语属性分支（`{ -brand.gender -> ... }`）。由于术语属性在每个语言区域中都是编译期常量，`clever-i18n` 在编译期确定命中分支并消除死分支。
- **无环消息与属性组合。** 消息可引用其他消息（`{ invoice-total }`）或属性（`{ sync-status.ready }`），被引用条目的参数会自动传递到调用方的方法签名中。长度不超过 256 字节（`INLINE_STATIC_MAX_BYTES = 256`）的静态目标直接内联，更大的静态目标及动态目标编译为内部辅助函数调用，避免代码指数膨胀。
- **嵌套选择器与编译期上限。** 选择表达式最多嵌套 16 层（`MAX_SELECT_DEPTH = 16`）。引用链不能成环（`E3002`），编译期引用展开深度上限为 32（`MAX_EXPANSION_DEPTH = 32`），单条消息或属性写入的占位符总数不能超过 100（`MAX_PLACEABLES = 100`，与 Fluent 规范一致）。超出上限会报 `E3007`。

### L3：内置 `NUMBER` 与 `DATETIME` 格式化

`clever-i18n` 支持两个内置 Fluent 函数：`NUMBER(...)` 与 `DATETIME(...)`。调用其他任何函数都会报 `E2201`。

```fluent
invoice-total = Total due: { NUMBER($amount, style: "currency", currency: "USD", currencyDisplay: "symbol", minimumFractionDigits: 2, maximumFractionDigits: 2) }

base-fee-notice = Standard cap: { NUMBER(1234.5, minimumFractionDigits: 2) }

scheduled-payout = Payout scheduled: { DATETIME($at, dateStyle: "medium", timeStyle: "short", hour12: "true") }
```

- `NUMBER(...)` 接受变量（`$amount`）或数字字面量常量（`1234.5`）以及经编译期校验的命名选项。
- `NUMBER(...)` 也可作为复数选择器（`{ NUMBER($count, minimumFractionDigits: 2) -> ... }`）。如果 `NUMBER(...)` 仅用于复数选择而不用于格式化输出，生成方法只调用 `toPluralOperandsWithOptions`，不接收 `formatter` 参数。
- `DATETIME(...)` 接受 `DateTimeValue` 变量（`$at`）以及风格或组件选项。
- 直接插值 `Decimal` 参数（如 `# @param price: Decimal` 配合 `total = { $price }`）或直接插值 `DateTime` 参数（如 `# @param at: DateTime` 配合 `stamp = { $at }`）同样会按默认选项触发格式化，生成带 `<F: L10nFormatter>` 的方法签名（例如 `fun <F: L10nFormatter> total(&this, formatter: &F, price: &DecimalValue): String`）。
- 当一条消息引用了包含格式化调用的消息（例如 `invoice-summary = Invoice for { $customer }: { invoice-total }`），`<F: L10nFormatter>` 泛型约束与 `formatter: &F` 参数会自动传递到调用方。

`NUMBER(...)` 与 `DATETIME(...)` 的完整选项表见[运行时与格式化](runtime-and-formatting.md)。

## 自动参数类型推导

`clever-i18n` 会综合所有定义了该消息或属性的语言区域，自动推导参数类型：

| `.ftl` 中的参数用法 | 推导类型 | 生成的 CleverLang 参数类型 |
| --- | --- | --- |
| 传入 `DATETIME($x, ...)` | `DateTime` | `&DateTimeValue` |
| 包含小数数字键（如 `[0.50]`）的复数选择器，或在未作普通复数选择器时传入 `NUMBER($x, ...)` | `Decimal` | `&DecimalValue` |
| 普通复数选择器（CLDR 类别键或整数数字键），包括同一变量 `$n` 同时作普通复数选择器与 `NUMBER($n)` 且未受 `Decimal` 约束的情况 | `I64` | `I64` |
| 作为离散非复数选择器且无 `# @param x: String` 注解 | 生成 `Enum` | `<Entry><Param>`（`enum : U16`） |
| 普通文本插值（`{ $x }`） | `String` | `&String` |

定义同一条目的所有语言区域必须具有一致的参数集合（`E4003`）和兼容的参数类型（`E4004`）。

## 注释注解

将 `# @param` 与 `# @plural` 写在紧邻消息定义上方的注释中。参数名不要带前缀 `$`。

### `# @param` 注解

语法：`# @param <name>: <Type>`

| 注解类型 | 生成的 CleverLang 参数类型 | 常见用途 |
| --- | --- | --- |
| `String` | `&String` | 对离散选择器按字符串匹配（生成 `tier: &String`），不生成任何选择器枚举 |
| `I64` | `I64` | 为普通插值或 `NUMBER($count, ...)` 显式指定有符号 64 位整数 |
| `U64` | `U64` | 显式指定无符号 64 位整数（例如订单号或字节数） |
| `Decimal` | `&DecimalValue` | 将精确十进制数传入复数选择器或普通插值（`{ $price }` 会按默认选项调用 `L10nFormatter` 格式化） |
| `DateTime` | `&DateTimeValue` | 显式声明日期时间参数（`{ $at }` 会按默认选项调用 `L10nFormatter` 格式化） |
| `Enum(v1, v2, ...)` | 生成 `@derive(Eq, Show) enum <Name>: U16` | 显式声明跨语言区域共享的完整枚举变体集合，即使单个语言区域文件只覆盖其中部分分支 |

示例：

```fluent
# @param id: U64
reference-code = Order #{ NUMBER($id, useGrouping: "false") }

# @param count: Decimal
plain-unit-selector = { $count ->
    [one] Single unit
   *[other] Multiple or fractional units
}

# @param role: Enum(admin, editor, guest)
user-role-badge = { $role ->
    [admin] Administrator
    [editor] Editor
   *[guest] Guest
}

# @param tier: String
plan-label = { $tier ->
    [pro] Pro plan
   *[other] Standard plan
}
```

### `# @plural` 注解

复数选择器默认使用 CLDR `cardinal`（基数）规则。需要序数规则（或显式标注基数）时使用 `# @plural`：

- **消息级默认：** `# @plural ordinal` 或 `# @plural cardinal`，作用于该消息内未单独指定规则的复数选择器。
- **按变量指定：** `# @plural <var>: ordinal` 或 `# @plural <var>: cardinal`，仅作用于 `$<var>`，适合一条消息包含多个复数选择器的场景。

```fluent
# @plural ordinal
place-rank = { $rank ->
    [one] { $rank }st place
    [two] { $rank }nd place
    [few] { $rank }rd place
   *[other] { $rank }th place
}
```

语法错误、未知类型、空 `Enum()`、变量名误带 `$` 或对同一参数重复声明注解都会报 `E3005`。

## 回退链与语言区域图

`clever-i18n` 根据 `clever-i18n.toml` 中的 `i18n.default_locale`、`i18n.locales` 和 `[fallbacks]` 构建经验证的回退图：

1. 按 BCP-47 规则解析并规范化每个配置的语言区域标签；无效标签或规范化后重复的标签会报 `E1002`。
2. `default_locale` 必须包含在 `i18n.locales` 中（`E1003`）。
3. 每个非默认语言区域的回退链从自身开始，按深度优先递归遍历 `[fallbacks]` 中显式声明的目标（例如配置 `de = ["fr-CA", "es"]` 且 `locales` 中包含 `fr` 时，`fr-CA` 缺失的消息会先沿其回退链尝试 `fr`，再尝试 `es`），随后按 BCP-47 父标签剥离规则递归接入自身已配置的父语言区域（例如 `zh-Hant-TW` → `zh-Hant` → `zh`，若已在 `locales` 中配置），全程跳过已访问节点，最后以 `default_locale` 结尾。
4. `default_locale` 不能配置自定义回退目标，也不能出现在某个 `[fallbacks]` 列表的非末尾位置（`E1004`）。显式规则或父子关系构成环路时会报 `E1004`。

当 `missing_key_policy = "fallback"`（默认值）时，某个语言区域缺失的消息或属性会在编译期静态绑定到回退链中第一个定义该条目的祖先语言区域。如果继承的模板使用了 `L10nFormatter`，生成的方法仍会将当前请求语言区域的标签（例如 `"de"`）传给 `formatNumber` 与 `formatDateTime`。

当 `missing_key_policy = "error"` 时，每个配置的语言区域都必须定义 `default_locale` 中存在的所有消息主体和属性（`E4001`）。无论采用哪种策略，非默认语言区域中出现但 `default_locale` 中不存在的孤立条目都会报 `E4002`。

## 生成的 CleverLang 命名规则

`clever-i18n` 将 Fluent 连字符标识符映射为 CleverLang 命名风格：

- 消息主体映射为语言区域枚举上的小驼峰方法（`items-count` → `itemsCount`）。
- 消息属性在消息名后拼接大驼峰属性名（`login-btn` 的 `.label` → `loginBtnLabel`）。
- 生成的选择器枚举拼接大驼峰条目名与参数名（`user-role-badge` 的 `$role` → `UserRoleBadgeRole`），变体为大驼峰（`Admin`、`Editor`、`Guest`）。
- 配置的语言区域映射为大驼峰枚举变体（`zh-Hant-TW` → `AppLocale.ZhHantTw`）。

生成符号互相冲突会报 `E5001`；与 CleverLang 保留关键字或内置类型名冲突会报 `E5002`。

## 编译期诊断错误码

每条编译期诊断都会报告错误码（`E1001` 至 `E5002`）、错误描述、可选文件路径、可选从 1 开始的行号与 Unicode 列号以及可选修复提示。文件级错误和部分配置字段校验不包含行列位置（例如 `locales_dir = ""` 报 `E1001` 时只附带文件路径，不含行号与列号）。

| 错误码 | 分类 | 触发条件 |
| --- | --- | --- |
| `E1001` | 配置 | TOML 语法错误、必填路径或名称为空（附带文件路径，行列位置可选），或存在未知字段。在 CLI 中，缺失或不可读的配置文件会直接以退出码 `2` 输出 `error: failed to read config`，不发出 `E1001` |
| `E1002` | 配置 | `i18n.locales`、`default_locale` 或 `[fallbacks]` 中存在无效 BCP-47 标签，或 `i18n.locales` 中存在规范化后重复的标签 |
| `E1003` | 配置 | `default_locale` 未出现在 `i18n.locales` 中 |
| `E1004` | 配置 | 回退图成环、引用未配置语言区域、重复的规范化回退源（例如 `de = ["fr"]` 与 `DE = ["fr"]`；目标列表中的重复项如 `["fr", "FR"]` 会被接受并去重），或 `default_locale` 位置非法 |
| `E1005` | 文件发现 | `locales_dir` 不存在、某语言区域缺少 `.ftl` 文件或目录为空、`.ftl` 文件不可读或包含无效 UTF-8、路径大小写未规范化，或目录布局与单文件布局同时存在（空 `.ftl` 文件合法，退出码 `0` 且 `0 entries`） |
| `E2001` | 语法 | `fluent-syntax` 报告的 Fluent 语法错误，包括缺失 `*` 默认分支或重复 `*` 默认分支（在编译器 `E3003` 校验之前由解析器直接报错） |
| `E2101` | 阶段门禁 | Phase 1 门禁拒绝的参数化或动态术语 |
| `E2102` | 阶段门禁 | Phase 1 门禁拒绝的术语属性引用（`-term.attr`） |
| `E2103` | 阶段门禁 | Phase 1 门禁拒绝的消息或属性引用 |
| `E2104` | 阶段门禁 | Phase 1 门禁拒绝的嵌套选择表达式 |
| `E2105` | 阶段门禁 | Phase 1 门禁拒绝的非变量选择器 |
| `E2201` | 内置函数 | 不支持或未知的 Fluent 函数调用（仅支持 `NUMBER(...)` 与 `DATETIME(...)`） |
| `E3001` | 引用 | 未知的术语、消息或属性引用 |
| `E3002` | 引用 | 术语或消息循环引用 |
| `E3003` | 选择器 | 编译器对中间表示选择表达式缺失或多个 `*` 默认分支的兜底校验（常规 `.ftl` 文件中缺失或重复 `*` 分支会先在 `fluent-syntax` 解析阶段报 `E2001`） |
| `E3004` | 重复定义 | 重复的消息 ID、术语 ID、属性 ID 或分支键 |
| `E3005` | 注解 | 无效或重复的 `# @param` / `# @plural` 注解指令 |
| `E3006` | 术语 | 非法术语实参（位置参数、非字面量参数、重复命名参数或术语内未绑定变量） |
| `E3007` | 上限 | 选择器嵌套深度超过 16、引用展开深度超过 32，或单条消息占位符数超过 100 |
| `E3008` | 格式化 | `NUMBER(...)` 或 `DATETIME(...)` 参数或选项非法（例如 `minimumFractionDigits > maximumFractionDigits`、`style: "currency"` 缺少 `currency`，或混用 `dateStyle`/`timeStyle` 与组件选项） |
| `E4001` | 完整性 | `missing_key_policy = "error"` 下非默认语言区域缺少消息主体或属性 |
| `E4002` | 完整性 | 非默认语言区域包含 `default_locale` 中不存在的孤立消息或属性 |
| `E4003` | 类型 | 同一条目在不同语言区域之间的参数集合不一致 |
| `E4004` | 类型 | 同语言区域内或跨语言区域的参数类型冲突 |
| `E4005` | 复数 | 目标语言区域复数规则不支持的 CLDR 复数类别键 |
| `E5001` | 代码生成 | 生成的 CleverLang 符号名或枚举变体名冲突 |
| `E5002` | 代码生成 | 生成的标识符或枚举变体与 CleverLang 保留关键字或内置类型名冲突 |
