use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use crate::diagnostics::Diagnostics;
use crate::ffi;

/// Text direction for a BCP-47 locale (computed by `i18n.Locale.direction()` in Clever).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextDirection {
    Ltr,
    Rtl,
}

impl TextDirection {
    pub const fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
        }
    }
}

impl fmt::Display for TextDirection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Canonicalized BCP-47 locale tag decoded from Clever (`i18n.Locale`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocaleTag {
    /// Canonical BCP-47 string (e.g. `"zh-Hant-TW"`).
    pub tag: String,
    /// Primary language subtag (lowercase, e.g. `"en"`, `"zh"`).
    pub language: String,
    /// Optional script subtag (Titlecase, e.g. `"Hans"`, `"Hant"`).
    pub script: Option<String>,
    /// Optional region subtag (uppercase / 3-digit, e.g. `"US"`, `"TW"`, `"419"`).
    pub region: Option<String>,
    /// Optional variant subtag(s) (lowercase).
    pub variant: Option<String>,
    /// Text writing direction computed by Clever's `i18n.Locale.direction()`.
    pub direction: TextDirection,
}

impl LocaleTag {
    pub fn to_canonical_string(&self) -> String {
        self.tag.clone()
    }

    pub const fn direction(&self) -> TextDirection {
        self.direction
    }
}

impl fmt::Display for LocaleTag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.tag)
    }
}

/// Validated locale set and fallback graph built by Clever (`i18n.compiler.buildLocaleGraph`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleGraph {
    default_index: usize,
    locales: Vec<LocaleTag>,
    index_by_tag: BTreeMap<String, usize>,
    fallback_chains: Vec<Vec<usize>>,
}

impl LocaleGraph {
    pub(crate) fn from_wire(
        default_index: usize,
        locales: Vec<LocaleTag>,
        fallback_chains: Vec<Vec<usize>>,
    ) -> Self {
        let mut index_by_tag = BTreeMap::new();
        for (index, locale) in locales.iter().enumerate() {
            index_by_tag.insert(locale.tag.clone(), index);
        }
        Self {
            default_index,
            locales,
            index_by_tag,
            fallback_chains,
        }
    }

    /// Parses and validates configured locales, `default_locale`, and `[fallbacks]` via Clever.
    pub fn build(
        default_locale_raw: &str,
        locales_raw: &[String],
        custom_fallbacks_raw: &BTreeMap<String, Vec<String>>,
        config_file: Option<&Path>,
    ) -> Result<Self, Diagnostics> {
        ffi::build_locale_graph(
            default_locale_raw,
            locales_raw,
            custom_fallbacks_raw,
            config_file,
        )
    }

    pub(crate) fn default_index(&self) -> usize {
        self.default_index
    }

    pub(crate) fn fallback_chains(&self) -> &[Vec<usize>] {
        &self.fallback_chains
    }

    pub fn default_locale(&self) -> &LocaleTag {
        &self.locales[self.default_index]
    }

    pub fn locales(&self) -> &[LocaleTag] {
        &self.locales
    }

    pub fn contains(&self, canonical_tag: &str) -> bool {
        self.index_by_tag.contains_key(canonical_tag)
    }

    pub fn get(&self, canonical_tag: &str) -> Option<&LocaleTag> {
        self.index_by_tag
            .get(canonical_tag)
            .map(|&index| &self.locales[index])
    }

    pub fn fallback_chain(&self, canonical_tag: &str) -> Option<Vec<&LocaleTag>> {
        let &index = self.index_by_tag.get(canonical_tag)?;
        Some(
            self.fallback_chains[index]
                .iter()
                .map(|&chain_index| &self.locales[chain_index])
                .collect(),
        )
    }

    pub fn fallback_tags(&self, canonical_tag: &str) -> Option<Vec<String>> {
        let &index = self.index_by_tag.get(canonical_tag)?;
        Some(
            self.fallback_chains[index]
                .iter()
                .map(|&chain_index| self.locales[chain_index].tag.clone())
                .collect(),
        )
    }
}
