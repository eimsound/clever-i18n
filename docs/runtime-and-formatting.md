# Runtime and formatting

The `i18n` CleverLang package (`runtime/`) provides the runtime types and pure-integer algorithms called by generated `.clvr` code and application code. It depends only on CleverLang's built-in `std` package and uses no floating-point math, OS APIs, or bundled CLDR formatting databases.

## Package layout

| File | Responsibility |
| --- | --- |
| `runtime/src/locale.clvr` | BCP-47 `Locale` parsing and canonicalization, `TextDirection`, parent stripping, fallback chains, and `matchLocale` |
| `runtime/src/plural.clvr` | Exact integer `PluralOperands`, `PluralCategory`, and CLDR cardinal and ordinal plural evaluators |
| `runtime/src/bidi.clvr` | Unicode UAX #9 Bidi isolate constants, `StringBuilder` isolate helpers, `isolate`, and `isolateDir` |
| `runtime/src/format.clvr` | `DecimalValue`, `DateTimeValue`, `NumberFormatOptions`, `DateTimeFormatOptions`, `trait L10nFormatter`, and `BasicFormatter` |
| `runtime/src/string_util.clvr` | `buildString` receiver-lambda helper and re-export of `std.strings.StringBuilder` |

## Locales, direction, and matching

`parseLocale(tag: &String): Result<Locale, LocaleError>` parses a strict subset of BCP-47 language tags separated by `-` or `_`: a required 2- or 3-letter ASCII language subtag, an optional 4-letter ASCII script subtag, an optional 2-letter ASCII or 3-digit region subtag, and up to 4 unique variant subtags (`MAX_VARIANTS = 4`, each 5 to 8 ASCII alphanumeric characters or 4 characters starting with a digit). It normalizes casing (lowercase language, Titlecase script, uppercase region, lowercase variants) and rejects BCP-47 extension and private-use sequences (such as `-u-nu-latn` or `-x-private`) with `LocaleError.InvalidSubtag`.

```clever
import i18n.*

fun parseExample(): Result<Locale, LocaleError> {
  parseLocale("zh_hant_tw") // Ok(Locale("zh", "Hant", "TW", ""))
}
```

`LocaleError` reports five error variants: `Empty`, `InvalidChar(offset)`, `InvalidLanguage`, `InvalidSubtag(offset)`, and `TooManyVariants`.

### `Locale` methods and negotiation

| Symbol | Signature | Behavior |
| --- | --- | --- |
| `Locale.toTag` | `fun toTag(&this): String` | Formats the canonical hyphen-separated BCP-47 tag (for example `"zh-Hant-TW"`) |
| `Locale.direction` | `fun direction(&this): TextDirection` | Returns `TextDirection.Rtl` or `TextDirection.Ltr`. An explicit script overrides the language subtag; covers 12 RTL scripts (`Arab`, `Hebr`, `Syrc`, `Thaa`, `Nkoo`, `Adlm`, `Tfng`, `Mend`, `Rohg`, `Samr`, `Mand`, `Yezi`) and 20 RTL languages (`ar`, `he`, `iw`, `fa`, `ur`, `ps`, `sd`, `yi`, `ji`, `ug`, `dv`, `syr`, `ckb`, `azb`, `glk`, `mzn`, `nqo`, `pnb`, `prs`, `arc`) |
| `TextDirection.isRtl` | `fun isRtl(&this): Bool` | Returns `true` for `TextDirection.Rtl` and `false` for `TextDirection.Ltr` (also available as free function `isRtl(direction)`) |
| `Locale.specificity` | `fun specificity(&this): U8` | Counts present optional subtags (`script`, `region`, `variant`) in range `0..=3` |
| `Locale.parent` | `fun parent(&this): Locale?` | Strips the most specific subtag in order (`variant`, then `region`, then `script`), returning `null` for language-only tags |
| `Locale.fallbackChain` | `fun fallbackChain(&this, defaultLocale: &Locale): Buf<Locale>` | Walks `parent()` up to 3 steps without duplicates and appends `defaultLocale` if not already present |
| `matchLocale` | `fun matchLocale(requested: &Locale, supported: &Buf<Locale>, defaultIndex: U64): U64` | Returns the index of the first tag in `requested.fallbackChain(supported[defaultIndex])` present in `supported`, or `defaultIndex` if none match. Proven contract: `requires defaultIndex < supported.len` and `ensures result < supported.len` |

## CLDR cardinal and ordinal plurals

`runtime/src/plural.clvr` represents CLDR LDML TR35 operands without floating-point arithmetic:

- `PluralCategory` defines six variants: `Zero`, `One`, `Two`, `Few`, `Many`, and `Other`.
- `PluralOperands(integerDigits, fractionDigitCount, fractionDigitCountWithoutTrailingZeros, fractionDigits, fractionDigitsWithoutTrailingZeros, compactDecimalExponent)` maps directly to CLDR operands `i`, `v`, `w`, `f`, `t`, and `c`, with `MAX_DECIMAL_SCALE = 18`.
- Constructors `pluralOperandsU64(value: U64)`, `pluralOperandsI64(value: I64)` (using `uabs` so `I64.MIN` never overflows), and `pluralOperandsDecimal(integerPart: I64, fractionalDigits: U64, scale: U8)` build `PluralOperands` from integer or fixed-point inputs.

Dynamic dispatchers `selectCardinal(language: &String, operands: &PluralOperands)` and `selectOrdinal(language: &String, operands: &PluralOperands)` route through `resolveCardinalRule` and `resolveOrdinalRule`. Generated `.clvr` code calls the resolved rule function directly (such as `cardinalEn`, `cardinalRu`, `cardinalPl`, `cardinalAr`, `ordinalEn`) without string dispatch at runtime.

- **Cardinal rule families (23 `CardinalRuleId` variants).** Covers `en`/`de`/`nl`/`sv`/`fi`/`et`/`gl`/`sw`/`ur`/`ast`/`fy` (`En`), `no`/`nb`/`nn`/`el`/`bg`/`eu`/`af`/`sq`/`ta`/`te`/`ml`/`mr`/`lb` (`OneN`), `pa` (`ZeroOneN`), `hy`/`ff`/`kab` (`Hy`), `da` (`Da`), `fr` (`Fr`), `pt` (`Pt`), `es` (`Es`), `it`/`ca` (`It`), `ru`/`uk` (`Ru`), `be` (`Be`), `pl` (`Pl`), `cs`/`sk` (`Cs`), `ar` (`Ar`), `sl` (`Sl`), `lt` (`Lt`), `lv`/`prg` (`Lv`), `he`/`iw` (`He`), `cy` (`Cy`), `ga` (`Ga`), `ro`/`mo` (`Ro`), `mk` (`Mk`), and `Other` (used by `zh`, `ja`, `ko`, and other invariant-plural languages).
- **Ordinal rule families (13 `OrdinalRuleId` variants).** Covers `en` (`En`), `fr`/`ga`/`hy`/`lo`/`ms`/`mo`/`ro`/`tl`/`vi` (`Fr`), `cy` (`Cy`), `hu` (`Hu`), `it`/`sc` (`It`), `scn` (`Scn`), `sv` (`Sv`), `uk` (`Uk`), `az` (`Az`), `ka` (`Ka`), `sq` (`Sq`), `ca` (`Ca`), and `Other`.

## Unicode Bidi isolation

`runtime/src/bidi.clvr` defines the four Unicode Standard Annex #9 isolate code points and their exact 3-byte UTF-8 encodings:

| Constant | Code point | UTF-8 bytes | Role |
| --- | --- | --- | --- |
| `LRI_CP` | `U+2066` | `0xE2 0x81 0xA6` | Left-to-Right Isolate |
| `RLI_CP` | `U+2067` | `0xE2 0x81 0xA7` | Right-to-Left Isolate |
| `FSI_CP` | `U+2068` | `0xE2 0x81 0xA8` | First Strong Isolate |
| `PDI_CP` | `U+2069` | `0xE2 0x81 0xA9` | Pop Directional Isolate |

When `use_isolating = true` in `clever-i18n.toml`, compound message patterns wrap each interpolated expression in FSI and PDI so embedded LTR names or numbers do not reorder surrounding RTL text.

Available APIs:

- `impl StringBuilder` adds `addFsi()`, `addPdi()`, `addLri()`, `addRli()`, `isolated { ... }`, `isolatedDir(direction) { ... }`, `addIsolated(text)`, `addIsolatedI64(value)`, and `addIsolatedU64(value)`.
- Free functions include `isolate(text)`, `isolateDir(text, direction)`, `appendFsi`, `appendPdi`, `appendLri`, `appendRli`, `appendIsolated`, `appendIsolatedI64`, and `appendIsolatedU64`.

## Fixed-point decimals and date-time values

### `DecimalValue`

```clever
data DecimalValue(
  val negative: Bool,
  val integerPart: U64,
  val fractionalDigits: U64,
  val scale: U8,
)
```

`DecimalValue` stores exact base-10 numbers up to 18 fractional digits (`MAX_DECIMAL_SCALE = 18`) with zero floating-point rounding drift.

- `decimalFromI64(value: I64)` converts signed integers safely, including `I64.MIN`.
- `decimalFromU64(value: U64)` converts unsigned integers.
- `decimalValue(negative, integerPart, fractionalDigits, scale)` clamps `scale` to `18`, masks `fractionalDigits` modulo `10^scale`, preserves the sign of `-0.50` (`negative = true, integerPart = 0, fractionalDigits = 50, scale = 2`), and normalizes zero magnitudes (`integerPart == 0 && fractionalDigits == 0`) to `negative = false`.
- `DecimalValue.toPluralOperands(&this)` converts the decimal directly to CLDR `PluralOperands`.
- `DecimalValue.toPluralOperandsWithOptions(&this, options: &NumberFormatOptions)` applies percent scaling (`* 100` in widening `U128` arithmetic), pads to `minimumFractionDigits`, or rounds half-up to `maximumFractionDigits` before computing CLDR operands. This allows `{ NUMBER($count, minimumFractionDigits: 2) -> ... }` to evaluate plural rules for `"1.00"` (`v = 2`, English `other`) without requiring an `L10nFormatter`.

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

Public clamping helpers bound out-of-range inputs without trapping: `clampMonth` (`1..=12`), `clampDay` (`1..=31`), `clampHour` (`0..=23`), `clampMinute` (`0..=59`), `clampSecond` (`0..=59`), `clampOffsetMinutes` (`-1439..=1439`), and `hourTo12` (`1..=12`).

## Formatter interface and built-in options

L3 formatting uses a pluggable trait so `package i18n` stays small while applications can inject ICU4X, OS `Intl`, or custom locale formatting logic:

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

### Built-in `BasicFormatter`

`basicFormatter()` returns `BasicFormatter(",", ".")`. It implements `L10nFormatter` in pure CleverLang with no external data tables:

- **Numbers.** Handles `Decimal`, `Currency` (symbols `$`, `€`, `£`, `¥` for `USD`, `EUR`, `GBP`, `JPY`, `CNY`, and code prefix for other ISO 4217 codes or `Code`/`Name` display), and `Percent` (`* 100` with trailing `%`), grouping separators, `minimumIntegerDigits`, half-up rounding, and negative-zero suppression.
- **Dates and times.** Outputs ISO dates (`YYYY-MM-DD`) when `dateStyle` is set or no options are specified, supports 12-hour (`AM`/`PM`) and 24-hour clocks, computes Gregorian day-of-week via Sakamoto's algorithm, formats UTC offsets (`Z` or `+HH:MM`/`-HH:MM`), and supports component options (`weekday`, `era`, `year`, `month`, `day`, `hour`, `minute`, `second`, `timeZoneName`).

### `NUMBER(...)` options

All option values are validated at compile time (`E3008`).

| Option | Allowed values | Default | Notes |
| --- | --- | --- | --- |
| `style` | `"decimal"`, `"currency"`, `"percent"` | `"decimal"` | Selecting `"currency"` requires `currency` |
| `useGrouping` | `"true"`, `"false"` | `"true"` | Must be a string literal |
| `minimumIntegerDigits` | Integer literal `1..=21` | `1` | Pads integer digits with leading zeros |
| `minimumFractionDigits` | Integer literal `0..=18` | `0` | Cannot exceed `maximumFractionDigits` |
| `maximumFractionDigits` | Integer literal `0..=18` | Unset (`hasMaximumFractionDigits = false`) | Rounds half-up when input scale is larger |
| `currency` | 3-letter ASCII alphabetic string (ISO 4217) | `""` | Uppercased at compile time; allowed only when `style: "currency"` |
| `currencyDisplay` | `"symbol"`, `"code"`, `"name"` | `"symbol"` | Allowed only when `style: "currency"` |

### `DATETIME(...)` options

All option values are validated at compile time (`E3008`). Combining `dateStyle` or `timeStyle` with any individual component option (`weekday`, `era`, `year`, `month`, `day`, `hour`, `minute`, `second`, `timeZoneName`) fails with `E3008`.

| Option | Allowed values | Default |
| --- | --- | --- |
| `dateStyle` | `"full"`, `"long"`, `"medium"`, `"short"` | `DateTimeStyle.None` |
| `timeStyle` | `"full"`, `"long"`, `"medium"`, `"short"` | `DateTimeStyle.None` |
| `hour12` | `"true"`, `"false"` | Unset (`hasHour12 = false`) |
| `weekday` | `"narrow"`, `"short"`, `"long"` | `TextWidth.None` |
| `era` | `"narrow"`, `"short"`, `"long"` | `TextWidth.None` |
| `year` | `"numeric"`, `"2-digit"` | `NumericStyle.None` |
| `month` | `"numeric"`, `"2-digit"`, `"narrow"`, `"short"`, `"long"` | `MonthStyle.None` |
| `day` | `"numeric"`, `"2-digit"` | `NumericStyle.None` |
| `hour` | `"numeric"`, `"2-digit"` | `NumericStyle.None` |
| `minute` | `"numeric"`, `"2-digit"` | `NumericStyle.None` |
| `second` | `"numeric"`, `"2-digit"` | `NumericStyle.None` |
| `timeZoneName` | `"short"`, `"long"` | `TextWidth.None` |

### Implementing a custom formatter

Implement `L10nFormatter` on your own type to dispatch on the canonical `locale` tag (`"en"`, `"de"`, `"ru"`, `"zh-Hans"`):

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

When a locale inherits a template via `missing_key_policy = "fallback"`, the generated method forwards the active locale's canonical tag to `L10nFormatter`. In `examples/l3_formatting/`, `AppLocale.De.auditReceipt(host, amount, dt)` uses the `en` template while still passing `"de"` as `locale` so `host` formats numbers and dates using German conventions.

## Formally proven invariants

`scripts/verify.sh prove` checks that `runtime/src/*.clvr` contains no `sorry`, `admit`, or `axiom` tokens and runs `clever prove --incremental` on all four core runtime modules:

```bash
./scripts/verify.sh prove
```

| Module | Proven user obligations | Verified invariants |
| --- | --- | --- |
| `runtime/src/locale.clvr` | 20 (19 laws + `matchLocale.ensures.0`) | ASCII case conversion idempotence and preservation of character classes, disjoint 7-bit character classes, RTL/LTR script precedence over language, `specificityBits <= 3`, strict 1-step specificity decrease in `parent()`, termination within 3 steps, `matchLocale` result strictly less than `supported.len` |
| `runtime/src/plural.clvr` | 19 laws | `I64.MIN` safety and sign symmetry of `pluralOperandsI64`, `pluralOperandsU64` and `pluralOperandsDecimal` bounds and scale clamping, CLDR cardinal and ordinal boundary contracts for `en`, `fr`, `ru`, `pl`, `cs`, `ar`, and `other` |
| `runtime/src/bidi.clvr` | 12 laws | Exact 3-byte UTF-8 encodings and validity for LRI, RLI, FSI, and PDI, pairwise distinct code points and byte triples, UTF-8 3-byte encode/decode roundtrip, `isolatedByteLen` monotonicity and `+6`/`+12` byte bounds, single and nested isolate open/close depth balance |
| `runtime/src/format.clvr` | 20 laws | `clampScale` bound (`<= 18`) and idempotence, `effectiveMinFrac <= effectiveMaxFrac <= 18`, `decimalFromU64`/`decimalFromI64`/`decimalValue` invariants (`I64.MIN` safety and zero-sign normalization), `toPluralOperands` consistency, `DateTimeValue` clamping bounds, `hourTo12` range (`1..=12`), Sakamoto `gregorianWeekday` bounds (`0..=6`) and calendar anchor dates |

All runtime helper functions clamp out-of-range fields and use widening or overflow-safe integer operations (`uabs`, `U128`, saturating/checked bounds) so runtime localization calls do not trap on boundary inputs such as `I64.MIN` or out-of-range calendar fields.
