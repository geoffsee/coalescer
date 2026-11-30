//! String transformation and formatting helpers.

#![deny(missing_docs)]

/// Reverses a string by Unicode scalar values.
///
/// # Examples
///
/// ```
/// assert_eq!(bundle::text_utils::reverse("coalescer"), "recselaoc");
/// assert_eq!(bundle::text_utils::reverse(""), "");
/// ```
#[must_use]
pub fn reverse(input: &str) -> String {
    input.chars().rev().collect()
}

/// Converts a string into a lowercase, hyphen-separated URL slug.
///
/// Non-alphanumeric characters within words are stripped, and empty segments
/// are omitted.
///
/// # Examples
///
/// ```
/// assert_eq!(bundle::text_utils::slugify("Hello, World! 2026"), "hello-world-2026");
/// assert_eq!(bundle::text_utils::slugify("   !!!   "), "");
/// ```
#[must_use]
pub fn slugify(input: &str) -> String {
    input
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_lowercase()
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reverse_ascii() {
        assert_eq!(reverse("coalescer"), "recselaoc");
    }

    #[test]
    fn test_reverse_empty_and_unicode() {
        assert_eq!(reverse(""), "");
        assert_eq!(reverse("🦀rust"), "tsur🦀");
    }

    #[test]
    fn test_slugify_basic() {
        assert_eq!(slugify("Hello, World! 2026"), "hello-world-2026");
    }

    #[test]
    fn test_slugify_extra_whitespace_and_punctuation() {
        assert_eq!(slugify("  Multiple   Spaces!! "), "multiple-spaces");
        assert_eq!(slugify("---!!!---"), "");
        assert_eq!(slugify(""), "");
    }
}
