//! Integration tests verifying selective feature gating on the `bundle` crate.

#[test]
fn enabled_features_matches_cfg_flags() {
    let features = bundle::enabled_features();

    assert_eq!(features.contains(&"greeter"), cfg!(feature = "greeter"));
    assert_eq!(features.contains(&"math-ops"), cfg!(feature = "math-ops"));
    assert_eq!(
        features.contains(&"text-utils"),
        cfg!(feature = "text-utils")
    );
}

#[cfg(not(any(feature = "greeter", feature = "math-ops", feature = "text-utils")))]
#[test]
fn default_build_enables_no_optional_crates() {
    assert!(bundle::enabled_features().is_empty());
}

#[cfg(feature = "greeter")]
#[test]
fn greeter_feature_exposes_greeter_crate() {
    assert_eq!(bundle::greeter::greet("Coalescer"), "Hello, Coalescer!");
    assert_eq!(
        bundle::greeter::farewell("Coalescer"),
        "Goodbye, Coalescer!"
    );
}

#[cfg(feature = "math-ops")]
#[test]
fn math_ops_feature_exposes_math_ops_crate() {
    assert_eq!(bundle::math_ops::add(10, 32), 42);
    assert_eq!(bundle::math_ops::multiply(6, 7), 42);
    assert_eq!(bundle::math_ops::factorial(5), Some(120));
    assert_eq!(bundle::math_ops::factorial(21), None);
}

#[cfg(feature = "text-utils")]
#[test]
fn text_utils_feature_exposes_text_utils_crate() {
    assert_eq!(bundle::text_utils::reverse("rust"), "tsur");
    assert_eq!(
        bundle::text_utils::slugify("Bundle Crate Example!"),
        "bundle-crate-example"
    );
}

#[cfg(all(feature = "greeter", feature = "text-utils"))]
#[test]
fn combined_features_work_together() {
    let greeting = bundle::greeter::greet("Rustacean");
    assert_eq!(bundle::text_utils::slugify(&greeting), "hello-rustacean");
}
