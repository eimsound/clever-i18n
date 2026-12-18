use std::fmt;
use std::path::PathBuf;

/// Structured diagnostic error codes (`E1xxx`..`E5xxx`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagCode {
    // E1xxx: Configuration & file discovery
    /// Configuration file IO, syntax, or schema error (including unknown fields).
    E1001,
    /// Invalid BCP-47 locale tag or duplicate canonical locale in config.
    E1002,
    /// `default_locale` is not present in `locales` (or `locales` is empty).
    E1003,
    /// Fallback graph contains a cycle, invalid root fallback, or references an unknown locale.
    E1004,
    /// Missing, empty, unreadable, or conflicting `.ftl` resource files for a configured locale.
    E1005,

    // E2xxx: `.ftl` syntax & Phase 1/2/3 feature gates
    /// Fluent syntax error reported by `fluent-syntax`.
    E2001,
    /// Phase 1 gate: parameterized or dynamic term construct (`-term(arg: "val")`, `$var`/`Select` in term) (Phase 2).
    E2101,
    /// Phase 1 gate: term attribute reference `-term.attr` (Phase 2).
    E2102,
    /// Phase 1 gate: message or message-attribute reference `{ other }` / `{ other.attr }` (Phase 2).
    E2103,
    /// Phase 1 gate: nested select expression inside a variant pattern (Phase 2).
    E2104,
    /// Phase 1 gate: non-variable select expression selector (Phase 2).
    E2105,
    /// Unsupported or unknown Fluent function call (only built-in `NUMBER(...)` and `DATETIME(...)` are supported).
    E2201,

    // E3xxx: Semantics & reference resolution
    /// Unknown term reference.
    E3001,
    /// Cyclic reference detected.
    E3002,
    /// Missing or multiple default variant (`*`) in a select expression.
    E3003,
    /// Duplicate message ID, term ID, attribute ID, or variant key.
    E3004,
    /// Invalid or duplicate `# @param` / `# @plural` annotation directive.
    E3005,
    /// Invalid or missing term call argument (positional, non-literal, duplicate named arg, or unbound term variable).
    E3006,
    /// Maximum select nesting or compile-time expansion depth exceeded, or more than 100 placeables
    /// (Fluent's `MAX_PLACEABLES`) written by one message.
    E3007,
    /// Invalid built-in function call arguments or options in `NUMBER(...)` / `DATETIME(...)`.
    E3008,

    // E4xxx: Cross-locale completeness & typing
    /// Missing translation key or attribute under strict policy.
    E4001,
    /// Orphan key or attribute in a non-default locale not present in `default_locale`.
    E4002,
    /// Parameter set mismatch across locales.
    E4003,
    /// Parameter type conflict within or across locales.
    E4004,
    /// Unknown CLDR plural category key.
    E4005,

    // E5xxx: Codegen & CleverLang naming
    /// CleverLang identifier collision between generated symbols.
    E5001,
    /// Collision with a CleverLang reserved keyword that cannot be disambiguated.
    E5002,
}

impl DiagCode {
    /// Returns the canonical string identifier (e.g. `"E2101"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::E1001 => "E1001",
            Self::E1002 => "E1002",
            Self::E1003 => "E1003",
            Self::E1004 => "E1004",
            Self::E1005 => "E1005",
            Self::E2001 => "E2001",
            Self::E2101 => "E2101",
            Self::E2102 => "E2102",
            Self::E2103 => "E2103",
            Self::E2104 => "E2104",
            Self::E2105 => "E2105",
            Self::E2201 => "E2201",
            Self::E3001 => "E3001",
            Self::E3002 => "E3002",
            Self::E3003 => "E3003",
            Self::E3004 => "E3004",
            Self::E3005 => "E3005",
            Self::E3006 => "E3006",
            Self::E3007 => "E3007",
            Self::E3008 => "E3008",
            Self::E4001 => "E4001",
            Self::E4002 => "E4002",
            Self::E4003 => "E4003",
            Self::E4004 => "E4004",
            Self::E4005 => "E4005",
            Self::E5001 => "E5001",
            Self::E5002 => "E5002",
        }
    }
}

impl fmt::Display for DiagCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Severity level of a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Source byte range and 1-based line/column position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceSpan {
    /// Inclusive 0-based byte offset in the source text.
    pub start: usize,
    /// Exclusive 0-based byte offset in the source text.
    pub end: usize,
    /// 1-based line number of `start`.
    pub line: usize,
    /// 1-based Unicode scalar column of `start` on `line`.
    pub column: usize,
}

impl SourceSpan {
    /// Computes a [`SourceSpan`] from byte offsets within `source`.
    ///
    /// Offsets are safely clamped to `source.len()` and snapped down to valid UTF-8
    /// char boundaries if needed.
    pub fn from_offset(source: &str, start: usize, end: usize) -> Self {
        let mut clamped_start = start.min(source.len());
        while clamped_start > 0 && !source.is_char_boundary(clamped_start) {
            clamped_start -= 1;
        }

        let mut clamped_end = end.max(clamped_start).min(source.len());
        while clamped_end > clamped_start && !source.is_char_boundary(clamped_end) {
            clamped_end -= 1;
        }

        let prefix = &source[..clamped_start];
        let mut line = 1usize;
        let mut last_newline = 0usize;
        for (index, byte) in prefix.bytes().enumerate() {
            if byte == b'\n' {
                line += 1;
                last_newline = index + 1;
            }
        }
        let column = prefix[last_newline..].chars().count() + 1;

        Self {
            start: clamped_start,
            end: clamped_end,
            line,
            column,
        }
    }

    /// Creates a zero-width span at a single byte offset.
    pub fn point(source: &str, offset: usize) -> Self {
        Self::from_offset(source, offset, offset)
    }

    /// Merges two spans from the same source file into a span covering both.
    pub fn merge(self, other: Self) -> Self {
        if self.start <= other.start {
            Self {
                start: self.start,
                end: self.end.max(other.end),
                line: self.line,
                column: self.column,
            }
        } else {
            Self {
                start: other.start,
                end: self.end.max(other.end),
                line: other.line,
                column: other.column,
            }
        }
    }
}

/// A single structured compiler/validator diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: DiagCode,
    pub severity: Severity,
    pub file: Option<PathBuf>,
    pub span: Option<SourceSpan>,
    pub message: String,
    pub help: Option<String>,
}

impl Diagnostic {
    /// Creates an error diagnostic.
    pub fn error(code: DiagCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            file: None,
            span: None,
            message: message.into(),
            help: None,
        }
    }

    /// Creates a warning diagnostic.
    pub fn warning(code: DiagCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            file: None,
            span: None,
            message: message.into(),
            help: None,
        }
    }

    /// Attaches a source file path.
    pub fn with_file(mut self, file: impl Into<PathBuf>) -> Self {
        self.file = Some(file.into());
        self
    }

    /// Attaches an optional source file path.
    pub fn with_opt_file(mut self, file: Option<PathBuf>) -> Self {
        self.file = file;
        self
    }

    /// Attaches a source span.
    pub fn with_span(mut self, span: SourceSpan) -> Self {
        self.span = Some(span);
        self
    }

    /// Attaches an optional source span.
    pub fn with_opt_span(mut self, span: Option<SourceSpan>) -> Self {
        self.span = span;
        self
    }

    /// Attaches an actionable help message.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Renders this diagnostic in human-readable terminal format.
    pub fn render(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}[{}]: {}",
            self.severity, self.code, self.message
        )?;

        match (&self.file, self.span) {
            (Some(file), Some(span)) => {
                write!(
                    formatter,
                    "\n  --> {}:{}:{}",
                    file.display(),
                    span.line,
                    span.column
                )?;
            }
            (Some(file), None) => {
                write!(formatter, "\n  --> {}", file.display())?;
            }
            (None, Some(span)) => {
                write!(formatter, "\n  --> <input>:{}:{}", span.line, span.column)?;
            }
            (None, None) => {}
        }

        if let Some(help) = &self.help {
            write!(formatter, "\n  help: {help}")?;
        }

        Ok(())
    }
}

/// Collector for diagnostics accumulated during config loading, parsing, validation, or codegen.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Diagnostics {
    items: Vec<Diagnostic>,
}

impl Diagnostics {
    /// Creates an empty diagnostic collector.
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// Appends a diagnostic.
    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.items.push(diagnostic);
    }

    /// Appends multiple diagnostics.
    pub fn extend(&mut self, items: impl IntoIterator<Item = Diagnostic>) {
        self.items.extend(items);
    }

    /// Returns `true` if at least one diagnostic has [`Severity::Error`].
    pub fn has_errors(&self) -> bool {
        self.items
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    /// Iterates over all error diagnostics.
    pub fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.items
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
    }

    /// Iterates over all warning diagnostics.
    pub fn warnings(&self) -> impl Iterator<Item = &Diagnostic> {
        self.items
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Warning)
    }

    /// Returns `true` if no diagnostics were recorded.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns total number of diagnostics.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns all diagnostics as a slice.
    pub fn as_slice(&self) -> &[Diagnostic] {
        &self.items
    }

    /// Iterates over all diagnostics in insertion order.
    pub fn iter(&self) -> std::slice::Iter<'_, Diagnostic> {
        self.items.iter()
    }

    /// Consumes the collector and returns the underlying vector.
    pub fn into_vec(self) -> Vec<Diagnostic> {
        self.items
    }

    /// Renders all diagnostics separated by blank lines.
    pub fn render_all(&self) -> String {
        self.items
            .iter()
            .map(Diagnostic::render)
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

impl IntoIterator for Diagnostics {
    type Item = Diagnostic;
    type IntoIter = std::vec::IntoIter<Diagnostic>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

impl<'a> IntoIterator for &'a Diagnostics {
    type Item = &'a Diagnostic;
    type IntoIter = std::slice::Iter<'a, Diagnostic>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

impl fmt::Display for Diagnostics {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.render_all())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_span_computes_line_and_unicode_column() {
        let source = "line1\n你好 world\nthird";
        // "line1\n" = 6 bytes; "你好 " = 3 + 3 + 1 = 7 bytes -> "world" starts at byte 13
        let span = SourceSpan::from_offset(source, 13, 18);
        assert_eq!(span.start, 13);
        assert_eq!(span.end, 18);
        assert_eq!(span.line, 2);
        // '你' (col 1), '好' (col 2), ' ' (col 3), 'w' (col 4)
        assert_eq!(span.column, 4);
    }

    #[test]
    fn source_span_clamps_out_of_bounds_and_mid_char() {
        let source = "你好";
        // byte 1 is inside '你' (bytes 0..3)
        let span = SourceSpan::from_offset(source, 1, 999);
        assert_eq!(span.start, 0);
        assert_eq!(span.end, source.len());
        assert_eq!(span.line, 1);
        assert_eq!(span.column, 1);
    }

    #[test]
    fn diagnostic_renders_clean_terminal_format() {
        let source = "hello = { -brand(case: \"acc\") }\n";
        let span = SourceSpan::from_offset(source, 10, 29);
        let diagnostic = Diagnostic::error(
            DiagCode::E2101,
            "parameterized term call `-brand(...)` is not supported in Phase 1",
        )
        .with_file("locales/en/main.ftl")
        .with_span(span)
        .with_help("use a parameterless term `-brand` in Phase 1");

        let rendered = diagnostic.render();
        assert_eq!(
            rendered,
            "error[E2101]: parameterized term call `-brand(...)` is not supported in Phase 1\n  --> locales/en/main.ftl:1:11\n  help: use a parameterless term `-brand` in Phase 1"
        );
    }

    #[test]
    fn source_span_handles_crlf_and_multibyte_utf8() {
        // Arabic (2-byte UTF-8), Emoji (4-byte UTF-8), CJK (3-byte UTF-8) with CRLF line endings
        let source = "first\r\nمرحبا 🚀!\r\n你好 world\r\n";

        let rocket_offset = source.find('🚀').unwrap();
        let rocket_span =
            SourceSpan::from_offset(source, rocket_offset, rocket_offset + '🚀'.len_utf8());
        assert_eq!(rocket_span.line, 2);
        // 'م'(1) 'ر'(2) 'ح'(3) 'ب'(4) 'ا'(5) ' '(6) '🚀'(7)
        assert_eq!(rocket_span.column, 7);

        let bang_offset = source.find('!').unwrap();
        let bang_span = SourceSpan::from_offset(source, bang_offset, bang_offset + 1);
        assert_eq!(bang_span.line, 2);
        assert_eq!(bang_span.column, 8);

        let world_offset = source.find("world").unwrap();
        let world_span = SourceSpan::from_offset(source, world_offset, world_offset + 5);
        assert_eq!(world_span.line, 3);
        // '你'(1) '好'(2) ' '(3) 'w'(4)
        assert_eq!(world_span.column, 4);
    }

    #[test]
    fn diagnostics_collector_tracks_errors_and_warnings() {
        let mut diagnostics = Diagnostics::new();
        assert!(diagnostics.is_empty());
        assert!(!diagnostics.has_errors());

        diagnostics.push(Diagnostic::warning(DiagCode::E3005, "minor note"));
        assert!(!diagnostics.is_empty());
        assert!(!diagnostics.has_errors());
        assert_eq!(diagnostics.errors().count(), 0);
        assert_eq!(diagnostics.warnings().count(), 1);

        diagnostics.push(Diagnostic::error(DiagCode::E1003, "missing default"));
        assert!(diagnostics.has_errors());
        assert_eq!(diagnostics.errors().count(), 1);
        assert_eq!(diagnostics.len(), 2);
    }

    #[test]
    fn phase2_and_phase3_diagnostic_codes_format_as_expected() {
        assert_eq!(DiagCode::E3006.as_str(), "E3006");
        assert_eq!(DiagCode::E3006.to_string(), "E3006");
        assert_eq!(DiagCode::E3007.as_str(), "E3007");
        assert_eq!(DiagCode::E3007.to_string(), "E3007");
        assert_eq!(DiagCode::E3008.as_str(), "E3008");
        assert_eq!(DiagCode::E3008.to_string(), "E3008");
    }
}
