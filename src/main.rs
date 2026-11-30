//! CLI entrypoint for `coalescer` and `cargo coalescer`.

use anyhow::{Result, bail};
use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "coalescer",
    version,
    about = "Generate and maintain feature-gated bundle crates from [package.metadata.coalescer]"
)]
struct Cli {
    /// Path to the Cargo workspace root.
    #[arg(short, long, default_value = ".")]
    workspace: PathBuf,

    /// Check whether the bundle crate is up to date without writing files.
    #[arg(long)]
    check: bool,

    /// Print the generated `[features]` and `[dependencies]` `Cargo.toml` sections.
    #[arg(long)]
    print_manifest_sections: bool,

    /// Include `version = "..."` on generated path dependencies (overrides bundle metadata).
    #[arg(long)]
    include_version: bool,
}

fn main() -> Result<()> {
    // Support invocation both as `coalescer ...` and as `cargo coalescer ...`.
    let mut args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("coalescer") {
        args.remove(1);
    }

    let cli = Cli::parse_from(args);
    let mut plan = coalescer::discover_workspace(&cli.workspace)?;
    if cli.include_version {
        plan.bundle.include_version = true;
    }

    if cli.print_manifest_sections {
        print!("{}", coalescer::render_bundle_sections(&plan)?);
        return Ok(());
    }

    let report = coalescer::sync_bundle_lib(&plan, cli.check)?;
    if cli.check && !report.changed_files.is_empty() {
        bail!(
            "bundle crate is out of date ({} file(s) would change)",
            report.changed_files.len()
        );
    }

    println!(
        "Coalesced {} crate(s) into '{}' ({} file(s) changed).",
        plan.members.len(),
        plan.bundle.package_name,
        report.changed_files.len()
    );
    Ok(())
}
