use std::fmt;

use crate::ir::{NumberValue, PluralKind};
use crate::plural::PluralCategory;

/// Stable index into [`crate::validate::ValidatedProject::enums`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EnumTypeId(pub usize);

/// Validated static CleverLang parameter type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParamType {
    /// Passed as `&String` in generated CleverLang methods.
    String,
    /// Passed as `I64` in generated CleverLang methods.
    I64,
    /// Passed as `U64` in generated CleverLang methods.
    U64,
    /// Passed as `&DecimalValue` in generated CleverLang methods.
    Decimal,
    /// Passed as `&DateTimeValue` in generated CleverLang methods.
    DateTime,
    /// Strongly typed generated `@derive(Eq, Show) enum <Name>: U16`, passed by value.
    Enum(EnumTypeId),
}

impl ParamType {
    pub fn clever_param_type(self, enums: &[EnumDef]) -> &str {
        match self {
            Self::String => "&String",
            Self::I64 => "I64",
            Self::U64 => "U64",
            Self::Decimal => "&DecimalValue",
            Self::DateTime => "&DateTimeValue",
            Self::Enum(id) => &enums[id.0].name,
        }
    }
}

impl fmt::Display for ParamType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String => formatter.write_str("String"),
            Self::I64 => formatter.write_str("I64"),
            Self::U64 => formatter.write_str("U64"),
            Self::Decimal => formatter.write_str("Decimal"),
            Self::DateTime => formatter.write_str("DateTime"),
            Self::Enum(id) => write!(formatter, "Enum(#{})", id.0),
        }
    }
}

/// Validated `style` option for Fluent `NUMBER(...)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum NumberStyle {
    #[default]
    Decimal,
    Currency,
    Percent,
}

/// Validated `currencyDisplay` option for Fluent `NUMBER(..., style: "currency")`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum CurrencyDisplay {
    #[default]
    Symbol,
    Code,
    Name,
}

/// Validated formatting options for Fluent `NUMBER(...)`, aligned with `i18n.NumberFormatOptions`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ValidatedNumberOptions {
    pub style: NumberStyle,
    pub use_grouping: bool,
    pub minimum_integer_digits: u8,
    pub minimum_fraction_digits: u8,
    pub maximum_fraction_digits: Option<u8>,
    pub currency: Option<String>,
    pub currency_display: CurrencyDisplay,
}

impl Default for ValidatedNumberOptions {
    fn default() -> Self {
        Self {
            style: NumberStyle::Decimal,
            use_grouping: true,
            minimum_integer_digits: 1,
            minimum_fraction_digits: 0,
            maximum_fraction_digits: None,
            currency: None,
            currency_display: CurrencyDisplay::Symbol,
        }
    }
}

/// Validated `dateStyle` / `timeStyle` option for Fluent `DATETIME(...)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum DateTimeStyle {
    #[default]
    None,
    Full,
    Long,
    Medium,
    Short,
}

/// Validated text width option (`weekday`, `era`, `timeZoneName`) for Fluent `DATETIME(...)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum TextWidth {
    #[default]
    None,
    Narrow,
    Short,
    Long,
}

/// Validated numeric style option (`year`, `day`, `hour`, `minute`, `second`) for Fluent `DATETIME(...)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum NumericStyle {
    #[default]
    None,
    Numeric,
    TwoDigit,
}

/// Validated `month` option for Fluent `DATETIME(...)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum MonthStyle {
    #[default]
    None,
    Numeric,
    TwoDigit,
    Narrow,
    Short,
    Long,
}

/// Validated formatting options for Fluent `DATETIME(...)`, aligned with `i18n.DateTimeFormatOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ValidatedDateTimeOptions {
    pub date_style: DateTimeStyle,
    pub time_style: DateTimeStyle,
    pub hour12: Option<bool>,
    pub weekday: TextWidth,
    pub era: TextWidth,
    pub year: NumericStyle,
    pub month: MonthStyle,
    pub day: NumericStyle,
    pub hour: NumericStyle,
    pub minute: NumericStyle,
    pub second: NumericStyle,
    pub time_zone_name: TextWidth,
}

/// A single variant of a generated CleverLang enum for discrete select parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumVariantDef {
    pub ftl_key: String,
    pub clever_name: String,
}

/// Generated `@derive(Eq, Show) enum <Name>: U16` for a discrete select parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDef {
    pub id: EnumTypeId,
    pub name: String,
    pub source_entry: String,
    pub source_parameter: String,
    pub variants: Vec<EnumVariantDef>,
}

/// A validated parameter of a generated CleverLang message or attribute method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamDef {
    pub name: String,
    pub clever_name: String,
    pub parameter_type: ParamType,
}

/// Exact numeric branch key for a plural select expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExactPluralNumber {
    I64(i64),
    U64(u64),
    Decimal {
        negative: bool,
        integer_part: u64,
        fractional_digits: u64,
        scale: u8,
    },
}

/// Validated argument to a `NUMBER(...)` formatting call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedNumberArg {
    Param(String),
    Literal(NumberValue),
}

/// Fully validated, term-inlined, text-coalesced, statically typed pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedPattern {
    StaticText(String),
    Compound(Vec<ValidatedElement>),
}

/// Element inside a [`ValidatedPattern::Compound`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedElement {
    Text(String),
    VarRef {
        parameter_index: usize,
        name: String,
        clever_name: String,
        parameter_type: ParamType,
    },
    Select(ValidatedSelect),
    FormatNumber {
        argument: ValidatedNumberArg,
        options: ValidatedNumberOptions,
    },
    FormatDateTime {
        parameter: String,
        options: ValidatedDateTimeOptions,
    },
    MessageCall {
        target_key: String,
        helper_name: String,
        isolate: bool,
    },
}

/// Statically typed select expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedSelect {
    Plural(ValidatedPluralSelect),
    Enum(ValidatedEnumSelect),
    EnumTag(ValidatedEnumTagSelect),
    StringMatch(ValidatedStringSelect),
}

/// Statically typed CLDR plural select expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedPluralSelect {
    pub parameter_index: usize,
    pub parameter_name: String,
    pub parameter_clever_name: String,
    pub parameter_type: ParamType,
    pub kind: PluralKind,
    pub rule_function: String,
    pub number_options: Option<ValidatedNumberOptions>,
    pub exact_branches: Vec<(ExactPluralNumber, ValidatedPattern)>,
    pub category_branches: Vec<(PluralCategory, ValidatedPattern)>,
    pub default_branch: ValidatedPattern,
}

/// A single non-default branch of a [`ValidatedEnumSelect`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedEnumBranch {
    pub variant_index: usize,
    pub ftl_key: String,
    pub clever_variant_name: String,
    pub pattern: ValidatedPattern,
}

/// Statically typed discrete enum select expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedEnumSelect {
    pub parameter_index: usize,
    pub parameter_name: String,
    pub parameter_clever_name: String,
    pub enum_id: EnumTypeId,
    pub branches: Vec<ValidatedEnumBranch>,
    pub default_variant_index: usize,
    pub default_branch: ValidatedPattern,
}

/// Statically typed canonical `U16` enum-tag select expression (used in shared helpers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedEnumTagSelect {
    pub parameter_index: usize,
    pub parameter_name: String,
    pub parameter_clever_name: String,
    pub branches: Vec<(u16, ValidatedPattern)>,
    pub default_branch: ValidatedPattern,
}

/// Statically typed string-equality select expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedStringSelect {
    pub parameter_index: usize,
    pub parameter_name: String,
    pub parameter_clever_name: String,
    pub branches: Vec<(String, ValidatedPattern)>,
    pub default_branch: ValidatedPattern,
}
