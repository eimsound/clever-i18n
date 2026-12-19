# Fluent and type annotations

`clever-i18n` parses `.ftl` files with `fluent-syntax` and lowers them through `package i18n.compiler`. Every message, attribute, term reference, plural rule, and format option is resolved and type-checked ahead of time.

## Supported Fluent syntax by tier

### L1 core messages, attributes, terms, and selectors

- **Static messages and message attributes.** Message values (`app-title = CleverLang`) and attributes (`login-btn` with `.label`, `.placeholder`, `.tooltip`) compile to methods on the generated locale enum (`appTitle(&this)`, `loginBtnLabel(&this)`).
- **Parameterless terms.** Terms (`-brand = CleverLang`) are inlined at compile time into every referencing message.
- **Variable interpolation.** Placeables (`{ $name }`) append formatted values to a `StringBuilder`. When `use_isolating = true` (the default), compound patterns wrap each interpolated placeable in Unicode FSI (`U+2068`) and PDI (`U+2069`).
- **Plural selectors.** Select expressions using CLDR categories (`zero`, `one`, `two`, `few`, `many`, `other`) and exact numeric keys (`[0]`, `[1]`, `[42]`) compile to direct calls to the locale's CLDR rule function (`cardinalEn`, `cardinalAr`, `cardinalRu`, `cardinalPl`, `ordinalEn`, and others). Every select expression requires exactly one `*` default variant (rejected by the Fluent parser with `E2001`, and guarded in the compiler by `E3003`).
- **Discrete string and enum selectors.** Select expressions with non-plural string keys (such as `[admin]`, `[editor]`, `*[guest]`) generate a typed `@derive(Eq, Show) enum <Name>: U16`. Adding `# @param tier: String` emits `tier: &String` with zero generated selector enums.

### L2 parameterized terms, composition, and nested selectors

- **Parameterized terms.** Terms can accept named literal arguments (`-brand(case: "genitive")`) and select on them inside the term body:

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

    Term evaluation runs with strict lexical scope isolation. A term body can read only its own named literal arguments (`E3006` rejects positional arguments, non-literal arguments, duplicate named arguments, or unbound variables in a term).

- **Term attributes as selectors.** Selectors can dispatch on term attributes (`{ -brand.gender -> ... }`). Because term attributes are constant per locale, `clever-i18n` selects the matching variant at compile time and eliminates dead branches.
- **Acyclic message and attribute composition.** Messages can reference other messages (`{ invoice-total }`) or attributes (`{ sync-status.ready }`). Parameters required by a referenced entry propagate transitively to the caller's generated method signature. Static targets up to 256 bytes (`INLINE_STATIC_MAX_BYTES = 256`) are inlined; larger static targets and dynamic targets compile to internal helper calls so code size does not grow exponentially.
- **Nested selectors and compile-time bounds.** Select expressions can nest up to depth 16 (`MAX_SELECT_DEPTH = 16`). Compile-time reference chains cannot contain cycles (`E3002`), cannot exceed expansion depth 32 (`MAX_EXPANSION_DEPTH = 32`), and cannot write more than 100 placeables per message or attribute (`MAX_PLACEABLES = 100`, matching Fluent's limit). Exceeding any limit fails with `E3007`.

### L3 built-in `NUMBER` and `DATETIME` formatting

`clever-i18n` supports two built-in Fluent functions: `NUMBER(...)` and `DATETIME(...)`. Calling any other function fails with `E2201`.

```fluent
invoice-total = Total due: { NUMBER($amount, style: "currency", currency: "USD", currencyDisplay: "symbol", minimumFractionDigits: 2, maximumFractionDigits: 2) }

base-fee-notice = Standard cap: { NUMBER(1234.5, minimumFractionDigits: 2) }

scheduled-payout = Payout scheduled: { DATETIME($at, dateStyle: "medium", timeStyle: "short", hour12: "true") }
```

- `NUMBER(...)` accepts either a variable (`$amount`) or a constant numeric literal (`1234.5`) plus validated named literal options.
- `NUMBER(...)` also works as a plural selector (`{ NUMBER($count, minimumFractionDigits: 2) -> ... }`). When `NUMBER(...)` appears only as a selector and never formats output text, the generated method computes plural operands via `toPluralOperandsWithOptions` and takes no `formatter` parameter.
- `DATETIME(...)` accepts a `DateTimeValue` variable (`$at`) plus validated style or component options.
- Plain `Decimal` interpolation (such as `# @param price: Decimal` with `total = { $price }`) and plain `DateTime` interpolation (such as `# @param at: DateTime` with `stamp = { $at }`) also lower to formatting calls using default options, so they generate `<F: L10nFormatter>` method signatures (for example `fun <F: L10nFormatter> total(&this, formatter: &F, price: &DecimalValue): String`).
- When an entry references another message that formats values (such as `invoice-summary = Invoice for { $customer }: { invoice-total }`), the `<F: L10nFormatter>` type parameter and `formatter: &F` argument propagate transitively to the caller.

See [Runtime and formatting](runtime-and-formatting.md) for the complete option tables for `NUMBER(...)` and `DATETIME(...)`.

## Automatic parameter type inference

`clever-i18n` infers parameter types across all locales that define a message or attribute:

| Parameter usage in `.ftl` | Inferred type | Generated CleverLang type |
| --- | --- | --- |
| Passed to `DATETIME($x, ...)` | `DateTime` | `&DateTimeValue` |
| Plural selector with a fractional numeric key (such as `[0.50]`), or passed to `NUMBER($x, ...)` without a plain plural selector | `Decimal` | `&DecimalValue` |
| Plain plural selector (CLDR category or integer numeric keys), including `$n` used as both a plain plural selector and `NUMBER($n)` unless constrained to `Decimal` | `I64` | `I64` |
| Discrete non-plural selector without `# @param x: String` | Generated `Enum` | `<Entry><Param>` (`enum : U16`) |
| Plain text interpolation (`{ $x }`) | `String` | `&String` |

All locales defining the same message or attribute must agree on the parameter set (`E4003`) and parameter types (`E4004`).

## Comment annotations

Attach `# @param` and `# @plural` directives as message comments immediately above a message definition. Omit the leading `$` in variable names.

### `# @param` directives

Write `# @param <name>: <Type>` in a comment immediately above the message definition.

| Annotation | Generated CleverLang parameter type | Typical use |
| --- | --- | --- |
| `String` | `&String` | Match a discrete selector as a string (`tier: &String`) with zero generated selector enums |
| `I64` | `I64` | Explicit signed 64-bit integer for plain interpolation or `NUMBER($count, ...)` |
| `U64` | `U64` | Explicit unsigned 64-bit integer (for example order IDs or byte counts) |
| `Decimal` | `&DecimalValue` | Exact fixed-point decimal passed to a plural selector or plain interpolation (`{ $price }` formats via `L10nFormatter` with default options) |
| `DateTime` | `&DateTimeValue` | Explicit date-time parameter (`{ $at }` formats via `L10nFormatter` with default options) |
| `Enum(v1, v2, ...)` | Generated `@derive(Eq, Show) enum <Name>: U16` | Declare an explicit variant set across locales even if one locale matches only a subset of keys |

Example:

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

### `# @plural` directives

Plural selectors default to CLDR `cardinal` rules. Use `# @plural` to select `ordinal` rules (or explicitly state `cardinal`):

- **Unscoped.** `# @plural ordinal` or `# @plural cardinal` applies to every plural selector in that message that lacks a variable-scoped directive.
- **Variable-scoped.** `# @plural <var>: ordinal` or `# @plural <var>: cardinal` applies only to `$<var>`, which supports messages with multiple plural selectors.

```fluent
# @plural ordinal
place-rank = { $rank ->
    [one] { $rank }st place
    [two] { $rank }nd place
    [few] { $rank }rd place
   *[other] { $rank }th place
}
```

Malformed syntax, unknown types, empty `Enum()`, leading `$` in names, or duplicate directives for the same parameter fail with `E3005`.

## Fallback chains and locale graphs

`clever-i18n` builds a validated fallback graph from `i18n.default_locale`, `i18n.locales`, and `[fallbacks]` in `clever-i18n.toml`:

1. Every configured locale tag is parsed and canonicalized according to BCP-47 (`E1002` on invalid or duplicate canonical tags).
2. `default_locale` must appear in `i18n.locales` (`E1003`).
3. For each non-default locale, the fallback chain starts with the locale itself, traverses explicit targets in `[fallbacks]` recursively depth-first (for example, with `de = ["fr-CA", "es"]` when `fr` is also configured, a missing message in `fr-CA` resolves through `fr` before trying `es`), then strips the locale's own BCP-47 subtags to any configured parent locale (for example `zh-Hant-TW` to `zh-Hant` to `zh` if present in `locales`, also recursively depth-first), skipping duplicates, and appends `default_locale` at the end.
4. `default_locale` cannot define custom fallback targets and cannot appear before other targets in a `[fallbacks]` list (`E1004`). Cycles in custom or parent edges fail with `E1004`.

When `missing_key_policy = "fallback"` (the default), a locale that omits a message or attribute binds at compile time to the first ancestor in its fallback chain that defines that entry. If the inherited entry uses `L10nFormatter`, the generated method still passes the requested locale's tag (for example `"de"`) to `formatNumber` and `formatDateTime`.

When `missing_key_policy = "error"`, every configured locale must define every message value and attribute present in `default_locale` (`E4001`). Under both policies, any message or attribute present in a non-default locale but absent from `default_locale` fails with `E4002`.

## Generated CleverLang naming

`clever-i18n` converts Fluent hyphenated identifiers to CleverLang naming conventions:

- Message values become camelCase methods on the locale enum (`items-count` becomes `itemsCount`).
- Message attributes append PascalCase attribute names (`login-btn` with `.label` becomes `loginBtnLabel`).
- Generated select enums concatenate PascalCase entry and parameter names (`user-role-badge` with `$role` becomes `UserRoleBadgeRole`), with PascalCase variants (`Admin`, `Editor`, `Guest`).
- Configured locales become PascalCase enum variants (`zh-Hant-TW` becomes `AppLocale.ZhHantTw`).

Collisions between generated symbols fail with `E5001`. Collisions with reserved CleverLang keywords or built-in type names fail with `E5002`.

## Compile-time diagnostic codes

Every compile-time diagnostic reports a code (`E1001` through `E5002`), message, optional file path, optional 1-based line and Unicode column span, and optional help hint. Spans are omitted for file-level diagnostics and config-field checks such as `locales_dir = ""` (`E1001` reports the file path with no line or column).

| Code | Category | Condition |
| --- | --- | --- |
| `E1001` | Config | TOML syntax error, empty required path or name (emitted with file path and optional span), or unknown field. In the CLI, a missing or unreadable config file exits `2` with plain `error: failed to read config` without emitting `E1001` |
| `E1002` | Config | Invalid BCP-47 locale tag (in `i18n.locales`, `default_locale`, or `[fallbacks]`), or duplicate canonical locale in `i18n.locales` |
| `E1003` | Config | `default_locale` is missing from `i18n.locales` |
| `E1004` | Config | Fallback cycle, unknown fallback source or target, duplicate canonical fallback source (for example `de = ["fr"]` and `DE = ["fr"]`; duplicate targets such as `["fr", "FR"]` are accepted and deduplicated), or invalid placement of `default_locale` |
| `E1005` | Discovery | Missing `locales_dir`, missing `.ftl` files or an empty locale directory, unreadable or invalid UTF-8 `.ftl` files, non-canonical locale path casing, or conflicting directory and single-file layouts (an empty `.ftl` file is valid and succeeds with `0 entries`) |
| `E2001` | Syntax | Fluent syntax error reported by `fluent-syntax`, including missing `*` default variants or duplicate `*` default variants (caught during parsing before compiler-level `E3003` validation) |
| `E2101` | Feature gate | Parameterized or dynamic term rejected under Phase 1 gate |
| `E2102` | Feature gate | Term attribute reference (`-term.attr`) rejected under Phase 1 gate |
| `E2103` | Feature gate | Message or attribute reference rejected under Phase 1 gate |
| `E2104` | Feature gate | Nested select expression rejected under Phase 1 gate |
| `E2105` | Feature gate | Non-variable select selector rejected under Phase 1 gate |
| `E2201` | Functions | Unsupported or unknown Fluent function call (only `NUMBER(...)` and `DATETIME(...)` are supported) |
| `E3001` | References | Unknown term, message, or attribute reference |
| `E3002` | References | Cyclic term or message reference |
| `E3003` | Selectors | Compiler-level validation for missing or multiple `*` default variants in a lowered select expression (missing or duplicate `*` variants in `.ftl` files fail earlier in `fluent-syntax` with `E2001`) |
| `E3004` | Duplicates | Duplicate message ID, term ID, attribute ID, or variant key |
| `E3005` | Annotations | Invalid or duplicate `# @param` or `# @plural` directive |
| `E3006` | Terms | Invalid term argument (positional, non-literal, duplicate named argument, or unbound term variable) |
| `E3007` | Limits | Select nesting depth exceeds 16, reference expansion depth exceeds 32, or placeables per message exceed 100 |
| `E3008` | Formatting | Invalid `NUMBER(...)` or `DATETIME(...)` argument or option (for example `minimumFractionDigits > maximumFractionDigits`, `style: "currency"` without `currency`, or mixing `dateStyle`/`timeStyle` with component options) |
| `E4001` | Completeness | Missing message value or attribute in a non-default locale when `missing_key_policy = "error"` |
| `E4002` | Completeness | Orphan message or attribute in a non-default locale absent from `default_locale` |
| `E4003` | Types | Parameter set mismatch across locales for the same entry |
| `E4004` | Types | Parameter type conflict within or across locales |
| `E4005` | Plurals | Unknown or unsupported CLDR plural category key for the locale's plural rule |
| `E5001` | Codegen | Collision between generated CleverLang symbol names or enum variant names |
| `E5002` | Codegen | Generated identifier or enum variant collides with a reserved CleverLang keyword or built-in type |
