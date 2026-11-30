# coalescer

Generate and maintain a feature-gated bundle (facade) crate from `[package.metadata.coalescer]` declarations across a Cargo workspace.

## Overview

In multi-crate Rust workspaces (such as `oci-lib`), consumers often want a single dependency with opt-in Cargo features instead of adding every sub-crate individually:

```toml
[dependencies]
oci-lib = { version = "0.1.15", features = ["builder", "runner"] }
```

`coalescer` discovers workspace crates that declare `[package.metadata.coalescer]`, finds the target bundle crate (`bundle = true`), and generates or verifies its feature-gated `Cargo.toml` dependencies/features and `src/lib.rs` re-exports.

## Configuration

### Member crates

Add a `[package.metadata.coalescer]` table to each library crate you want exposed through the bundle:

```toml
[package.metadata.coalescer]
feature = "builder"            # Optional: defaults to package name
module = "builder"             # Optional: defaults to package name with '-' -> '_'
description = "OCI builder"    # Optional
default = false                # Optional: include in bundle's default features
```

Crates without `[package.metadata.coalescer]` (such as `xtask` or internal binaries) are skipped automatically.

### Bundle crate

Mark the target bundle crate with `bundle = true`:

```toml
[package.metadata.coalescer]
bundle = true
include_version = true         # Optional: include `version = "..."` on path deps for crates.io publishing
```

## Usage

### CLI / Cargo subcommand

```bash
cargo install coalescer

# Sync the bundle crate in the current workspace
cargo coalescer --workspace .

# Check for drift in CI (exits non-zero if files would change)
cargo coalescer --workspace . --check
```

### Library (e.g. from `xtask`)

```rust
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let plan = coalescer::discover_workspace(Path::new("."))?;
    let report = coalescer::sync_bundle(&plan, false)?;
    println!("Updated {} file(s)", report.changed_files.len());
    Ok(())
}
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.
