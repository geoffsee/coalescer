# coalescer

Coalesce multiple Cargo workspace crates into a single self-contained, feature-gated bundle crate that you can publish on its own.

## Why

In multi-crate Rust workspaces, consumers often want one dependency with opt-in Cargo features instead of wiring every sub-crate themselves:

```toml
[dependencies]
my-lib = { version = "0.1", features = ["builder", "runner"] }
```

`coalescer` discovers crates that declare `[package.metadata.coalescer]`, finds the bundle target (`bundle = true`), then:

1. **Inlines** each member crate's library sources into `<bundle>/src/<module>/`
2. **Merges** external dependencies as optional Cargo deps on the bundle
3. **Turns** internal workspace deps into feature dependencies (no path deps left behind)
4. **Generates** feature-gated `src/lib.rs` modules and an `enabled_features()` helper

The result is a publishable facade crate with no path dependencies on sibling workspace members.

## Configuration

### Member crates

```toml
[package.metadata.coalescer]
feature = "builder"          # Optional: defaults to package name
module = "builder"           # Optional: defaults to package name with '-' -> '_'
description = "OCI builder"  # Optional
default = false              # Optional: include in the bundle's default features
```

Crates without `[package.metadata.coalescer]` (for example `xtask` or internal binaries) are skipped.

### Bundle crate

```toml
[package.metadata.coalescer]
bundle = true
```

## Usage

### CLI / Cargo subcommand

```bash
cargo install coalescer

# Coalesce the bundle crate in the current workspace
cargo coalescer --workspace .

# Check for drift in CI (exits non-zero if files would change)
cargo coalescer --workspace . --check
```

### Library (for example from `xtask`)

```rust
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let plan = coalescer::discover_workspace(Path::new("."))?;
    let report = coalescer::coalesce_bundle(&plan, false)?;
    println!("Updated {} file(s)", report.changed_files.len());
    Ok(())
}
```

## Example

See the [`example/`](example/) workspace. It has three member crates (`greeter`, `math-ops`, `text-utils`) and a `bundle` crate that coalescer keeps in sync:

```bash
cargo run -- --workspace example
cargo run -- --workspace example --check
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.
