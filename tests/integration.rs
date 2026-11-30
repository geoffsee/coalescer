//! Integration tests for `coalescer` against the `example/` workspace and temp workspaces.

use std::fs;
use std::path::Path;

#[test]
fn discovers_example_workspace() {
    let example_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("example");
    let plan = coalescer::discover_workspace(&example_root).expect("should discover example");

    assert_eq!(plan.bundle.package_name, "bundle");
    assert!(!plan.bundle.include_version);

    let features: Vec<&str> = plan.members.iter().map(|m| m.feature.as_str()).collect();
    assert_eq!(features, vec!["greeter", "math-ops", "text-utils"]);

    let sections = coalescer::render_bundle_sections(&plan).expect("should render sections");
    assert!(sections.contains("greeter = [\"dep:greeter\"]"));
    assert!(sections.contains("math-ops = [\"dep:math-ops\"]"));
    assert!(sections.contains("text-utils = [\"dep:text-utils\"]"));
    assert!(sections.contains("greeter = { path = \"../greeter\", optional = true }"));
}

#[test]
fn include_version_renders_publishable_dependencies() {
    let example_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("example");
    let mut plan = coalescer::discover_workspace(&example_root).expect("should discover example");
    plan.bundle.include_version = true;

    let sections = coalescer::render_bundle_sections(&plan).expect("should render with versions");
    assert!(
        sections
            .contains("greeter = { path = \"../greeter\", version = \"0.1.0\", optional = true }")
    );
    assert!(
        sections.contains(
            "math-ops = { path = \"../math-ops\", version = \"0.1.0\", optional = true }"
        )
    );
}

#[test]
fn sync_and_check_roundtrip_in_temp_workspace() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();

    fs::write(
        root.join("Cargo.toml"),
        r#"[workspace]
members = ["crates/alpha", "crates/facade"]
resolver = "2"

[workspace.package]
version = "0.2.0"
edition = "2024"
"#,
    )
    .unwrap();

    fs::create_dir_all(root.join("crates/alpha/src")).unwrap();
    fs::write(
        root.join("crates/alpha/Cargo.toml"),
        r#"[package]
name = "alpha-crate"
version.workspace = true
edition.workspace = true

[package.metadata.coalescer]
feature = "alpha"
module = "alpha"
default = true
"#,
    )
    .unwrap();

    fs::create_dir_all(root.join("crates/facade/src")).unwrap();
    fs::write(
        root.join("crates/facade/Cargo.toml"),
        r#"[package]
name = "facade"
version.workspace = true
edition.workspace = true

[package.metadata.coalescer]
bundle = true
include_version = true
"#,
    )
    .unwrap();

    let plan = coalescer::discover_workspace(root).expect("discover temp workspace");
    assert_eq!(plan.bundle.package_name, "facade");
    assert!(plan.bundle.include_version);
    assert_eq!(plan.members.len(), 1);
    assert_eq!(plan.members[0].version.as_deref(), Some("0.2.0"));

    // Check mode detects missing lib.rs without writing it
    let check_before = coalescer::sync_bundle_lib(&plan, true).unwrap();
    assert_eq!(check_before.changed_files.len(), 1);
    assert!(!root.join("crates/facade/src/lib.rs").exists());

    // Write mode creates lib.rs with aliased `pub use alpha_crate as alpha;`
    let write_report = coalescer::sync_bundle_lib(&plan, false).unwrap();
    assert_eq!(write_report.changed_files.len(), 1);
    let generated = fs::read_to_string(root.join("crates/facade/src/lib.rs")).unwrap();
    assert!(generated.contains("pub use alpha_crate as alpha;"));

    // Subsequent check mode reports 0 changes
    let check_after = coalescer::sync_bundle_lib(&plan, true).unwrap();
    assert!(check_after.changed_files.is_empty());
}
