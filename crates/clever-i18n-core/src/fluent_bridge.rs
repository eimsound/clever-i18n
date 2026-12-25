//! Thin `fluent-syntax` AST wire encoder.
//!
//! Calls the mature `fluent-syntax` parser + Unicode unescaper and serializes the resulting
//! AST (and any syntax errors) into the compact little-endian binary wire format read by
//! `compiler/src/lower_ast.clvr` (`readAstFile`). Zero business logic lives here.

use std::ops::{Deref, Range};
use std::path::Path;

use fluent_syntax::ast;
use fluent_syntax::parser as fluent_parser;
use fluent_syntax::unicode::unescape_unicode_to_string;

/// Wire tags shared with `compiler/src/lower_ast.clvr` (verified by cross-language parity test).
pub(crate) mod ast_wire_tags {
    pub(crate) const INLINE_STRING_LITERAL: u8 = 0;
    pub(crate) const INLINE_NUMBER_LITERAL: u8 = 1;
    pub(crate) const INLINE_VARIABLE_REF: u8 = 2;
    pub(crate) const INLINE_TERM_REF: u8 = 3;
    pub(crate) const INLINE_MESSAGE_REF: u8 = 4;
    pub(crate) const INLINE_FUNCTION_REF: u8 = 5;
    pub(crate) const INLINE_PLACEABLE: u8 = 6;

    pub(crate) const EXPR_INLINE: u8 = 0;
    pub(crate) const EXPR_SELECT: u8 = 1;

    pub(crate) const VARIANT_KEY_IDENTIFIER: u8 = 0;
    pub(crate) const VARIANT_KEY_NUMBER_LITERAL: u8 = 1;

    pub(crate) const PATTERN_ELEM_TEXT: u8 = 0;
    pub(crate) const PATTERN_ELEM_PLACEABLE: u8 = 1;

    pub(crate) const ERROR_KIND_OTHER: u8 = 0;
    pub(crate) const ERROR_KIND_DUPLICATED_NAMED_ARG: u8 = 1;
    pub(crate) const ERROR_KIND_EXPECTED_LITERAL: u8 = 2;
    pub(crate) const ERROR_KIND_POSITIONAL_FOLLOWS_NAMED: u8 = 3;

    pub(crate) const ENTRY_MESSAGE: u8 = 0;
    pub(crate) const ENTRY_TERM: u8 = 1;
}

/// Borrowed `.ftl` slice handed to `fluent-syntax`.
///
/// On a malformed `\u`/`\U` escape the parser slices one byte past the last hex digit, which
/// panics on plain `&str` when a multi-byte character follows. Extending the end to the next
/// character boundary lets it report the syntax error instead.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct FtlSlice<'s>(pub(crate) &'s str);

impl AsRef<str> for FtlSlice<'_> {
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl Deref for FtlSlice<'_> {
    type Target = str;

    fn deref(&self) -> &str {
        self.0
    }
}

impl<'s> fluent_parser::Slice<'s> for FtlSlice<'s> {
    fn slice(&self, range: Range<usize>) -> Self {
        let mut end = range.end;
        while !self.0.is_char_boundary(end) && end < self.0.len() {
            end += 1;
        }
        Self(&self.0[range.start..end])
    }

    fn trim(&mut self) {
        fluent_parser::Slice::trim(&mut self.0);
    }
}

pub(crate) fn write_u8(output: &mut Vec<u8>, value: u8) {
    output.push(value);
}

pub(crate) fn write_bool(output: &mut Vec<u8>, value: bool) {
    output.push(u8::from(value));
}

pub(crate) fn write_u32(output: &mut Vec<u8>, value: u32) {
    output.extend_from_slice(&value.to_le_bytes());
}

pub(crate) fn write_u64(output: &mut Vec<u8>, value: u64) {
    output.extend_from_slice(&value.to_le_bytes());
}

pub(crate) fn write_str(output: &mut Vec<u8>, value: &str) {
    write_u32(
        output,
        u32::try_from(value.len()).expect("string length fits u32"),
    );
    output.extend_from_slice(value.as_bytes());
}

pub(crate) fn write_str_list(output: &mut Vec<u8>, items: &[String]) {
    write_u32(
        output,
        u32::try_from(items.len()).expect("list length fits u32"),
    );
    for item in items {
        write_str(output, item);
    }
}

/// Writes `slice` as its byte range in `source`, which every slice in the AST borrows from.
fn write_slice(output: &mut Vec<u8>, source: &str, slice: &str) {
    let start = (slice.as_ptr() as usize).wrapping_sub(source.as_ptr() as usize);
    let end = start.wrapping_add(slice.len());
    assert!(
        start <= end && end <= source.len(),
        "AST slice must borrow from the source"
    );
    write_u32(
        output,
        u32::try_from(start).expect("source offset fits u32"),
    );
    write_u32(output, u32::try_from(end).expect("source offset fits u32"));
}

fn write_call_args(output: &mut Vec<u8>, source: &str, arguments: &ast::CallArguments<FtlSlice>) {
    write_u32(
        output,
        u32::try_from(arguments.positional.len()).expect("positional count fits u32"),
    );
    for positional in &arguments.positional {
        write_inline_expr(output, source, positional);
    }
    write_u32(
        output,
        u32::try_from(arguments.named.len()).expect("named count fits u32"),
    );
    for named in &arguments.named {
        write_slice(output, source, &named.name.name);
        write_inline_expr(output, source, &named.value);
    }
}

fn write_inline_expr(
    output: &mut Vec<u8>,
    source: &str,
    expression: &ast::InlineExpression<FtlSlice>,
) {
    match expression {
        ast::InlineExpression::StringLiteral { value } => {
            write_u8(output, ast_wire_tags::INLINE_STRING_LITERAL);
            write_slice(output, source, value);
            let unescaped = unescape_unicode_to_string(value);
            write_str(output, &unescaped);
        }
        ast::InlineExpression::NumberLiteral { value } => {
            write_u8(output, ast_wire_tags::INLINE_NUMBER_LITERAL);
            write_slice(output, source, value);
        }
        ast::InlineExpression::VariableReference { id } => {
            write_u8(output, ast_wire_tags::INLINE_VARIABLE_REF);
            write_slice(output, source, &id.name);
        }
        ast::InlineExpression::TermReference {
            id,
            attribute,
            arguments,
        } => {
            write_u8(output, ast_wire_tags::INLINE_TERM_REF);
            write_slice(output, source, &id.name);
            write_bool(output, attribute.is_some());
            if let Some(attribute) = attribute {
                write_slice(output, source, &attribute.name);
            }
            write_bool(output, arguments.is_some());
            if let Some(arguments) = arguments {
                write_call_args(output, source, arguments);
            }
        }
        ast::InlineExpression::MessageReference { id, attribute } => {
            write_u8(output, ast_wire_tags::INLINE_MESSAGE_REF);
            write_slice(output, source, &id.name);
            write_bool(output, attribute.is_some());
            if let Some(attribute) = attribute {
                write_slice(output, source, &attribute.name);
            }
        }
        ast::InlineExpression::FunctionReference { id, arguments } => {
            write_u8(output, ast_wire_tags::INLINE_FUNCTION_REF);
            write_slice(output, source, &id.name);
            write_call_args(output, source, arguments);
        }
        ast::InlineExpression::Placeable { expression } => {
            write_u8(output, ast_wire_tags::INLINE_PLACEABLE);
            write_expr(output, source, expression);
        }
    }
}

fn write_expr(output: &mut Vec<u8>, source: &str, expression: &ast::Expression<FtlSlice>) {
    match expression {
        ast::Expression::Inline(inline) => {
            write_u8(output, ast_wire_tags::EXPR_INLINE);
            write_inline_expr(output, source, inline);
        }
        ast::Expression::Select { selector, variants } => {
            write_u8(output, ast_wire_tags::EXPR_SELECT);
            write_inline_expr(output, source, selector);
            write_u32(
                output,
                u32::try_from(variants.len()).expect("variant count fits u32"),
            );
            for variant in variants {
                match &variant.key {
                    ast::VariantKey::Identifier { name } => {
                        write_u8(output, ast_wire_tags::VARIANT_KEY_IDENTIFIER);
                        write_slice(output, source, name);
                    }
                    ast::VariantKey::NumberLiteral { value } => {
                        write_u8(output, ast_wire_tags::VARIANT_KEY_NUMBER_LITERAL);
                        write_slice(output, source, value);
                    }
                }
                write_pattern(output, source, &variant.value);
                write_bool(output, variant.default);
            }
        }
    }
}

fn write_pattern(output: &mut Vec<u8>, source: &str, pattern: &ast::Pattern<FtlSlice>) {
    write_u32(
        output,
        u32::try_from(pattern.elements.len()).expect("pattern elements count fits u32"),
    );
    for element in &pattern.elements {
        match element {
            ast::PatternElement::TextElement { value } => {
                write_u8(output, ast_wire_tags::PATTERN_ELEM_TEXT);
                write_slice(output, source, value);
            }
            ast::PatternElement::Placeable { expression } => {
                write_u8(output, ast_wire_tags::PATTERN_ELEM_PLACEABLE);
                write_expr(output, source, expression);
            }
        }
    }
}

fn write_attributes(output: &mut Vec<u8>, source: &str, attributes: &[ast::Attribute<FtlSlice>]) {
    write_u32(
        output,
        u32::try_from(attributes.len()).expect("attribute count fits u32"),
    );
    for attribute in attributes {
        write_slice(output, source, &attribute.id.name);
        write_pattern(output, source, &attribute.value);
    }
}

/// Parses `source` with `fluent-syntax`, appends the serialized `AstFile` to `output`, and returns
/// whether the parser reported any syntax errors.
pub(crate) fn encode_ast_file(output: &mut Vec<u8>, source: &str, file: Option<&Path>) -> bool {
    let (resource, errors) = match fluent_parser::parse(FtlSlice(source)) {
        Ok(resource) => (resource, Vec::new()),
        Err((partial, errors)) => (partial, errors),
    };
    let has_errors = !errors.is_empty();

    write_bool(output, file.is_some());
    if let Some(path) = file {
        write_str(output, &path.to_string_lossy());
    }
    write_str(output, source);

    write_u32(
        output,
        u32::try_from(errors.len()).expect("error count fits u32"),
    );
    for error in &errors {
        let (kind, duplicate_name): (u8, &str) = match &error.kind {
            fluent_parser::ErrorKind::DuplicatedNamedArgument(name) => (
                ast_wire_tags::ERROR_KIND_DUPLICATED_NAMED_ARG,
                name.as_str(),
            ),
            fluent_parser::ErrorKind::ExpectedLiteral => {
                (ast_wire_tags::ERROR_KIND_EXPECTED_LITERAL, "")
            }
            fluent_parser::ErrorKind::PositionalArgumentFollowsNamed => {
                (ast_wire_tags::ERROR_KIND_POSITIONAL_FOLLOWS_NAMED, "")
            }
            _ => (ast_wire_tags::ERROR_KIND_OTHER, ""),
        };
        write_u8(output, kind);
        write_str(output, duplicate_name);
        write_str(output, &error.kind.to_string());
        write_u64(
            output,
            u64::try_from(error.pos.start).expect("error start offset fits u64"),
        );
        write_u64(
            output,
            u64::try_from(error.pos.end).expect("error end offset fits u64"),
        );
    }

    let entry_count = resource
        .body
        .iter()
        .filter(|entry| matches!(entry, ast::Entry::Message(_) | ast::Entry::Term(_)))
        .count();
    write_u32(
        output,
        u32::try_from(entry_count).expect("entry count fits u32"),
    );
    for entry in &resource.body {
        match entry {
            ast::Entry::Message(message) => {
                write_u8(output, ast_wire_tags::ENTRY_MESSAGE);
                write_slice(output, source, &message.id.name);
                let comment_lines: &[FtlSlice] = message
                    .comment
                    .as_ref()
                    .map(|comment| comment.content.as_slice())
                    .unwrap_or(&[]);
                write_u32(
                    output,
                    u32::try_from(comment_lines.len()).expect("comment line count fits u32"),
                );
                for line in comment_lines {
                    write_slice(output, source, line);
                }
                write_bool(output, message.value.is_some());
                if let Some(value_pattern) = &message.value {
                    write_pattern(output, source, value_pattern);
                }
                write_attributes(output, source, &message.attributes);
            }
            ast::Entry::Term(term) => {
                write_u8(output, ast_wire_tags::ENTRY_TERM);
                write_slice(output, source, &term.id.name);
                write_pattern(output, source, &term.value);
                write_attributes(output, source, &term.attributes);
            }
            _ => {}
        }
    }
    has_errors
}

#[cfg(test)]
mod tests {
    use super::{write_slice, write_u32};
    use crate::parser::parse_ftl;

    #[test]
    fn slices_are_encoded_as_source_ranges() {
        let source = "é = x";
        let mut output = Vec::new();
        for range in [0..2, 5..6, 6..6] {
            write_slice(&mut output, source, &source[range]);
        }
        let mut expected = Vec::new();
        for offset in [0, 2, 5, 6, 6, 6] {
            write_u32(&mut expected, offset);
        }
        assert_eq!(output, expected);
    }

    #[test]
    fn malformed_unicode_escape_before_multibyte_char_is_a_syntax_error() {
        for body in [
            r#"\uж"#,
            r#"\u00你0"#,
            r#"\uD83D\uDE0😀2"#,
            r#"\Uж"#,
            r#"\U01F60é"#,
        ] {
            let source = format!("ok = fine\nbad = {{ \"{body}\" }}\n");
            let diagnostics = parse_ftl(&source, None).expect_err(body).into_vec();
            assert_eq!(diagnostics.len(), 1, "{body}: {diagnostics:?}");
            assert_eq!(diagnostics[0].code.as_str(), "E2001", "{body}");
            assert_eq!(diagnostics[0].span.map(|span| span.line), Some(2), "{body}");
        }
    }

    #[test]
    fn well_formed_unicode_escapes_next_to_multibyte_chars_still_parse() {
        parse_ftl("a = { \"\\u0416ж\\U01F600你\" }\n", None).expect("valid escapes");
    }

    /// About 2.5 MiB of `.ftl`, well past what fits the default 64 MiB Clever heap.
    #[test]
    fn large_source_does_not_exhaust_the_compiler_heap() {
        let mut source = String::new();
        for i in 0..20_000 {
            source.push_str(&format!(
                "msg-{i} = Hello {{ $name }}: {{ $count ->\n    [one] one thing {i}\n   *[other] {{ $count }} things {i}\n}}\n\n"
            ));
        }
        let resource = parse_ftl(&source, None).expect("large source should compile");
        assert_eq!(resource.messages.len(), 20_000);
    }
}
