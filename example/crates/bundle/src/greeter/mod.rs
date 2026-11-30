//! Greeting and salutation formatting utilities.

#![deny(missing_docs)]

/// Formats a friendly greeting for the given name.
///
/// If `name` is empty or whitespace-only, defaults to `"stranger"`.
///
/// # Examples
///
/// ```
/// assert_eq!(bundle::greeter::greet("World"), "Hello, World!");
/// assert_eq!(bundle::greeter::greet("  "), "Hello, stranger!");
/// ```
#[must_use]
pub fn greet(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        "Hello, stranger!".to_string()
    } else {
        format!("Hello, {trimmed}!")
    }
}

/// Formats a farewell message for the given name.
///
/// If `name` is empty or whitespace-only, defaults to `"stranger"`.
///
/// # Examples
///
/// ```
/// assert_eq!(bundle::greeter::farewell("World"), "Goodbye, World!");
/// assert_eq!(bundle::greeter::farewell(""), "Goodbye, stranger!");
/// ```
#[must_use]
pub fn farewell(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        "Goodbye, stranger!".to_string()
    } else {
        format!("Goodbye, {trimmed}!")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_greet_normal() {
        assert_eq!(greet("World"), "Hello, World!");
    }

    #[test]
    fn test_greet_trims_whitespace() {
        assert_eq!(greet("  Alice  "), "Hello, Alice!");
    }

    #[test]
    fn test_greet_empty_or_whitespace() {
        assert_eq!(greet(""), "Hello, stranger!");
        assert_eq!(greet("   \t\n "), "Hello, stranger!");
    }

    #[test]
    fn test_greet_unicode() {
        assert_eq!(greet("世界"), "Hello, 世界!");
    }

    #[test]
    fn test_farewell_normal() {
        assert_eq!(farewell("World"), "Goodbye, World!");
    }

    #[test]
    fn test_farewell_trims_whitespace() {
        assert_eq!(farewell("  Bob "), "Goodbye, Bob!");
    }

    #[test]
    fn test_farewell_empty() {
        assert_eq!(farewell(""), "Goodbye, stranger!");
    }
}
