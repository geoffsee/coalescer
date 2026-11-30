//! Bundle crate that selectively re-exports workspace crates behind opt-in Cargo features.
//!
//! Consumers can depend on `bundle` and opt in to only the crates they need:
//!
//! ```toml
//! [dependencies]
//! bundle = { path = "../bundle", features = ["greeter", "text-utils"] }
//! ```

#![deny(missing_docs)]

#[cfg(feature = "greeter")]
pub use greeter;

#[cfg(feature = "math-ops")]
pub use math_ops;

#[cfg(feature = "text-utils")]
pub use text_utils;

/// Returns the list of coalesced crate features enabled at compile time.
///
/// # Examples
///
/// ```
/// let features = bundle::enabled_features();
/// assert_eq!(features.contains(&"greeter"), cfg!(feature = "greeter"));
/// ```
#[must_use]
pub const fn enabled_features() -> &'static [&'static str] {
    &[
        #[cfg(feature = "greeter")]
        "greeter",
        #[cfg(feature = "math-ops")]
        "math-ops",
        #[cfg(feature = "text-utils")]
        "text-utils",
    ]
}
