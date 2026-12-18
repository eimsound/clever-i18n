use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::diagnostics::SourceSpan;

/// Explicit parameter type declared via `# @param <name>: <Type>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ParamTypeAnnotation {
    String,
    I64,
    U64,
    Decimal,
    DateTime,
    Enum(Vec<String>),
}

/// Explicit CLDR plural rule kind declared via `# @plural`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluralKind {
    Cardinal,
    Ordinal,
}

/// Metadata directives extracted from a message's attached Fluent comments.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MessageAnnotations {
    /// Parameter type annotations (`# @param <name>: <Type>`).
    pub parameters: BTreeMap<String, (ParamTypeAnnotation, SourceSpan)>,
    /// Per-variable plural kind annotations (`# @plural <var>: cardinal|ordinal`).
    pub plural_kinds: BTreeMap<String, (PluralKind, SourceSpan)>,
    /// Message-wide default plural kind annotation (`# @plural cardinal|ordinal`)
    /// for single-selector messages.
    pub default_plural_kind: Option<(PluralKind, SourceSpan)>,
}

impl MessageAnnotations {
    /// Resolves the annotated [`PluralKind`] for a selector variable, preferring an explicit
    /// per-variable `# @plural <var>: ...` directive and falling back to an unscoped
    /// `# @plural ...` directive.
    pub fn plural_kind_for(&self, variable_name: &str) -> Option<(PluralKind, SourceSpan)> {
        self.plural_kinds
            .get(variable_name)
            .copied()
            .or(self.default_plural_kind)
    }
}

/// Exact integer/fixed-point numeric representation (no floating point).
///
/// For `Decimal`, `negative` preserves the explicit sign bit (so `-0.50` and `0.50`
/// remain distinct under `PartialEq`/`Eq`/`Hash`), `integer_part` holds the unsigned
/// magnitude of the integer part, `fractional_digits` holds the fractional digits as an
/// integer, and `scale` is the number of visible fractional digits (`1..=18`, matching `i18n.MAX_DECIMAL_SCALE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumberValue {
    Int(i64),
    Decimal {
        negative: bool,
        integer_part: u64,
        fractional_digits: u64,
        scale: u8,
    },
}

/// Lowered IR for a single `.ftl` resource file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawResource {
    pub file: Option<PathBuf>,
    pub messages: Vec<RawMessage>,
    pub terms: Vec<RawTerm>,
}

/// Lowered IR for a Fluent message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMessage {
    pub id: String,
    pub span: SourceSpan,
    pub value: Option<RawPattern>,
    pub attributes: Vec<RawAttribute>,
    pub annotations: MessageAnnotations,
}

/// Lowered IR for a message or term attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAttribute {
    pub id: String,
    pub span: SourceSpan,
    pub value: RawPattern,
}

/// Lowered IR for a Fluent term (`-term-id`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawTerm {
    pub id: String,
    pub span: SourceSpan,
    pub value: RawPattern,
    pub attributes: Vec<RawAttribute>,
}

/// Lowered IR for a Fluent pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawPattern {
    pub elements: Vec<RawPatternElement>,
    pub span: SourceSpan,
}

/// Element inside a [`RawPattern`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawPatternElement {
    Text(String, SourceSpan),
    Placeable(RawExpr, SourceSpan),
}

impl RawPatternElement {
    /// Returns the source span of this pattern element.
    pub fn span(&self) -> SourceSpan {
        match self {
            Self::Text(_, span) | Self::Placeable(_, span) => *span,
        }
    }
}

/// Constant literal value passed as a named term call argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawLiteral {
    String(String, SourceSpan),
    Number {
        raw: String,
        value: NumberValue,
        span: SourceSpan,
    },
}

impl RawLiteral {
    /// Returns the source span of this literal.
    pub fn span(&self) -> SourceSpan {
        match self {
            Self::String(_, span) | Self::Number { span, .. } => *span,
        }
    }
}

/// Named constant argument in a parameterized term or built-in function call
/// (e.g. `case: "accusative"` or `minimumFractionDigits: 2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawNamedArg {
    pub name: String,
    pub value: RawLiteral,
    pub span: SourceSpan,
}

/// Built-in Fluent L3 formatting functions supported by `clever-i18n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BuiltinFunction {
    Number,
    DateTime,
}

impl BuiltinFunction {
    /// Returns the canonical uppercase Fluent function name (`"NUMBER"` or `"DATETIME"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Number => "NUMBER",
            Self::DateTime => "DATETIME",
        }
    }
}

/// Positional argument passed to a built-in Fluent function (`NUMBER(...)` or `DATETIME(...)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawFunctionArg {
    VarRef {
        name: String,
        span: SourceSpan,
    },
    NumberLiteral {
        raw: String,
        value: NumberValue,
        span: SourceSpan,
    },
}

impl RawFunctionArg {
    /// Returns the source span of this positional function argument.
    pub fn span(&self) -> SourceSpan {
        match self {
            Self::VarRef { span, .. } | Self::NumberLiteral { span, .. } => *span,
        }
    }
}

/// Lowered IR for a placeable expression (L1 + L2 + L3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawExpr {
    StringLiteral(String, SourceSpan),
    NumberLiteral {
        raw: String,
        value: NumberValue,
        span: SourceSpan,
    },
    VarRef {
        name: String,
        span: SourceSpan,
    },
    TermRef {
        name: String,
        attribute: Option<String>,
        arguments: Vec<RawNamedArg>,
        span: SourceSpan,
    },
    MessageRef {
        name: String,
        attribute: Option<String>,
        span: SourceSpan,
    },
    FunctionCall {
        function: BuiltinFunction,
        argument: Box<RawFunctionArg>,
        options: Vec<RawNamedArg>,
        span: SourceSpan,
    },
    Select {
        selector: Box<RawSelectSelector>,
        variants: Vec<RawVariant>,
        span: SourceSpan,
    },
}

impl RawExpr {
    /// Returns the source span of this expression.
    pub fn span(&self) -> SourceSpan {
        match self {
            Self::StringLiteral(_, span)
            | Self::NumberLiteral { span, .. }
            | Self::VarRef { span, .. }
            | Self::TermRef { span, .. }
            | Self::MessageRef { span, .. }
            | Self::FunctionCall { span, .. }
            | Self::Select { span, .. } => *span,
        }
    }
}

/// Selector expression of a [`RawExpr::Select`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawSelectSelector {
    VarRef {
        name: String,
        span: SourceSpan,
    },
    StringLiteral(String, SourceSpan),
    NumberLiteral {
        raw: String,
        value: NumberValue,
        span: SourceSpan,
    },
    TermAttr {
        name: String,
        attribute: String,
        arguments: Vec<RawNamedArg>,
        span: SourceSpan,
    },
    NumberCall {
        argument: RawFunctionArg,
        options: Vec<RawNamedArg>,
        span: SourceSpan,
    },
}

impl RawSelectSelector {
    /// Returns the source span of this selector.
    pub fn span(&self) -> SourceSpan {
        match self {
            Self::VarRef { span, .. }
            | Self::StringLiteral(_, span)
            | Self::NumberLiteral { span, .. }
            | Self::TermAttr { span, .. }
            | Self::NumberCall { span, .. } => *span,
        }
    }
}

/// Variant key inside a [`RawExpr::Select`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawVariantKey {
    Identifier(String),
    Number { raw: String, value: NumberValue },
}

/// Single branch of a [`RawExpr::Select`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawVariant {
    pub key: RawVariantKey,
    pub value: RawPattern,
    pub is_default: bool,
    pub span: SourceSpan,
}
