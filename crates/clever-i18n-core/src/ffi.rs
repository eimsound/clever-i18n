//! Thin Rust <-> Clever C ABI bridge for `i18n.compiler`.
//!
//! All Clever exported functions follow the uniform `(inp: &Bytes): Bytes` length-prefixed
//! little-endian binary wire protocol under `--trap=return`.

use std::collections::BTreeMap;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use crate::config::{LoadedProject, MissingKeyPolicy, SourceFile};
use crate::diagnostics::{DiagCode, Diagnostic, Diagnostics, Severity, SourceSpan};
use crate::fluent_bridge;
use crate::ir::{
    BuiltinFunction, MessageAnnotations, NumberValue, ParamTypeAnnotation, PluralKind,
    RawAttribute, RawExpr, RawFunctionArg, RawLiteral, RawMessage, RawNamedArg, RawPattern,
    RawPatternElement, RawResource, RawSelectSelector, RawTerm, RawVariant, RawVariantKey,
};
use crate::locale::{LocaleGraph, LocaleTag, TextDirection};
use crate::plural::PluralCategory;
use crate::types::{
    CurrencyDisplay, DateTimeStyle, EnumDef, EnumTypeId, EnumVariantDef, ExactPluralNumber,
    MonthStyle, NumberStyle, NumericStyle, ParamDef, ParamType, TextWidth,
    ValidatedDateTimeOptions, ValidatedElement, ValidatedEnumBranch, ValidatedEnumSelect,
    ValidatedEnumTagSelect, ValidatedNumberArg, ValidatedNumberOptions, ValidatedPattern,
    ValidatedPluralSelect, ValidatedSelect, ValidatedStringSelect,
};
use crate::validate::{
    ProjectSummary, ValidatedEntry, ValidatedEntryImpl, ValidatedLocale, ValidatedProject,
};

#[allow(clippy::all, dead_code)]
pub(crate) mod raw {
    include!(concat!(env!("OUT_DIR"), "/i18n_compiler_bindings.rs"));
}

/// Must match `WIRE_PROTOCOL_VERSION` in `compiler/src/wire.clvr`.
const WIRE_PROTOCOL_VERSION: u8 = 2;

/// Wire tags shared with `compiler/src/api.clvr` and `compiler/src/project.clvr`
/// (verified by `wire_protocol_ssot_parity_with_clever_sources`).
mod wire_tags {
    pub(super) const MISSING_KEY_POLICY_ERROR: u8 = 0;
    pub(super) const MISSING_KEY_POLICY_FALLBACK: u8 = 1;

    pub(super) const INIT_STARTER_OK: u8 = 0;
    pub(super) const INIT_STARTER_INVALID_LOCALE: u8 = 1;
    pub(super) const INIT_STARTER_INVALID_PACKAGE: u8 = 2;

    pub(super) const NUMBER_VALUE_INT: u8 = 0;
    pub(super) const NUMBER_VALUE_DECIMAL: u8 = 1;

    pub(super) const RAW_LITERAL_STR: u8 = 0;
    pub(super) const RAW_LITERAL_NUM: u8 = 1;

    pub(super) const RAW_FUNC_ARG_VAR_REF: u8 = 0;
    pub(super) const RAW_FUNC_ARG_NUMBER_LITERAL: u8 = 1;

    pub(super) const RAW_VARIANT_KEY_IDENTIFIER: u8 = 0;
    pub(super) const RAW_VARIANT_KEY_NUMBER: u8 = 1;

    pub(super) const RAW_SELECTOR_VAR_REF: u8 = 0;
    pub(super) const RAW_SELECTOR_STRING_LITERAL: u8 = 1;
    pub(super) const RAW_SELECTOR_NUMBER_LITERAL: u8 = 2;
    pub(super) const RAW_SELECTOR_TERM_ATTR: u8 = 3;
    pub(super) const RAW_SELECTOR_NUMBER_CALL: u8 = 4;

    pub(super) const RAW_EXPR_STRING_LITERAL: u8 = 0;
    pub(super) const RAW_EXPR_NUMBER_LITERAL: u8 = 1;
    pub(super) const RAW_EXPR_VAR_REF: u8 = 2;
    pub(super) const RAW_EXPR_TERM_REF: u8 = 3;
    pub(super) const RAW_EXPR_MESSAGE_REF: u8 = 4;
    pub(super) const RAW_EXPR_FUNCTION_CALL: u8 = 5;
    pub(super) const RAW_EXPR_SELECT: u8 = 6;

    pub(super) const RAW_PATTERN_ELEM_TEXT: u8 = 0;
    pub(super) const RAW_PATTERN_ELEM_PLACEABLE: u8 = 1;

    pub(super) const PARAM_TYPE_ANN_STRING: u8 = 0;
    pub(super) const PARAM_TYPE_ANN_I64: u8 = 1;
    pub(super) const PARAM_TYPE_ANN_U64: u8 = 2;
    pub(super) const PARAM_TYPE_ANN_DECIMAL: u8 = 3;
    pub(super) const PARAM_TYPE_ANN_DATETIME: u8 = 4;
    pub(super) const PARAM_TYPE_ANN_ENUM: u8 = 5;

    pub(super) const PARAM_TYPE_STRING: u8 = 0;
    pub(super) const PARAM_TYPE_I64: u8 = 1;
    pub(super) const PARAM_TYPE_U64: u8 = 2;
    pub(super) const PARAM_TYPE_DECIMAL: u8 = 3;
    pub(super) const PARAM_TYPE_DATETIME: u8 = 4;
    pub(super) const PARAM_TYPE_ENUM: u8 = 5;

    pub(super) const EXACT_PLURAL_I64: u8 = 0;
    pub(super) const EXACT_PLURAL_U64: u8 = 1;
    pub(super) const EXACT_PLURAL_DECIMAL: u8 = 2;

    pub(super) const VALIDATED_SELECT_PLURAL: u8 = 0;
    pub(super) const VALIDATED_SELECT_ENUM: u8 = 1;
    pub(super) const VALIDATED_SELECT_STRING_MATCH: u8 = 2;
    pub(super) const VALIDATED_SELECT_ENUM_TAG: u8 = 3;

    pub(super) const VALIDATED_ELEM_TEXT: u8 = 0;
    pub(super) const VALIDATED_ELEM_VAR_REF: u8 = 1;
    pub(super) const VALIDATED_ELEM_SELECT: u8 = 2;
    pub(super) const VALIDATED_ELEM_FORMAT_NUMBER: u8 = 3;
    pub(super) const VALIDATED_ELEM_FORMAT_DATETIME: u8 = 4;
    pub(super) const VALIDATED_ELEM_MESSAGE_CALL: u8 = 5;

    pub(super) const VALIDATED_NUM_ARG_PARAM: u8 = 0;
    pub(super) const VALIDATED_NUM_ARG_LITERAL: u8 = 1;

    pub(super) const VALIDATED_PATTERN_STATIC: u8 = 0;
    pub(super) const VALIDATED_PATTERN_COMPOUND: u8 = 1;
}

static CLEVER_LOCK: Mutex<()> = Mutex::new(());

type CleverWireFn = unsafe extern "C" fn(*const u8, u64, *mut *mut raw::ClvBlock) -> u32;

/// Result block of a Clever export, read in place and released on drop.
///
/// Holds `CLEVER_LOCK` for as long as the block lives: a trap in another call runs `clv_reset`,
/// which frees every live block. Drop it before calling into Clever again.
struct CleverBytes {
    block: *mut raw::ClvBlock,
    _guard: MutexGuard<'static, ()>,
}

impl Deref for CleverBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        unsafe {
            let length = usize::try_from(raw::clv_bytes_len(self.block))
                .expect("Clever wire output length overflow");
            if length == 0 {
                return &[];
            }
            let data = raw::clv_bytes_data(self.block);
            assert!(
                !data.is_null(),
                "Clever wire output data pointer is null for non-empty length {length}"
            );
            std::slice::from_raw_parts(data, length)
        }
    }
}

impl Drop for CleverBytes {
    fn drop(&mut self) {
        unsafe { raw::clv_drop(self.block) };
    }
}

/// Invokes a Clever `(inp: &Bytes): Bytes` exported function.
fn call_clever(function: CleverWireFn, input: &[u8]) -> CleverBytes {
    let guard = CLEVER_LOCK
        .lock()
        .unwrap_or_else(|poison_error| poison_error.into_inner());
    let input_length = u64::try_from(input.len()).expect("wire input length fits u64");
    let mut block = std::ptr::null_mut();
    let status = unsafe { function(input.as_ptr(), input_length, &mut block) };
    if status != 0 {
        unsafe { raw::clv_reset() };
        panic!("Clever compiler trapped with status {status}");
    }
    assert!(
        !block.is_null(),
        "Clever compiler returned status 0 with a null output block"
    );
    CleverBytes {
        block,
        _guard: guard,
    }
}

struct WireReader<'a> {
    buffer: &'a [u8],
    position: usize,
}

impl<'a> WireReader<'a> {
    fn new_checked(buffer: &'a [u8]) -> Self {
        let mut reader = Self {
            buffer,
            position: 0,
        };
        let version = reader.read_u8();
        assert_eq!(
            version, WIRE_PROTOCOL_VERSION,
            "Clever wire protocol version mismatch: expected {WIRE_PROTOCOL_VERSION}, got {version}"
        );
        reader
    }

    fn expect_end(&self) {
        assert_eq!(
            self.position,
            self.buffer.len(),
            "Clever wire payload has {} trailing unread byte(s)",
            self.buffer.len().saturating_sub(self.position)
        );
    }

    fn read_u8(&mut self) -> u8 {
        let byte = self.buffer[self.position];
        self.position += 1;
        byte
    }

    fn read_u16(&mut self) -> u16 {
        let bytes: [u8; 2] = self.buffer[self.position..self.position + 2]
            .try_into()
            .expect("wire u16 truncated");
        self.position += 2;
        u16::from_le_bytes(bytes)
    }

    fn read_bool(&mut self) -> bool {
        match self.read_u8() {
            0 => false,
            1 => true,
            other => panic!("invalid wire bool byte {other}"),
        }
    }

    fn read_u32(&mut self) -> u32 {
        let bytes: [u8; 4] = self.buffer[self.position..self.position + 4]
            .try_into()
            .expect("wire u32 truncated");
        self.position += 4;
        u32::from_le_bytes(bytes)
    }

    fn read_u32_as_usize(&mut self) -> usize {
        usize::try_from(self.read_u32()).expect("wire u32 length fits usize")
    }

    fn read_u64(&mut self) -> u64 {
        let bytes: [u8; 8] = self.buffer[self.position..self.position + 8]
            .try_into()
            .expect("wire u64 truncated");
        self.position += 8;
        u64::from_le_bytes(bytes)
    }

    fn read_u64_as_usize(&mut self) -> usize {
        usize::try_from(self.read_u64()).expect("wire u64 length fits usize")
    }

    fn read_i64(&mut self) -> i64 {
        let bytes: [u8; 8] = self.buffer[self.position..self.position + 8]
            .try_into()
            .expect("wire i64 truncated");
        self.position += 8;
        i64::from_le_bytes(bytes)
    }

    fn read_str_ref(&mut self) -> &'a str {
        let length = self.read_u32_as_usize();
        let slice = &self.buffer[self.position..self.position + length];
        self.position += length;
        std::str::from_utf8(slice).expect("Clever wire string must be valid UTF-8")
    }

    fn read_str(&mut self) -> String {
        self.read_str_ref().to_owned()
    }

    /// Reads `CodeSections { head, methods, helpers }` and concatenates them in source order.
    fn read_code(&mut self) -> String {
        let head = self.read_str_ref();
        let methods = self.read_str_ref();
        let helpers = self.read_str_ref();
        [head, methods, helpers].concat()
    }

    fn read_opt_str(&mut self) -> Option<String> {
        if self.read_bool() {
            Some(self.read_str())
        } else {
            None
        }
    }

    fn read_str_list(&mut self) -> Vec<String> {
        let count = self.read_u32_as_usize();
        let mut output = Vec::with_capacity(count);
        for _ in 0..count {
            output.push(self.read_str());
        }
        output
    }

    fn read_span(&mut self) -> SourceSpan {
        SourceSpan {
            start: self.read_u64_as_usize(),
            end: self.read_u64_as_usize(),
            line: self.read_u64_as_usize(),
            column: self.read_u64_as_usize(),
        }
    }

    fn read_diag_code(&mut self) -> DiagCode {
        match self.read_u8() {
            0 => DiagCode::E1001,
            1 => DiagCode::E1002,
            2 => DiagCode::E1003,
            3 => DiagCode::E1004,
            4 => DiagCode::E1005,
            5 => DiagCode::E2001,
            6 => DiagCode::E2101,
            7 => DiagCode::E2102,
            8 => DiagCode::E2103,
            9 => DiagCode::E2104,
            10 => DiagCode::E2105,
            11 => DiagCode::E2201,
            12 => DiagCode::E3001,
            13 => DiagCode::E3002,
            14 => DiagCode::E3003,
            15 => DiagCode::E3004,
            16 => DiagCode::E3005,
            17 => DiagCode::E3006,
            18 => DiagCode::E3007,
            19 => DiagCode::E3008,
            20 => DiagCode::E4001,
            21 => DiagCode::E4002,
            22 => DiagCode::E4003,
            23 => DiagCode::E4004,
            24 => DiagCode::E4005,
            25 => DiagCode::E5001,
            26 => DiagCode::E5002,
            other => panic!("unknown wire DiagCode tag {other}"),
        }
    }

    fn read_diagnostics(&mut self) -> Diagnostics {
        let count = self.read_u32_as_usize();
        let mut diagnostics = Diagnostics::new();
        for _ in 0..count {
            let code = self.read_diag_code();
            let severity = match self.read_u8() {
                0 => Severity::Error,
                1 => Severity::Warning,
                other => panic!("unknown wire Severity tag {other}"),
            };
            let file = self.read_opt_str().map(PathBuf::from);
            let span = if self.read_bool() {
                Some(self.read_span())
            } else {
                None
            };
            let message = self.read_str();
            let help = self.read_opt_str();
            diagnostics.push(Diagnostic {
                code,
                severity,
                file,
                span,
                message,
                help,
            });
        }
        diagnostics
    }

    fn read_text_direction(&mut self) -> TextDirection {
        match self.read_u8() {
            0 => TextDirection::Ltr,
            1 => TextDirection::Rtl,
            other => panic!("unknown wire TextDirection tag {other}"),
        }
    }

    fn read_plural_kind(&mut self) -> PluralKind {
        match self.read_u8() {
            0 => PluralKind::Cardinal,
            1 => PluralKind::Ordinal,
            other => panic!("unknown wire PluralKind tag {other}"),
        }
    }

    fn read_plural_category(&mut self) -> PluralCategory {
        match self.read_u8() {
            0 => PluralCategory::Zero,
            1 => PluralCategory::One,
            2 => PluralCategory::Two,
            3 => PluralCategory::Few,
            4 => PluralCategory::Many,
            5 => PluralCategory::Other,
            other => panic!("unknown wire PluralCategory tag {other}"),
        }
    }

    fn read_number_value(&mut self) -> NumberValue {
        match self.read_u8() {
            wire_tags::NUMBER_VALUE_INT => NumberValue::Int(self.read_i64()),
            wire_tags::NUMBER_VALUE_DECIMAL => NumberValue::Decimal {
                negative: self.read_bool(),
                integer_part: self.read_u64(),
                fractional_digits: self.read_u64(),
                scale: self.read_u8(),
            },
            other => panic!("unknown wire NumberValue tag {other}"),
        }
    }

    fn read_raw_literal(&mut self) -> RawLiteral {
        match self.read_u8() {
            wire_tags::RAW_LITERAL_STR => {
                let text = self.read_str();
                let span = self.read_span();
                RawLiteral::String(text, span)
            }
            wire_tags::RAW_LITERAL_NUM => {
                let raw = self.read_str();
                let value = self.read_number_value();
                let span = self.read_span();
                RawLiteral::Number { raw, value, span }
            }
            other => panic!("unknown wire RawLiteral tag {other}"),
        }
    }

    fn read_raw_named_args(&mut self) -> Vec<RawNamedArg> {
        let count = self.read_u32_as_usize();
        let mut output = Vec::with_capacity(count);
        for _ in 0..count {
            let name = self.read_str();
            let value = self.read_raw_literal();
            let span = self.read_span();
            output.push(RawNamedArg { name, value, span });
        }
        output
    }

    fn read_raw_func_arg(&mut self) -> RawFunctionArg {
        match self.read_u8() {
            wire_tags::RAW_FUNC_ARG_VAR_REF => RawFunctionArg::VarRef {
                name: self.read_str(),
                span: self.read_span(),
            },
            wire_tags::RAW_FUNC_ARG_NUMBER_LITERAL => RawFunctionArg::NumberLiteral {
                raw: self.read_str(),
                value: self.read_number_value(),
                span: self.read_span(),
            },
            other => panic!("unknown wire RawFunctionArg tag {other}"),
        }
    }

    fn read_raw_variant_key(&mut self) -> RawVariantKey {
        match self.read_u8() {
            wire_tags::RAW_VARIANT_KEY_IDENTIFIER => RawVariantKey::Identifier(self.read_str()),
            wire_tags::RAW_VARIANT_KEY_NUMBER => RawVariantKey::Number {
                raw: self.read_str(),
                value: self.read_number_value(),
            },
            other => panic!("unknown wire RawVariantKey tag {other}"),
        }
    }

    fn read_raw_select_selector(&mut self) -> RawSelectSelector {
        match self.read_u8() {
            wire_tags::RAW_SELECTOR_VAR_REF => RawSelectSelector::VarRef {
                name: self.read_str(),
                span: self.read_span(),
            },
            wire_tags::RAW_SELECTOR_STRING_LITERAL => {
                RawSelectSelector::StringLiteral(self.read_str(), self.read_span())
            }
            wire_tags::RAW_SELECTOR_NUMBER_LITERAL => RawSelectSelector::NumberLiteral {
                raw: self.read_str(),
                value: self.read_number_value(),
                span: self.read_span(),
            },
            wire_tags::RAW_SELECTOR_TERM_ATTR => RawSelectSelector::TermAttr {
                name: self.read_str(),
                attribute: self.read_str(),
                arguments: self.read_raw_named_args(),
                span: self.read_span(),
            },
            wire_tags::RAW_SELECTOR_NUMBER_CALL => RawSelectSelector::NumberCall {
                argument: self.read_raw_func_arg(),
                options: self.read_raw_named_args(),
                span: self.read_span(),
            },
            other => panic!("unknown wire RawSelectSelector tag {other}"),
        }
    }

    fn read_raw_expr(&mut self) -> RawExpr {
        match self.read_u8() {
            wire_tags::RAW_EXPR_STRING_LITERAL => {
                RawExpr::StringLiteral(self.read_str(), self.read_span())
            }
            wire_tags::RAW_EXPR_NUMBER_LITERAL => RawExpr::NumberLiteral {
                raw: self.read_str(),
                value: self.read_number_value(),
                span: self.read_span(),
            },
            wire_tags::RAW_EXPR_VAR_REF => RawExpr::VarRef {
                name: self.read_str(),
                span: self.read_span(),
            },
            wire_tags::RAW_EXPR_TERM_REF => RawExpr::TermRef {
                name: self.read_str(),
                attribute: self.read_opt_str(),
                arguments: self.read_raw_named_args(),
                span: self.read_span(),
            },
            wire_tags::RAW_EXPR_MESSAGE_REF => RawExpr::MessageRef {
                name: self.read_str(),
                attribute: self.read_opt_str(),
                span: self.read_span(),
            },
            wire_tags::RAW_EXPR_FUNCTION_CALL => {
                let function = match self.read_u8() {
                    0 => BuiltinFunction::Number,
                    1 => BuiltinFunction::DateTime,
                    other => panic!("unknown wire BuiltinFunction tag {other}"),
                };
                let argument = Box::new(self.read_raw_func_arg());
                let options = self.read_raw_named_args();
                let span = self.read_span();
                RawExpr::FunctionCall {
                    function,
                    argument,
                    options,
                    span,
                }
            }
            wire_tags::RAW_EXPR_SELECT => {
                let selector = Box::new(self.read_raw_select_selector());
                let variant_count = self.read_u32_as_usize();
                let mut variants = Vec::with_capacity(variant_count);
                for _ in 0..variant_count {
                    let key = self.read_raw_variant_key();
                    let value = self.read_raw_pattern();
                    let is_default = self.read_bool();
                    let span = self.read_span();
                    variants.push(RawVariant {
                        key,
                        value,
                        is_default,
                        span,
                    });
                }
                let span = self.read_span();
                RawExpr::Select {
                    selector,
                    variants,
                    span,
                }
            }
            other => panic!("unknown wire RawExpr tag {other}"),
        }
    }

    fn read_raw_pattern(&mut self) -> RawPattern {
        let count = self.read_u32_as_usize();
        let mut elements = Vec::with_capacity(count);
        for _ in 0..count {
            match self.read_u8() {
                wire_tags::RAW_PATTERN_ELEM_TEXT => {
                    let text = self.read_str();
                    let span = self.read_span();
                    elements.push(RawPatternElement::Text(text, span));
                }
                wire_tags::RAW_PATTERN_ELEM_PLACEABLE => {
                    let expression = self.read_raw_expr();
                    let span = self.read_span();
                    elements.push(RawPatternElement::Placeable(expression, span));
                }
                other => panic!("unknown wire RawPatternElement tag {other}"),
            }
        }
        let span = self.read_span();
        RawPattern { elements, span }
    }

    fn read_message_annotations(&mut self) -> MessageAnnotations {
        let parameter_count = self.read_u32_as_usize();
        let mut parameters = BTreeMap::new();
        for _ in 0..parameter_count {
            let name = self.read_str();
            let annotation_type = match self.read_u8() {
                wire_tags::PARAM_TYPE_ANN_STRING => ParamTypeAnnotation::String,
                wire_tags::PARAM_TYPE_ANN_I64 => ParamTypeAnnotation::I64,
                wire_tags::PARAM_TYPE_ANN_U64 => ParamTypeAnnotation::U64,
                wire_tags::PARAM_TYPE_ANN_DECIMAL => ParamTypeAnnotation::Decimal,
                wire_tags::PARAM_TYPE_ANN_DATETIME => ParamTypeAnnotation::DateTime,
                wire_tags::PARAM_TYPE_ANN_ENUM => ParamTypeAnnotation::Enum(self.read_str_list()),
                other => panic!("unknown wire ParamTypeAnnotation tag {other}"),
            };
            let span = self.read_span();
            parameters.insert(name, (annotation_type, span));
        }

        let plural_kind_count = self.read_u32_as_usize();
        let mut plural_kinds = BTreeMap::new();
        for _ in 0..plural_kind_count {
            let name = self.read_str();
            let kind = self.read_plural_kind();
            let span = self.read_span();
            plural_kinds.insert(name, (kind, span));
        }

        let default_plural_kind = if self.read_bool() {
            let kind = self.read_plural_kind();
            let span = self.read_span();
            Some((kind, span))
        } else {
            None
        };

        MessageAnnotations {
            parameters,
            plural_kinds,
            default_plural_kind,
        }
    }

    fn read_raw_resource(&mut self) -> RawResource {
        let file = self.read_opt_str().map(PathBuf::from);
        let message_count = self.read_u32_as_usize();
        let mut messages = Vec::with_capacity(message_count);
        for _ in 0..message_count {
            let id = self.read_str();
            let span = self.read_span();
            let value = if self.read_bool() {
                Some(self.read_raw_pattern())
            } else {
                None
            };
            let attribute_count = self.read_u32_as_usize();
            let mut attributes = Vec::with_capacity(attribute_count);
            for _ in 0..attribute_count {
                let attribute_id = self.read_str();
                let attribute_span = self.read_span();
                let attribute_value = self.read_raw_pattern();
                attributes.push(RawAttribute {
                    id: attribute_id,
                    span: attribute_span,
                    value: attribute_value,
                });
            }
            let annotations = self.read_message_annotations();
            messages.push(RawMessage {
                id,
                span,
                value,
                attributes,
                annotations,
            });
        }

        let term_count = self.read_u32_as_usize();
        let mut terms = Vec::with_capacity(term_count);
        for _ in 0..term_count {
            let id = self.read_str();
            let span = self.read_span();
            let value = self.read_raw_pattern();
            let attribute_count = self.read_u32_as_usize();
            let mut attributes = Vec::with_capacity(attribute_count);
            for _ in 0..attribute_count {
                let attribute_id = self.read_str();
                let attribute_span = self.read_span();
                let attribute_value = self.read_raw_pattern();
                attributes.push(RawAttribute {
                    id: attribute_id,
                    span: attribute_span,
                    value: attribute_value,
                });
            }
            terms.push(RawTerm {
                id,
                span,
                value,
                attributes,
            });
        }

        RawResource {
            file,
            messages,
            terms,
        }
    }

    fn read_param_type(&mut self) -> ParamType {
        match self.read_u8() {
            wire_tags::PARAM_TYPE_STRING => ParamType::String,
            wire_tags::PARAM_TYPE_I64 => ParamType::I64,
            wire_tags::PARAM_TYPE_U64 => ParamType::U64,
            wire_tags::PARAM_TYPE_DECIMAL => ParamType::Decimal,
            wire_tags::PARAM_TYPE_DATETIME => ParamType::DateTime,
            wire_tags::PARAM_TYPE_ENUM => ParamType::Enum(EnumTypeId(self.read_u64_as_usize())),
            other => panic!("unknown wire ParamType tag {other}"),
        }
    }

    fn read_number_opts(&mut self) -> ValidatedNumberOptions {
        let style = match self.read_u8() {
            0 => NumberStyle::Decimal,
            1 => NumberStyle::Currency,
            2 => NumberStyle::Percent,
            other => panic!("unknown wire NumberStyle tag {other}"),
        };
        let use_grouping = self.read_bool();
        let minimum_integer_digits = self.read_u8();
        let minimum_fraction_digits = self.read_u8();
        let maximum_fraction_digits = if self.read_bool() {
            Some(self.read_u8())
        } else {
            None
        };
        let currency = self.read_opt_str();
        let currency_display = match self.read_u8() {
            0 => CurrencyDisplay::Symbol,
            1 => CurrencyDisplay::Code,
            2 => CurrencyDisplay::Name,
            other => panic!("unknown wire CurrencyDisplay tag {other}"),
        };
        ValidatedNumberOptions {
            style,
            use_grouping,
            minimum_integer_digits,
            minimum_fraction_digits,
            maximum_fraction_digits,
            currency,
            currency_display,
        }
    }

    fn read_datetime_style(&mut self) -> DateTimeStyle {
        match self.read_u8() {
            0 => DateTimeStyle::None,
            1 => DateTimeStyle::Full,
            2 => DateTimeStyle::Long,
            3 => DateTimeStyle::Medium,
            4 => DateTimeStyle::Short,
            other => panic!("unknown wire DateTimeStyle tag {other}"),
        }
    }

    fn read_text_width(&mut self) -> TextWidth {
        match self.read_u8() {
            0 => TextWidth::None,
            1 => TextWidth::Narrow,
            2 => TextWidth::Short,
            3 => TextWidth::Long,
            other => panic!("unknown wire TextWidth tag {other}"),
        }
    }

    fn read_numeric_style(&mut self) -> NumericStyle {
        match self.read_u8() {
            0 => NumericStyle::None,
            1 => NumericStyle::Numeric,
            2 => NumericStyle::TwoDigit,
            other => panic!("unknown wire NumericStyle tag {other}"),
        }
    }

    fn read_month_style(&mut self) -> MonthStyle {
        match self.read_u8() {
            0 => MonthStyle::None,
            1 => MonthStyle::Numeric,
            2 => MonthStyle::TwoDigit,
            3 => MonthStyle::Narrow,
            4 => MonthStyle::Short,
            5 => MonthStyle::Long,
            other => panic!("unknown wire MonthStyle tag {other}"),
        }
    }

    fn read_datetime_opts(&mut self) -> ValidatedDateTimeOptions {
        let date_style = self.read_datetime_style();
        let time_style = self.read_datetime_style();
        let hour12 = if self.read_bool() {
            Some(self.read_bool())
        } else {
            None
        };
        let weekday = self.read_text_width();
        let era = self.read_text_width();
        let year = self.read_numeric_style();
        let month = self.read_month_style();
        let day = self.read_numeric_style();
        let hour = self.read_numeric_style();
        let minute = self.read_numeric_style();
        let second = self.read_numeric_style();
        let time_zone_name = self.read_text_width();
        ValidatedDateTimeOptions {
            date_style,
            time_style,
            hour12,
            weekday,
            era,
            year,
            month,
            day,
            hour,
            minute,
            second,
            time_zone_name,
        }
    }

    fn read_exact_plural(&mut self) -> ExactPluralNumber {
        match self.read_u8() {
            wire_tags::EXACT_PLURAL_I64 => ExactPluralNumber::I64(self.read_i64()),
            wire_tags::EXACT_PLURAL_U64 => ExactPluralNumber::U64(self.read_u64()),
            wire_tags::EXACT_PLURAL_DECIMAL => ExactPluralNumber::Decimal {
                negative: self.read_bool(),
                integer_part: self.read_u64(),
                fractional_digits: self.read_u64(),
                scale: self.read_u8(),
            },
            other => panic!("unknown wire ExactPluralNumber tag {other}"),
        }
    }

    fn read_validated_select(&mut self) -> ValidatedSelect {
        match self.read_u8() {
            wire_tags::VALIDATED_SELECT_PLURAL => {
                let parameter_index = self.read_u64_as_usize();
                let parameter_name = self.read_str();
                let parameter_clever_name = self.read_str();
                let parameter_type = self.read_param_type();
                let kind = self.read_plural_kind();
                let rule_function = self.read_str();
                let number_options = if self.read_bool() {
                    Some(self.read_number_opts())
                } else {
                    None
                };
                let exact_branch_count = self.read_u32_as_usize();
                let mut exact_branches = Vec::with_capacity(exact_branch_count);
                for _ in 0..exact_branch_count {
                    let key = self.read_exact_plural();
                    let pattern = self.read_validated_pattern();
                    exact_branches.push((key, pattern));
                }
                let category_branch_count = self.read_u32_as_usize();
                let mut category_branches = Vec::with_capacity(category_branch_count);
                for _ in 0..category_branch_count {
                    let category = self.read_plural_category();
                    let pattern = self.read_validated_pattern();
                    category_branches.push((category, pattern));
                }
                let default_branch = self.read_validated_pattern();
                ValidatedSelect::Plural(ValidatedPluralSelect {
                    parameter_index,
                    parameter_name,
                    parameter_clever_name,
                    parameter_type,
                    kind,
                    rule_function,
                    number_options,
                    exact_branches,
                    category_branches,
                    default_branch,
                })
            }
            wire_tags::VALIDATED_SELECT_ENUM => {
                let parameter_index = self.read_u64_as_usize();
                let parameter_name = self.read_str();
                let parameter_clever_name = self.read_str();
                let enum_id = EnumTypeId(self.read_u64_as_usize());
                let branch_count = self.read_u32_as_usize();
                let mut branches = Vec::with_capacity(branch_count);
                for _ in 0..branch_count {
                    let variant_index = self.read_u64_as_usize();
                    let ftl_key = self.read_str();
                    let clever_variant_name = self.read_str();
                    let pattern = self.read_validated_pattern();
                    branches.push(ValidatedEnumBranch {
                        variant_index,
                        ftl_key,
                        clever_variant_name,
                        pattern,
                    });
                }
                let default_variant_index = self.read_u64_as_usize();
                let default_branch = self.read_validated_pattern();
                ValidatedSelect::Enum(ValidatedEnumSelect {
                    parameter_index,
                    parameter_name,
                    parameter_clever_name,
                    enum_id,
                    branches,
                    default_variant_index,
                    default_branch,
                })
            }
            wire_tags::VALIDATED_SELECT_STRING_MATCH => {
                let parameter_index = self.read_u64_as_usize();
                let parameter_name = self.read_str();
                let parameter_clever_name = self.read_str();
                let branch_count = self.read_u32_as_usize();
                let mut branches = Vec::with_capacity(branch_count);
                for _ in 0..branch_count {
                    let key = self.read_str();
                    let pattern = self.read_validated_pattern();
                    branches.push((key, pattern));
                }
                let default_branch = self.read_validated_pattern();
                ValidatedSelect::StringMatch(ValidatedStringSelect {
                    parameter_index,
                    parameter_name,
                    parameter_clever_name,
                    branches,
                    default_branch,
                })
            }
            wire_tags::VALIDATED_SELECT_ENUM_TAG => {
                let parameter_index = self.read_u64_as_usize();
                let parameter_name = self.read_str();
                let parameter_clever_name = self.read_str();
                let branch_count = self.read_u32_as_usize();
                let mut branches = Vec::with_capacity(branch_count);
                for _ in 0..branch_count {
                    let tag = self.read_u16();
                    let pattern = self.read_validated_pattern();
                    branches.push((tag, pattern));
                }
                let default_branch = self.read_validated_pattern();
                ValidatedSelect::EnumTag(ValidatedEnumTagSelect {
                    parameter_index,
                    parameter_name,
                    parameter_clever_name,
                    branches,
                    default_branch,
                })
            }
            other => panic!("unknown wire ValidatedSelect tag {other}"),
        }
    }

    fn read_validated_elem(&mut self) -> ValidatedElement {
        match self.read_u8() {
            wire_tags::VALIDATED_ELEM_TEXT => ValidatedElement::Text(self.read_str()),
            wire_tags::VALIDATED_ELEM_VAR_REF => ValidatedElement::VarRef {
                parameter_index: self.read_u64_as_usize(),
                name: self.read_str(),
                clever_name: self.read_str(),
                parameter_type: self.read_param_type(),
            },
            wire_tags::VALIDATED_ELEM_SELECT => {
                ValidatedElement::Select(self.read_validated_select())
            }
            wire_tags::VALIDATED_ELEM_FORMAT_NUMBER => {
                let argument = match self.read_u8() {
                    wire_tags::VALIDATED_NUM_ARG_PARAM => ValidatedNumberArg::Param(self.read_str()),
                    wire_tags::VALIDATED_NUM_ARG_LITERAL => {
                        ValidatedNumberArg::Literal(self.read_number_value())
                    }
                    other => panic!("unknown wire ValidatedNumberArg tag {other}"),
                };
                let options = self.read_number_opts();
                ValidatedElement::FormatNumber { argument, options }
            }
            wire_tags::VALIDATED_ELEM_FORMAT_DATETIME => {
                let parameter = self.read_str();
                let options = self.read_datetime_opts();
                ValidatedElement::FormatDateTime { parameter, options }
            }
            wire_tags::VALIDATED_ELEM_MESSAGE_CALL => ValidatedElement::MessageCall {
                target_key: self.read_str(),
                helper_name: self.read_str(),
                isolate: self.read_bool(),
            },
            other => panic!("unknown wire ValidatedElement tag {other}"),
        }
    }

    fn read_project_summary(&mut self) -> ProjectSummary {
        ProjectSummary {
            locales: self.read_u64_as_usize(),
            entries: self.read_u64_as_usize(),
            enums: self.read_u64_as_usize(),
        }
    }

    fn read_validated_pattern(&mut self) -> ValidatedPattern {
        match self.read_u8() {
            wire_tags::VALIDATED_PATTERN_STATIC => ValidatedPattern::StaticText(self.read_str()),
            wire_tags::VALIDATED_PATTERN_COMPOUND => {
                let count = self.read_u32_as_usize();
                let mut elements = Vec::with_capacity(count);
                for _ in 0..count {
                    elements.push(self.read_validated_elem());
                }
                ValidatedPattern::Compound(elements)
            }
            other => panic!("unknown wire ValidatedPattern tag {other}"),
        }
    }
}

/// Output of `clever-i18n init` starter generation performed in Clever (`i18nInitStarter`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitStarterOutput {
    pub canonical_locale: String,
    pub config_toml: String,
    pub starter_ftl: String,
}

/// Error returned by [`init_starter`] when CLI arguments fail validation in Clever.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitStarterError {
    InvalidLocale(String),
    InvalidPackage(String),
}

/// Validates `--default-locale` / `--package` and builds starter `clever-i18n.toml` + `main.ftl`
/// via Clever (`i18n.compiler.i18nInitStarter`).
pub fn init_starter(
    default_locale: &str,
    package: Option<&str>,
) -> Result<InitStarterOutput, InitStarterError> {
    let mut input = vec![WIRE_PROTOCOL_VERSION];
    fluent_bridge::write_str(&mut input, default_locale);
    fluent_bridge::write_bool(&mut input, package.is_some());
    if let Some(package_name) = package {
        fluent_bridge::write_str(&mut input, package_name);
    }

    let output = call_clever(raw::i18nInitStarter, &input);
    let mut reader = WireReader::new_checked(&output);
    let result = match reader.read_u8() {
        wire_tags::INIT_STARTER_OK => Ok(InitStarterOutput {
            canonical_locale: reader.read_str(),
            config_toml: reader.read_str(),
            starter_ftl: reader.read_str(),
        }),
        wire_tags::INIT_STARTER_INVALID_LOCALE => Err(InitStarterError::InvalidLocale(reader.read_str())),
        wire_tags::INIT_STARTER_INVALID_PACKAGE => {
            Err(InitStarterError::InvalidPackage(reader.read_str()))
        }
        other => panic!("unknown i18nInitStarter status {other}"),
    };
    reader.expect_end();
    result
}

pub(crate) fn build_locale_graph(
    default_locale_raw: &str,
    locales_raw: &[String],
    custom_fallbacks_raw: &BTreeMap<String, Vec<String>>,
    config_file: Option<&Path>,
) -> Result<LocaleGraph, Diagnostics> {
    let mut input = vec![WIRE_PROTOCOL_VERSION];
    fluent_bridge::write_str(&mut input, default_locale_raw);
    fluent_bridge::write_str_list(&mut input, locales_raw);
    fluent_bridge::write_u32(
        &mut input,
        u32::try_from(custom_fallbacks_raw.len()).expect("fallback count fits u32"),
    );
    for (source_locale, targets) in custom_fallbacks_raw {
        fluent_bridge::write_str(&mut input, source_locale);
        fluent_bridge::write_str_list(&mut input, targets);
    }
    fluent_bridge::write_bool(&mut input, config_file.is_some());
    if let Some(path) = config_file {
        fluent_bridge::write_str(&mut input, &path.to_string_lossy());
    }

    let output = call_clever(raw::i18nBuildLocaleGraph, &input);
    let mut reader = WireReader::new_checked(&output);
    if !reader.read_bool() {
        let diagnostics = reader.read_diagnostics();
        reader.expect_end();
        return Err(diagnostics);
    }

    let default_index = reader.read_u64_as_usize();
    let tags = reader.read_str_list();
    let locale_count = reader.read_u32_as_usize();
    assert_eq!(tags.len(), locale_count);
    let mut locales = Vec::with_capacity(locale_count);
    for tag in tags {
        let language = reader.read_str();
        let script = reader.read_str();
        let region = reader.read_str();
        let variant = reader.read_str();
        let direction = reader.read_text_direction();
        locales.push(LocaleTag {
            tag,
            language,
            script: if script.is_empty() {
                None
            } else {
                Some(script)
            },
            region: if region.is_empty() {
                None
            } else {
                Some(region)
            },
            variant: if variant.is_empty() {
                None
            } else {
                Some(variant)
            },
            direction,
        });
    }

    let chain_count = reader.read_u32_as_usize();
    let mut chains = Vec::with_capacity(chain_count);
    for _ in 0..chain_count {
        let chain_length = reader.read_u32_as_usize();
        let mut chain = Vec::with_capacity(chain_length);
        for _ in 0..chain_length {
            chain.push(reader.read_u64_as_usize());
        }
        chains.push(chain);
    }

    reader.expect_end();
    Ok(LocaleGraph::from_wire(default_index, locales, chains))
}

pub(crate) fn lower_ftl(source: &str, file: Option<&Path>) -> (RawResource, Diagnostics) {
    let mut input = vec![WIRE_PROTOCOL_VERSION];
    fluent_bridge::encode_ast_file(&mut input, source, file);

    let output = call_clever(raw::i18nLowerFtl, &input);
    let mut reader = WireReader::new_checked(&output);
    let diagnostics = reader.read_diagnostics();
    let resource = reader.read_raw_resource();
    reader.expect_end();
    (resource, diagnostics)
}

/// Encodes everything up to the locale AST groups, which [`encode_locale_group`] appends.
fn encode_compile_request(loaded: &LoadedProject, want_code: bool, want_project: bool) -> Vec<u8> {
    let mut input = vec![WIRE_PROTOCOL_VERSION];
    fluent_bridge::write_bool(&mut input, want_code);
    fluent_bridge::write_bool(&mut input, want_project);

    // ProjectConfig (compilation & codegen settings only; LocaleGraph is sent pre-validated below)
    fluent_bridge::write_bool(&mut input, loaded.config.i18n.use_isolating);
    fluent_bridge::write_u8(
        &mut input,
        match loaded.config.i18n.missing_key_policy {
            MissingKeyPolicy::Error => wire_tags::MISSING_KEY_POLICY_ERROR,
            MissingKeyPolicy::Fallback => wire_tags::MISSING_KEY_POLICY_FALLBACK,
        },
    );
    fluent_bridge::write_bool(&mut input, loaded.config.codegen.package.is_some());
    if let Some(package) = &loaded.config.codegen.package {
        fluent_bridge::write_str(&mut input, package);
    }
    fluent_bridge::write_str(&mut input, &loaded.config.codegen.locale_enum);
    fluent_bridge::write_bool(&mut input, true);
    fluent_bridge::write_str(&mut input, &loaded.config_path.to_string_lossy());

    // Pre-validated LocaleGraph (eliminates redundant rebuild in `i18nCompileProject`)
    fluent_bridge::write_u64(
        &mut input,
        u64::try_from(loaded.locale_graph.default_index()).expect("default index fits u64"),
    );
    let locales = loaded.locale_graph.locales();
    fluent_bridge::write_u32(
        &mut input,
        u32::try_from(locales.len()).expect("locale count fits u32"),
    );
    for locale in locales {
        fluent_bridge::write_str(&mut input, &locale.tag);
        fluent_bridge::write_str(&mut input, &locale.language);
        fluent_bridge::write_str(&mut input, locale.script.as_deref().unwrap_or(""));
        fluent_bridge::write_str(&mut input, locale.region.as_deref().unwrap_or(""));
        fluent_bridge::write_str(&mut input, locale.variant.as_deref().unwrap_or(""));
    }
    let chains = loaded.locale_graph.fallback_chains();
    fluent_bridge::write_u32(
        &mut input,
        u32::try_from(chains.len()).expect("fallback chain count fits u32"),
    );
    for chain in chains {
        fluent_bridge::write_u32(
            &mut input,
            u32::try_from(chain.len()).expect("fallback chain length fits u32"),
        );
        for &target_index in chain {
            fluent_bridge::write_u64(
                &mut input,
                u64::try_from(target_index).expect("fallback target index fits u64"),
            );
        }
    }

    fluent_bridge::write_u32(
        &mut input,
        u32::try_from(loaded.sources_by_locale.len()).expect("locale group count fits u32"),
    );
    input
}

/// Appends one locale's files, prefixed with a syntax-error flag and their byte length so that
/// Clever can skip expansion on syntax errors and decode one locale at a time.
fn encode_locale_group(input: &mut Vec<u8>, canonical_tag: &str, files: &[SourceFile]) {
    fluent_bridge::write_str(input, canonical_tag);
    let has_errors_position = input.len();
    fluent_bridge::write_bool(input, false);
    let length_position = input.len();
    fluent_bridge::write_u64(input, 0);
    let group_position = input.len();
    fluent_bridge::write_u32(
        input,
        u32::try_from(files.len()).expect("file count fits u32"),
    );
    let mut has_errors = false;
    for source_file in files {
        if fluent_bridge::encode_ast_file(input, &source_file.content, Some(&source_file.path)) {
            has_errors = true;
        }
    }
    input[has_errors_position] = u8::from(has_errors);
    let group_length = u64::try_from(input.len() - group_position).expect("group length fits u64");
    input[length_position..group_position].copy_from_slice(&group_length.to_le_bytes());
}

/// Validates `loaded` without transferring the project IR back to Rust. The generated code is
/// empty unless `want_code` is set. Takes `loaded` by value to free its sources once encoded.
pub(crate) fn compile_summary(
    loaded: LoadedProject,
    want_code: bool,
) -> Result<(ProjectSummary, String), Diagnostics> {
    let mut input = encode_compile_request(&loaded, want_code, false);
    for (canonical_tag, files) in loaded.sources_by_locale {
        encode_locale_group(&mut input, &canonical_tag, &files);
    }
    let output = call_clever(raw::i18nCompileProject, &input);
    drop(input);
    let mut reader = WireReader::new_checked(&output);
    if !reader.read_bool() {
        let diagnostics = reader.read_diagnostics();
        reader.expect_end();
        return Err(diagnostics);
    }
    let code = reader.read_code();
    let summary = reader.read_project_summary();
    reader.expect_end();
    Ok((summary, code))
}

pub(crate) fn compile_project(loaded: &LoadedProject) -> Result<ValidatedProject, Diagnostics> {
    let mut input = encode_compile_request(loaded, true, true);
    for (canonical_tag, files) in &loaded.sources_by_locale {
        encode_locale_group(&mut input, canonical_tag, files);
    }
    let output = call_clever(raw::i18nCompileProject, &input);
    drop(input);
    let mut reader = WireReader::new_checked(&output);
    if !reader.read_bool() {
        let diagnostics = reader.read_diagnostics();
        reader.expect_end();
        return Err(diagnostics);
    }

    let generated_code = reader.read_code();
    let _ = reader.read_project_summary();
    let default_locale_index = reader.read_u64_as_usize();

    let locale_count = reader.read_u32_as_usize();
    let mut locales = Vec::with_capacity(locale_count);
    for _ in 0..locale_count {
        let tag = reader.read_str();
        let clever_variant = reader.read_str();
        let direction = reader.read_text_direction();
        let cardinal_function = reader.read_str();
        let ordinal_function = reader.read_str();
        let fallback_chain_variants = reader.read_str_list();
        let locale = loaded
            .locale_graph
            .get(&tag)
            .cloned()
            .expect("validated locale tag must exist in loaded locale_graph");
        locales.push(ValidatedLocale {
            tag,
            locale,
            clever_variant,
            direction,
            cardinal_function,
            ordinal_function,
            fallback_chain_variants,
        });
    }

    let enum_count = reader.read_u32_as_usize();
    let mut enums = Vec::with_capacity(enum_count);
    for _ in 0..enum_count {
        let id = EnumTypeId(reader.read_u64_as_usize());
        let name = reader.read_str();
        let source_entry = reader.read_str();
        let source_parameter = reader.read_str();
        let variant_count = reader.read_u32_as_usize();
        let mut variants = Vec::with_capacity(variant_count);
        for _ in 0..variant_count {
            let ftl_key = reader.read_str();
            let clever_name = reader.read_str();
            variants.push(EnumVariantDef {
                ftl_key,
                clever_name,
            });
        }
        enums.push(EnumDef {
            id,
            name,
            source_entry,
            source_parameter,
            variants,
        });
    }

    let entry_count = reader.read_u32_as_usize();
    let mut entries = Vec::with_capacity(entry_count);
    for _ in 0..entry_count {
        let ftl_key = reader.read_str();
        let message_id = reader.read_str();
        let attribute_id = reader.read_opt_str();
        let clever_method_name = reader.read_str();
        let parameter_count = reader.read_u32_as_usize();
        let mut parameters = Vec::with_capacity(parameter_count);
        for _ in 0..parameter_count {
            let name = reader.read_str();
            let clever_name = reader.read_str();
            let parameter_type = reader.read_param_type();
            parameters.push(ParamDef {
                name,
                clever_name,
                parameter_type,
            });
        }
        let uses_formatter = reader.read_bool();
        let implementation_count = reader.read_u32_as_usize();
        let mut implementations = BTreeMap::new();
        for _ in 0..implementation_count {
            let canonical_locale = reader.read_str();
            let source_locale = reader.read_str();
            let is_fallback = reader.read_bool();
            let pattern = reader.read_validated_pattern();
            implementations.insert(
                canonical_locale,
                ValidatedEntryImpl {
                    source_locale,
                    is_fallback,
                    pattern,
                },
            );
        }
        entries.push(ValidatedEntry {
            ftl_key,
            message_id,
            attribute_id,
            clever_method_name,
            parameters,
            uses_formatter,
            implementations,
        });
    }

    reader.expect_end();
    Ok(ValidatedProject {
        config: loaded.config.clone(),
        locale_graph: loaded.locale_graph.clone(),
        locales,
        default_locale_index,
        enums,
        entries,
        generated_code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn clever_compiler_ping_roundtrips_locale() {
        let mut input = vec![WIRE_PROTOCOL_VERSION];
        fluent_bridge::write_str(&mut input, "zh_hans_cn");
        let output = call_clever(raw::i18nCompilerPing, &input);
        let mut reader = WireReader::new_checked(&output);
        assert!(reader.read_bool());
        assert_eq!(reader.read_str(), "zh-Hans-CN");
        reader.expect_end();
    }

    #[test]
    fn wire_reader_rejects_non_binary_bool_and_trailing_bytes() {
        for invalid_bool in [2u8, 42u8, 255u8] {
            let buffer = [WIRE_PROTOCOL_VERSION, invalid_bool];
            let rejected = std::panic::catch_unwind(|| {
                let mut reader = WireReader::new_checked(&buffer);
                let _ = reader.read_bool();
            });
            assert!(
                rejected.is_err(),
                "wire bool byte {invalid_bool} must panic"
            );
        }

        let valid_bools = [WIRE_PROTOCOL_VERSION, 0u8, 1u8];
        let mut reader = WireReader::new_checked(&valid_bools);
        assert!(!reader.read_bool());
        assert!(reader.read_bool());
        reader.expect_end();

        let trailing = [WIRE_PROTOCOL_VERSION, 1u8, 0u8];
        let rejected_trailing = std::panic::catch_unwind(|| {
            let mut reader = WireReader::new_checked(&trailing);
            assert!(reader.read_bool());
            reader.expect_end();
        });
        assert!(
            rejected_trailing.is_err(),
            "expect_end must panic on trailing unread bytes"
        );
    }

    fn repo_root_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crates dir")
            .parent()
            .expect("repo root")
            .to_path_buf()
    }

    fn parse_clever_u8_const(source: &str, name: &str) -> u8 {
        let prefix = format!("const {name}: U8 =");
        for line in source.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix(&prefix) {
                let value_text = rest
                    .split("//")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .strip_suffix("u8")
                    .expect("expected u8 suffix on Clever const");
                return value_text
                    .parse::<u8>()
                    .expect("expected valid u8 literal in Clever const");
            }
        }
        panic!("Clever U8 const `{name}` not found");
    }

    fn parse_clever_u8_enum(source: &str, enum_name: &str) -> Vec<(String, u8)> {
        let header = format!("enum {enum_name}: U8 {{");
        let mut inside = false;
        let mut variants = Vec::new();
        for line in source.lines() {
            let trimmed = line.trim();
            if !inside {
                if trimmed == header {
                    inside = true;
                }
                continue;
            }
            if trimmed == "}" {
                break;
            }
            let cleaned = trimmed.split("//").next().unwrap_or("").trim();
            if cleaned.is_empty() {
                continue;
            }
            let stripped = cleaned.trim_end_matches(',');
            let (variant, value_text) = stripped
                .split_once('=')
                .unwrap_or_else(|| panic!("expected `Variant = N` in `{enum_name}`, got `{cleaned}`"));
            let value = value_text
                .trim()
                .parse::<u8>()
                .unwrap_or_else(|error| panic!("invalid discriminant in `{enum_name}`: {error}"));
            variants.push((variant.trim().to_owned(), value));
        }
        assert!(
            !variants.is_empty(),
            "Clever U8 enum `{enum_name}` not found or empty"
        );
        variants
    }

    fn extract_clever_function_body<'a>(source: &'a str, signature_prefix: &str) -> &'a str {
        let start = source
            .find(signature_prefix)
            .unwrap_or_else(|| panic!("Clever function `{signature_prefix}` not found"));
        let rest = &source[start..];
        let mut depth = 0usize;
        let mut opened = false;
        for (offset, character) in rest.char_indices() {
            match character {
                '{' => {
                    depth += 1;
                    opened = true;
                }
                '}' => {
                    depth -= 1;
                    if opened && depth == 0 {
                        return &rest[..=offset];
                    }
                }
                _ => {}
            }
        }
        panic!("unterminated Clever function `{signature_prefix}`");
    }

    fn parse_clever_adt_write_tags(function_body: &str) -> Vec<(String, u8)> {
        let mut result = Vec::new();
        let mut current_arm: Option<String> = None;
        for line in function_body.lines() {
            let trimmed = line.trim();
            if let Some((pattern, after_arrow)) = trimmed.split_once("->") {
                let arm = pattern.trim().strip_prefix("is ").unwrap_or(pattern.trim()).trim();
                if arm.contains('.') {
                    if let Some(tag) = extract_wire_write_u8_literal(after_arrow) {
                        result.push((arm.to_owned(), tag));
                        current_arm = None;
                    } else {
                        current_arm = Some(arm.to_owned());
                    }
                    continue;
                }
            }
            if let Some(arm) = current_arm.as_ref()
                && let Some(tag) = extract_wire_write_u8_literal(trimmed)
            {
                result.push((arm.clone(), tag));
                current_arm = None;
            }
        }
        result
    }

    fn extract_wire_write_u8_literal(snippet: &str) -> Option<u8> {
        let marker = "wireWriteU8(";
        let start = snippet.find(marker)?;
        let args = &snippet[start + marker.len()..];
        let end = args.find(')')?;
        let (_, literal) = args[..end].split_once(',')?;
        literal.trim().strip_suffix("u8")?.parse::<u8>().ok()
    }

    #[test]
    fn wire_protocol_ssot_parity_with_clever_sources() {
        let root = repo_root_dir();
        let wire_source = std::fs::read_to_string(root.join("compiler/src/wire.clvr"))
            .expect("read compiler/src/wire.clvr");
        let api_source = std::fs::read_to_string(root.join("compiler/src/api.clvr"))
            .expect("read compiler/src/api.clvr");
        let lower_ast_source = std::fs::read_to_string(root.join("compiler/src/lower_ast.clvr"))
            .expect("read compiler/src/lower_ast.clvr");
        let diagnostics_source =
            std::fs::read_to_string(root.join("compiler/src/diagnostics.clvr"))
                .expect("read compiler/src/diagnostics.clvr");
        let ir_source = std::fs::read_to_string(root.join("compiler/src/ir.clvr"))
            .expect("read compiler/src/ir.clvr");
        let plural_meta_source =
            std::fs::read_to_string(root.join("compiler/src/plural_meta.clvr"))
                .expect("read compiler/src/plural_meta.clvr");
        let project_source = std::fs::read_to_string(root.join("compiler/src/project.clvr"))
            .expect("read compiler/src/project.clvr");
        let locale_source = std::fs::read_to_string(root.join("runtime/src/locale.clvr"))
            .expect("read runtime/src/locale.clvr");
        let plural_source = std::fs::read_to_string(root.join("runtime/src/plural.clvr"))
            .expect("read runtime/src/plural.clvr");
        let format_source = std::fs::read_to_string(root.join("runtime/src/format.clvr"))
            .expect("read runtime/src/format.clvr");

        // 1. WIRE_PROTOCOL_VERSION parity
        assert_eq!(
            parse_clever_u8_const(&wire_source, "WIRE_PROTOCOL_VERSION"),
            WIRE_PROTOCOL_VERSION,
            "WIRE_PROTOCOL_VERSION mismatch between wire.clvr and ffi.rs"
        );

        // 2. Ensure `api.clvr` uses `.discriminant` instead of manual `*Tag` switches.
        for obsolete_helper in [
            "fun builtinFuncTag(",
            "fun pluralKindTag(",
            "fun pluralCategoryTag(",
            "fun textDirectionTag(",
            "fun numberStyleTag(",
            "fun currencyDisplayTag(",
            "fun dateTimeStyleTag(",
            "fun textWidthTag(",
            "fun numericStyleTag(",
            "fun monthStyleTag(",
        ] {
            assert!(
                !api_source.contains(obsolete_helper),
                "api.clvr must use `.discriminant` instead of `{obsolete_helper}`"
            );
        }

        // 3. Pinned `: U8` enums across compiler & runtime vs Rust WireReader / encoders
        let diag_codes = parse_clever_u8_enum(&diagnostics_source, "DiagCode");
        for (variant, tag) in &diag_codes {
            let payload = [WIRE_PROTOCOL_VERSION, *tag];
            let mut reader = WireReader::new_checked(&payload);
            let decoded = reader.read_diag_code();
            reader.expect_end();
            assert_eq!(decoded.as_str(), variant, "DiagCode tag {tag} mismatch");
        }

        let severities = parse_clever_u8_enum(&diagnostics_source, "Severity");
        assert_eq!(
            severities,
            vec![("Error".to_owned(), 0), ("Warning".to_owned(), 1)]
        );

        let builtin_functions = parse_clever_u8_enum(&ir_source, "BuiltinFunction");
        assert_eq!(
            builtin_functions,
            vec![("Number".to_owned(), 0), ("DateTime".to_owned(), 1)]
        );

        let plural_kinds = parse_clever_u8_enum(&plural_meta_source, "PluralKind");
        for (variant, tag) in &plural_kinds {
            let payload = [WIRE_PROTOCOL_VERSION, *tag];
            let mut reader = WireReader::new_checked(&payload);
            let decoded = reader.read_plural_kind();
            reader.expect_end();
            assert_eq!(format!("{decoded:?}"), *variant, "PluralKind tag {tag} mismatch");
        }

        let policies = parse_clever_u8_enum(&project_source, "MissingKeyPolicy");
        assert_eq!(
            policies,
            vec![
                ("Error".to_owned(), wire_tags::MISSING_KEY_POLICY_ERROR),
                ("Fallback".to_owned(), wire_tags::MISSING_KEY_POLICY_FALLBACK),
            ]
        );

        let wire_error_kinds = parse_clever_u8_enum(&lower_ast_source, "FluentWireErrorKind");
        assert_eq!(
            wire_error_kinds,
            vec![
                ("Other".to_owned(), fluent_bridge::ast_wire_tags::ERROR_KIND_OTHER),
                (
                    "DuplicatedNamedArgument".to_owned(),
                    fluent_bridge::ast_wire_tags::ERROR_KIND_DUPLICATED_NAMED_ARG,
                ),
                (
                    "ExpectedLiteral".to_owned(),
                    fluent_bridge::ast_wire_tags::ERROR_KIND_EXPECTED_LITERAL,
                ),
                (
                    "PositionalArgumentFollowsNamed".to_owned(),
                    fluent_bridge::ast_wire_tags::ERROR_KIND_POSITIONAL_FOLLOWS_NAMED,
                ),
            ]
        );

        let directions = parse_clever_u8_enum(&locale_source, "TextDirection");
        for (variant, tag) in &directions {
            let payload = [WIRE_PROTOCOL_VERSION, *tag];
            let mut reader = WireReader::new_checked(&payload);
            let decoded = reader.read_text_direction();
            reader.expect_end();
            assert_eq!(format!("{decoded:?}"), *variant, "TextDirection tag {tag} mismatch");
        }

        let categories = parse_clever_u8_enum(&plural_source, "PluralCategory");
        for (variant, tag) in &categories {
            let payload = [WIRE_PROTOCOL_VERSION, *tag];
            let mut reader = WireReader::new_checked(&payload);
            let decoded = reader.read_plural_category();
            reader.expect_end();
            assert_eq!(
                format!("{decoded:?}"),
                *variant,
                "PluralCategory tag {tag} mismatch"
            );
        }

        let number_styles = parse_clever_u8_enum(&format_source, "NumberStyle");
        assert_eq!(
            number_styles,
            vec![
                ("Decimal".to_owned(), 0),
                ("Currency".to_owned(), 1),
                ("Percent".to_owned(), 2),
            ]
        );

        let currency_displays = parse_clever_u8_enum(&format_source, "CurrencyDisplay");
        assert_eq!(
            currency_displays,
            vec![
                ("Symbol".to_owned(), 0),
                ("Code".to_owned(), 1),
                ("Name".to_owned(), 2),
            ]
        );

        let datetime_styles = parse_clever_u8_enum(&format_source, "DateTimeStyle");
        for (variant, tag) in &datetime_styles {
            let payload = [WIRE_PROTOCOL_VERSION, *tag];
            let mut reader = WireReader::new_checked(&payload);
            let decoded = reader.read_datetime_style();
            reader.expect_end();
            assert_eq!(
                format!("{decoded:?}"),
                *variant,
                "DateTimeStyle tag {tag} mismatch"
            );
        }

        let text_widths = parse_clever_u8_enum(&format_source, "TextWidth");
        for (variant, tag) in &text_widths {
            let payload = [WIRE_PROTOCOL_VERSION, *tag];
            let mut reader = WireReader::new_checked(&payload);
            let decoded = reader.read_text_width();
            reader.expect_end();
            assert_eq!(format!("{decoded:?}"), *variant, "TextWidth tag {tag} mismatch");
        }

        let numeric_styles = parse_clever_u8_enum(&format_source, "NumericStyle");
        for (variant, tag) in &numeric_styles {
            let payload = [WIRE_PROTOCOL_VERSION, *tag];
            let mut reader = WireReader::new_checked(&payload);
            let decoded = reader.read_numeric_style();
            reader.expect_end();
            assert_eq!(
                format!("{decoded:?}"),
                *variant,
                "NumericStyle tag {tag} mismatch"
            );
        }

        let month_styles = parse_clever_u8_enum(&format_source, "MonthStyle");
        for (variant, tag) in &month_styles {
            let payload = [WIRE_PROTOCOL_VERSION, *tag];
            let mut reader = WireReader::new_checked(&payload);
            let decoded = reader.read_month_style();
            reader.expect_end();
            assert_eq!(format!("{decoded:?}"), *variant, "MonthStyle tag {tag} mismatch");
        }

        // 4. Tagged ADT wire encoders in `compiler/src/api.clvr` vs Rust `wire_tags`
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private fun wireWriteNumberValue("
            )),
            vec![
                ("NumberValue.Int".to_owned(), wire_tags::NUMBER_VALUE_INT),
                ("NumberValue.Decimal".to_owned(), wire_tags::NUMBER_VALUE_DECIMAL),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private fun wireWriteRawLiteral("
            )),
            vec![
                ("RawLiteral.Str".to_owned(), wire_tags::RAW_LITERAL_STR),
                ("RawLiteral.Num".to_owned(), wire_tags::RAW_LITERAL_NUM),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private fun wireWriteRawFuncArg("
            )),
            vec![
                ("RawFunctionArg.VarRef".to_owned(), wire_tags::RAW_FUNC_ARG_VAR_REF),
                (
                    "RawFunctionArg.NumberLiteral".to_owned(),
                    wire_tags::RAW_FUNC_ARG_NUMBER_LITERAL,
                ),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private fun wireWriteRawVariantKey("
            )),
            vec![
                (
                    "RawVariantKey.Identifier".to_owned(),
                    wire_tags::RAW_VARIANT_KEY_IDENTIFIER,
                ),
                ("RawVariantKey.Number".to_owned(), wire_tags::RAW_VARIANT_KEY_NUMBER),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private fun wireWriteRawSelectSelector("
            )),
            vec![
                ("RawSelectSelector.VarRef".to_owned(), wire_tags::RAW_SELECTOR_VAR_REF),
                (
                    "RawSelectSelector.StringLiteral".to_owned(),
                    wire_tags::RAW_SELECTOR_STRING_LITERAL,
                ),
                (
                    "RawSelectSelector.NumberLiteral".to_owned(),
                    wire_tags::RAW_SELECTOR_NUMBER_LITERAL,
                ),
                (
                    "RawSelectSelector.TermAttr".to_owned(),
                    wire_tags::RAW_SELECTOR_TERM_ATTR,
                ),
                (
                    "RawSelectSelector.NumberCall".to_owned(),
                    wire_tags::RAW_SELECTOR_NUMBER_CALL,
                ),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private partial fun wireWriteRawExpr("
            )),
            vec![
                ("RawExpr.StringLiteral".to_owned(), wire_tags::RAW_EXPR_STRING_LITERAL),
                ("RawExpr.NumberLiteral".to_owned(), wire_tags::RAW_EXPR_NUMBER_LITERAL),
                ("RawExpr.VarRef".to_owned(), wire_tags::RAW_EXPR_VAR_REF),
                ("RawExpr.TermRef".to_owned(), wire_tags::RAW_EXPR_TERM_REF),
                ("RawExpr.MessageRef".to_owned(), wire_tags::RAW_EXPR_MESSAGE_REF),
                ("RawExpr.FunctionCall".to_owned(), wire_tags::RAW_EXPR_FUNCTION_CALL),
                ("RawExpr.Select".to_owned(), wire_tags::RAW_EXPR_SELECT),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private fun wireWriteParamTypeAnn("
            )),
            vec![
                ("ParamTypeAnnotation.String".to_owned(), wire_tags::PARAM_TYPE_ANN_STRING),
                ("ParamTypeAnnotation.I64".to_owned(), wire_tags::PARAM_TYPE_ANN_I64),
                ("ParamTypeAnnotation.U64".to_owned(), wire_tags::PARAM_TYPE_ANN_U64),
                (
                    "ParamTypeAnnotation.Decimal".to_owned(),
                    wire_tags::PARAM_TYPE_ANN_DECIMAL,
                ),
                (
                    "ParamTypeAnnotation.DateTime".to_owned(),
                    wire_tags::PARAM_TYPE_ANN_DATETIME,
                ),
                ("ParamTypeAnnotation.Enum".to_owned(), wire_tags::PARAM_TYPE_ANN_ENUM),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private fun wireWriteParamType("
            )),
            vec![
                ("ParamType.String".to_owned(), wire_tags::PARAM_TYPE_STRING),
                ("ParamType.I64".to_owned(), wire_tags::PARAM_TYPE_I64),
                ("ParamType.U64".to_owned(), wire_tags::PARAM_TYPE_U64),
                ("ParamType.Decimal".to_owned(), wire_tags::PARAM_TYPE_DECIMAL),
                ("ParamType.DateTime".to_owned(), wire_tags::PARAM_TYPE_DATETIME),
                ("ParamType.Enum".to_owned(), wire_tags::PARAM_TYPE_ENUM),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private fun wireWriteValidatedNumArg("
            )),
            vec![
                (
                    "ValidatedNumberArg.Param".to_owned(),
                    wire_tags::VALIDATED_NUM_ARG_PARAM,
                ),
                (
                    "ValidatedNumberArg.Literal".to_owned(),
                    wire_tags::VALIDATED_NUM_ARG_LITERAL,
                ),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private fun wireWriteExactPlural("
            )),
            vec![
                ("ExactPluralNumber.I64".to_owned(), wire_tags::EXACT_PLURAL_I64),
                ("ExactPluralNumber.U64".to_owned(), wire_tags::EXACT_PLURAL_U64),
                (
                    "ExactPluralNumber.Decimal".to_owned(),
                    wire_tags::EXACT_PLURAL_DECIMAL,
                ),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private partial fun wireWriteValidatedSelect("
            )),
            vec![
                (
                    "ValidatedSelect.Plural".to_owned(),
                    wire_tags::VALIDATED_SELECT_PLURAL,
                ),
                (
                    "ValidatedSelect.Enum".to_owned(),
                    wire_tags::VALIDATED_SELECT_ENUM,
                ),
                (
                    "ValidatedSelect.EnumTag".to_owned(),
                    wire_tags::VALIDATED_SELECT_ENUM_TAG,
                ),
                (
                    "ValidatedSelect.StringMatch".to_owned(),
                    wire_tags::VALIDATED_SELECT_STRING_MATCH,
                ),
            ]
        );
        assert_eq!(
            parse_clever_adt_write_tags(extract_clever_function_body(
                &api_source,
                "private partial fun wireWriteValidatedElem("
            )),
            vec![
                ("ValidatedElement.Text".to_owned(), wire_tags::VALIDATED_ELEM_TEXT),
                ("ValidatedElement.VarRef".to_owned(), wire_tags::VALIDATED_ELEM_VAR_REF),
                ("ValidatedElement.Select".to_owned(), wire_tags::VALIDATED_ELEM_SELECT),
                (
                    "ValidatedElement.FormatNumber".to_owned(),
                    wire_tags::VALIDATED_ELEM_FORMAT_NUMBER,
                ),
                (
                    "ValidatedElement.FormatDateTime".to_owned(),
                    wire_tags::VALIDATED_ELEM_FORMAT_DATETIME,
                ),
                (
                    "ValidatedElement.MessageCall".to_owned(),
                    wire_tags::VALIDATED_ELEM_MESSAGE_CALL,
                ),
            ]
        );

        let raw_pattern_body =
            extract_clever_function_body(&api_source, "private partial fun wireWriteRawPattern(");
        assert!(raw_pattern_body.contains(&format!(
            "wireWriteU8(output, {}u8)",
            wire_tags::RAW_PATTERN_ELEM_TEXT
        )));
        assert!(raw_pattern_body.contains(&format!(
            "wireWriteU8(output, {}u8)",
            wire_tags::RAW_PATTERN_ELEM_PLACEABLE
        )));

        let validated_pattern_body = extract_clever_function_body(
            &api_source,
            "private partial fun wireWriteValidatedPattern(",
        );
        assert!(validated_pattern_body.contains(&format!(
            "wireWriteU8(output, {}u8)",
            wire_tags::VALIDATED_PATTERN_STATIC
        )));
        assert!(validated_pattern_body.contains(&format!(
            "wireWriteU8(output, {}u8)",
            wire_tags::VALIDATED_PATTERN_COMPOUND
        )));

        let init_starter_body =
            extract_clever_function_body(&api_source, "export fun i18nInitStarter(");
        assert!(init_starter_body.contains(&format!(
            "wireWriteU8(response, {}u8)",
            wire_tags::INIT_STARTER_OK
        )));
        assert!(init_starter_body.contains(&format!(
            "wireWriteU8(response, {}u8)",
            wire_tags::INIT_STARTER_INVALID_LOCALE
        )));
        assert!(init_starter_body.contains(&format!(
            "wireWriteU8(response, {}u8)",
            wire_tags::INIT_STARTER_INVALID_PACKAGE
        )));

        // 5. AST wire tags in `compiler/src/lower_ast.clvr` vs `fluent_bridge::ast_wire_tags`
        let inline_expr_body =
            extract_clever_function_body(&lower_ast_source, "private partial fun readAstInlineExpr(");
        for (tag, constructor) in [
            (
                fluent_bridge::ast_wire_tags::INLINE_STRING_LITERAL,
                "AstInlineExpr.StringLiteral",
            ),
            (
                fluent_bridge::ast_wire_tags::INLINE_NUMBER_LITERAL,
                "AstInlineExpr.NumberLiteral",
            ),
            (
                fluent_bridge::ast_wire_tags::INLINE_VARIABLE_REF,
                "AstInlineExpr.VariableReference",
            ),
            (
                fluent_bridge::ast_wire_tags::INLINE_TERM_REF,
                "AstInlineExpr.TermReference",
            ),
            (
                fluent_bridge::ast_wire_tags::INLINE_MESSAGE_REF,
                "AstInlineExpr.MessageReference",
            ),
            (
                fluent_bridge::ast_wire_tags::INLINE_FUNCTION_REF,
                "AstInlineExpr.FunctionReference",
            ),
            (
                fluent_bridge::ast_wire_tags::INLINE_PLACEABLE,
                "AstInlineExpr.Placeable",
            ),
        ] {
            let expected_arm = format!("{tag}u8 ->");
            let arm_start = inline_expr_body
                .find(&expected_arm)
                .unwrap_or_else(|| panic!("missing `{expected_arm}` in readAstInlineExpr"));
            let next_arm = format!("{}u8 ->", tag + 1);
            let arm_end = inline_expr_body[arm_start..]
                .find(&next_arm)
                .map(|delta| arm_start + delta)
                .unwrap_or(inline_expr_body.len());
            assert!(
                inline_expr_body[arm_start..arm_end].contains(constructor),
                "readAstInlineExpr arm `{expected_arm}` does not construct `{constructor}`"
            );
        }

        let ast_expr_body =
            extract_clever_function_body(&lower_ast_source, "private partial fun readAstExpr(");
        assert!(ast_expr_body.contains(&format!(
            "tag == {}u8",
            fluent_bridge::ast_wire_tags::EXPR_INLINE
        )));
        assert!(ast_expr_body.contains(&format!(
            "tag == {}u8",
            fluent_bridge::ast_wire_tags::EXPR_SELECT
        )));
        assert!(ast_expr_body.contains(&format!(
            "keyTag == {}u8",
            fluent_bridge::ast_wire_tags::VARIANT_KEY_IDENTIFIER
        )));
        assert!(ast_expr_body.contains(&format!(
            "keyTag == {}u8",
            fluent_bridge::ast_wire_tags::VARIANT_KEY_NUMBER_LITERAL
        )));

        let ast_pattern_body =
            extract_clever_function_body(&lower_ast_source, "private partial fun readAstPattern(");
        assert!(ast_pattern_body.contains(&format!(
            "tag == {}u8",
            fluent_bridge::ast_wire_tags::PATTERN_ELEM_TEXT
        )));
        assert!(ast_pattern_body.contains(&format!(
            "tag == {}u8",
            fluent_bridge::ast_wire_tags::PATTERN_ELEM_PLACEABLE
        )));

        let ast_file_body =
            extract_clever_function_body(&lower_ast_source, "partial fun readAstFile(");
        assert!(ast_file_body.contains(&format!(
            "tag == {}u8",
            fluent_bridge::ast_wire_tags::ENTRY_MESSAGE
        )));
        assert!(ast_file_body.contains(&format!(
            "tag == {}u8",
            fluent_bridge::ast_wire_tags::ENTRY_TERM
        )));
    }

    #[test]
    fn wire_protocol_version_mismatch_is_rejected() {
        let mut legacy_input = vec![1u8];
        fluent_bridge::write_str(&mut legacy_input, "en");
        let trapped_legacy =
            std::panic::catch_unwind(|| call_clever(raw::i18nCompilerPing, &legacy_input));
        assert!(trapped_legacy.is_err(), "legacy wire v1 request must trap");

        let mut bad_input = vec![WIRE_PROTOCOL_VERSION.wrapping_add(1)];
        fluent_bridge::write_str(&mut bad_input, "en");
        let trapped = std::panic::catch_unwind(|| call_clever(raw::i18nCompilerPing, &bad_input));
        assert!(trapped.is_err(), "mismatched request version must trap");

        let bad_response = vec![WIRE_PROTOCOL_VERSION.wrapping_add(1), 1];
        let rejected = std::panic::catch_unwind(|| {
            let _ = WireReader::new_checked(&bad_response);
        });
        assert!(rejected.is_err(), "mismatched response version must panic");

        // Ensure compiler remains usable after version-mismatch trap.
        clever_compiler_ping_roundtrips_locale();
    }

    #[test]
    fn wire_decodes_enum_tag_select_losslessly() {
        let mut buffer = vec![WIRE_PROTOCOL_VERSION];
        fluent_bridge::write_u8(&mut buffer, 3); // ValidatedSelect::EnumTag
        fluent_bridge::write_u64(&mut buffer, 1);
        fluent_bridge::write_str(&mut buffer, "role");
        fluent_bridge::write_str(&mut buffer, "_p1");
        fluent_bridge::write_u32(&mut buffer, 2);
        // branch 0: tag 0 -> StaticText("Admin")
        buffer.extend_from_slice(&0u16.to_le_bytes());
        fluent_bridge::write_u8(&mut buffer, 0);
        fluent_bridge::write_str(&mut buffer, "Admin");
        // branch 1: tag 2 -> StaticText("Guest")
        buffer.extend_from_slice(&2u16.to_le_bytes());
        fluent_bridge::write_u8(&mut buffer, 0);
        fluent_bridge::write_str(&mut buffer, "Guest");
        // default -> StaticText("User")
        fluent_bridge::write_u8(&mut buffer, 0);
        fluent_bridge::write_str(&mut buffer, "User");

        let mut reader = WireReader::new_checked(&buffer);
        assert_eq!(
            reader.read_validated_select(),
            ValidatedSelect::EnumTag(ValidatedEnumTagSelect {
                parameter_index: 1,
                parameter_name: "role".to_owned(),
                parameter_clever_name: "_p1".to_owned(),
                branches: vec![
                    (0, ValidatedPattern::StaticText("Admin".to_owned())),
                    (2, ValidatedPattern::StaticText("Guest".to_owned())),
                ],
                default_branch: ValidatedPattern::StaticText("User".to_owned()),
            })
        );
    }

    /// 2 KiB of term text referenced 1,000 times: about 50 times more output than input.
    #[test]
    fn output_much_larger_than_input_is_returned_whole() {
        let text = "x".repeat(2048);
        let mut source = format!("-t = {text}\n");
        for i in 0..1000 {
            source.push_str(&format!("m-{i} = {{ -t }}{i}\n"));
        }
        let config_path = PathBuf::from("clever-i18n.toml");
        let config = Config::parse_str(
            "[i18n]\ndefault_locale = \"en\"\nlocales = [\"en\"]\nuse_isolating = false\n",
            Some(&config_path),
        )
        .expect("valid config");
        let loaded = LoadedProject {
            root_directory: PathBuf::new(),
            locale_graph: config
                .build_locale_graph(Some(&config_path))
                .expect("valid graph"),
            config,
            config_path,
            sources_by_locale: BTreeMap::from([(
                "en".to_owned(),
                vec![SourceFile {
                    path: PathBuf::from("en.ftl"),
                    content: source,
                }],
            )]),
        };

        let project = compile_project(&loaded).expect("valid project");
        assert_eq!(project.entries.len(), 1000);
        assert!(project.generated_code.len() > 2_000_000);
        assert!(project.generated_code.ends_with("}\n"));
        for (i, entry) in project.entries.iter().enumerate() {
            assert_eq!(
                entry.implementations["en"].pattern,
                ValidatedPattern::StaticText(format!("{text}{i}"))
            );
        }
    }

    /// `i18nLowerFtl` request for one term whose value nests placeables far past the stack limit.
    fn trapping_lower_request() -> Vec<u8> {
        let mut input = vec![WIRE_PROTOCOL_VERSION];
        fluent_bridge::write_bool(&mut input, false);
        fluent_bridge::write_str(&mut input, "");
        fluent_bridge::write_u32(&mut input, 0);
        fluent_bridge::write_u32(&mut input, 1);
        fluent_bridge::write_u8(&mut input, 1);
        fluent_bridge::write_str(&mut input, "t");
        fluent_bridge::write_u64(&mut input, 0);
        fluent_bridge::write_u64(&mut input, 0);
        fluent_bridge::write_u32(&mut input, 1);
        fluent_bridge::write_u8(&mut input, 1);
        input.extend([0u8, 6].repeat(1_000_000));
        input
    }

    #[test]
    fn trapped_call_leaves_the_compiler_usable() {
        let input = trapping_lower_request();
        let trapped = std::panic::catch_unwind(|| call_clever(raw::i18nLowerFtl, &input).len());
        assert!(trapped.is_err());
        clever_compiler_ping_roundtrips_locale();
    }

    /// A trap frees every live block, so it must wait until other threads drop their results.
    #[test]
    fn trap_waits_for_live_results_on_other_threads() {
        let mut ping = vec![WIRE_PROTOCOL_VERSION];
        fluent_bridge::write_str(&mut ping, "zh_hans_cn");
        let live = call_clever(raw::i18nCompilerPing, &ping);
        let before = live.to_vec();

        let trap = std::thread::spawn(|| {
            let input = trapping_lower_request();
            std::panic::catch_unwind(|| call_clever(raw::i18nLowerFtl, &input).len()).is_err()
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!trap.is_finished(), "trap ran while a result was live");
        assert_eq!(&*live, before);

        drop(live);
        assert!(trap.join().expect("trap thread"));
    }

    #[test]
    fn corrupt_wire_tags_trap_fail_fast() {
        let mut bad_ping = vec![WIRE_PROTOCOL_VERSION];
        fluent_bridge::write_str(&mut bad_ping, "en");
        fluent_bridge::write_u8(&mut bad_ping, 0xFF); // unexpected trailing byte
        let trapped_ping = std::panic::catch_unwind(|| call_clever(raw::i18nCompilerPing, &bad_ping));
        assert!(trapped_ping.is_err(), "trailing wire bytes must trap");

        let mut bad_ast = vec![WIRE_PROTOCOL_VERSION];
        fluent_bridge::write_bool(&mut bad_ast, false);
        fluent_bridge::write_str(&mut bad_ast, "a = x");
        fluent_bridge::write_u32(&mut bad_ast, 0);
        fluent_bridge::write_u32(&mut bad_ast, 1);
        fluent_bridge::write_u8(&mut bad_ast, 99); // unknown AstEntry tag
        let trapped_ast = std::panic::catch_unwind(|| call_clever(raw::i18nLowerFtl, &bad_ast));
        assert!(trapped_ast.is_err(), "unknown AST wire tag must trap");

        // Malformed LocaleGraph in i18nCompileProject (non-canonical tag `zh_hans`) must trap.
        let mut bad_graph = vec![WIRE_PROTOCOL_VERSION];
        fluent_bridge::write_bool(&mut bad_graph, false); // wantCode
        fluent_bridge::write_bool(&mut bad_graph, false); // wantProject
        fluent_bridge::write_bool(&mut bad_graph, false); // useIsolating
        fluent_bridge::write_u8(&mut bad_graph, 1); // MissingKeyPolicy::Fallback
        fluent_bridge::write_bool(&mut bad_graph, false); // hasPackage
        fluent_bridge::write_str(&mut bad_graph, "AppLocale"); // localeEnum
        fluent_bridge::write_bool(&mut bad_graph, false); // hasConfigurationPath
        fluent_bridge::write_u64(&mut bad_graph, 0); // defaultIndex
        fluent_bridge::write_u32(&mut bad_graph, 1); // localeCount
        fluent_bridge::write_str(&mut bad_graph, "zh_hans"); // non-canonical tag
        fluent_bridge::write_str(&mut bad_graph, "zh");
        fluent_bridge::write_str(&mut bad_graph, "Hans");
        fluent_bridge::write_str(&mut bad_graph, "");
        fluent_bridge::write_str(&mut bad_graph, "");
        fluent_bridge::write_u32(&mut bad_graph, 1); // chainCount
        fluent_bridge::write_u32(&mut bad_graph, 1); // chainLength
        fluent_bridge::write_u64(&mut bad_graph, 0);
        fluent_bridge::write_u32(&mut bad_graph, 0); // localeGroupCount
        let trapped_graph =
            std::panic::catch_unwind(|| call_clever(raw::i18nCompileProject, &bad_graph));
        assert!(
            trapped_graph.is_err(),
            "malformed LocaleGraph payload must trap"
        );

        // Ensure compiler remains usable after wire traps.
        clever_compiler_ping_roundtrips_locale();
    }
}
