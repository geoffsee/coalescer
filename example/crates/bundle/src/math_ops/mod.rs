//! Basic arithmetic and number utilities.

#![deny(missing_docs)]

/// Adds two signed 64-bit integers.
///
/// # Examples
///
/// ```
/// assert_eq!(bundle::math_ops::add(2, 3), 5);
/// assert_eq!(bundle::math_ops::add(-4, 4), 0);
/// ```
#[must_use]
pub const fn add(a: i64, b: i64) -> i64 {
    a + b
}

/// Multiplies two signed 64-bit integers.
///
/// # Examples
///
/// ```
/// assert_eq!(bundle::math_ops::multiply(6, 7), 42);
/// ```
#[must_use]
pub const fn multiply(a: i64, b: i64) -> i64 {
    a * b
}

/// Computes the factorial of `n`, returning `None` on `u64` overflow (`n > 20`).
///
/// # Examples
///
/// ```
/// assert_eq!(bundle::math_ops::factorial(0), Some(1));
/// assert_eq!(bundle::math_ops::factorial(5), Some(120));
/// assert_eq!(bundle::math_ops::factorial(21), None);
/// ```
#[must_use]
pub fn factorial(n: u64) -> Option<u64> {
    (1..=n).try_fold(1u64, u64::checked_mul)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add() {
        assert_eq!(add(2, 3), 5);
        assert_eq!(add(-4, 4), 0);
        assert_eq!(add(-10, -5), -15);
    }

    #[test]
    fn test_multiply() {
        assert_eq!(multiply(6, 7), 42);
        assert_eq!(multiply(0, 99), 0);
        assert_eq!(multiply(-3, 4), -12);
    }

    #[test]
    fn test_factorial_base_and_small() {
        assert_eq!(factorial(0), Some(1));
        assert_eq!(factorial(1), Some(1));
        assert_eq!(factorial(5), Some(120));
    }

    #[test]
    fn test_factorial_max_and_overflow() {
        assert_eq!(factorial(20), Some(2_432_902_008_176_640_000));
        assert_eq!(factorial(21), None);
    }
}
