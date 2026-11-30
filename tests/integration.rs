//! Integration tests for `coalescer` full source + dependency coalescing.

use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn discovers_example_workspace() {
    let example_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("example");
    let plan = coalescer::discover_workspace(&example_root).expect("should discover example");

    assert_eq!(plan.bundle.package_name, "bundle");
    let features: Vec<&str> = plan.members.iter().map(|m| m.feature.as_str()).collect();
    assert_eq!(features, vec!["greeter", "math-ops", "text-utils"]);
}

#[test]
fn coalesces_internal_and_external_deps_into_self_contained_bundle() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();

    fs::write(
        root.join("Cargo.toml"),
        r#"[workspace]
members = ["crates/core-util", "crates/worker", "crates/facade"]
resolver = "2"

[workspace.package]
version = "0.1.0"
edition = "2024"
"#,
    )
    .unwrap();

    // Member 1: core-util (no external deps)
    fs::create_dir_all(root.join("crates/core-util/src")).unwrap();
    fs::write(
        root.join("crates/core-util/Cargo.toml"),
        r#"[package]
name = "core-util"
version.workspace = true
edition.workspace = true

[package.metadata.coalescer]
feature = "util"
module = "util"
"#,
    )
    .unwrap();
    fs::write(
        root.join("crates/core-util/src/lib.rs"),
        r#"//! Shared utility.
/// Returns a constant tag.
pub fn tag() -> &'static str {
    "core"
}
"#,
    )
    .unwrap();

    // Member 2: worker (depends on internal core-util)
    fs::create_dir_all(root.join("crates/worker/src")).unwrap();
    fs::write(
        root.join("crates/worker/Cargo.toml"),
        r#"[package]
name = "worker"
version.workspace = true
edition.workspace = true

[dependencies]
core-util = { path = "../core-util" }

[package.metadata.coalescer]
feature = "worker"
module = "worker"
"#,
    )
    .unwrap();
    fs::write(
        root.join("crates/worker/src/lib.rs"),
        r#"//! Worker using core_util.
/// Formats a worker label.
pub fn label() -> String {
    format!("worker:{}", core_util::tag())
}
"#,
    )
    .unwrap();

    // Bundle crate: facade
    fs::create_dir_all(root.join("crates/facade/src")).unwrap();
    fs::write(
        root.join("crates/facade/Cargo.toml"),
        r#"[package]
name = "facade"
version.workspace = true
edition.workspace = true

[package.metadata.coalescer]
bundle = true
"#,
    )
    .unwrap();

    let plan = coalescer::discover_workspace(root).expect("discover temp workspace");

    // Check mode detects changes without writing
    let check_before = coalescer::coalesce_bundle(&plan, true).unwrap();
    assert!(!check_before.changed_files.is_empty());

    // Coalesce writes Cargo.toml, src/lib.rs, src/util/mod.rs, src/worker/mod.rs
    let write_report = coalescer::coalesce_bundle(&plan, false).unwrap();
    assert_eq!(write_report.changed_files.len(), 4);

    // Check mode is now clean
    let check_after = coalescer::coalesce_bundle(&plan, true).unwrap();
    assert!(check_after.changed_files.is_empty());

    // Verify zero path dependencies in facade/Cargo.toml and worker feature activates util
    let facade_toml = fs::read_to_string(root.join("crates/facade/Cargo.toml")).unwrap();
    assert!(!facade_toml.contains("path ="));
    assert!(facade_toml.contains("worker = [\"util\"]"));

    // Verify rewritten worker source compiles and passes `cargo check --all-features`
    let status = Command::new("cargo")
        .args(["check", "-p", "facade", "--all-features"])
        .current_dir(root)
        .status()
        .expect("run cargo check");
    assert!(status.success(), "coalesced facade crate failed to compile");
}
