//! CLI entrypoint for `cargo coalescer`.

use anyhow::{Result, bail};
use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "coalescer",
    version,
    about = "Coalesce workspace crates into a single self-contained, feature-gated bundle crate"
)]
struct Cli {
    /// Path to the Cargo workspace root.
    #[arg(short, long, default_value = ".")]
    workspace: PathBuf,

    /// Check whether the bundle crate is up to date without writing files.
    #[arg(long)]
    check: bool,
}

fn main() -> Result<()> {
    // Support invocation both as `cargo-coalescer ...` and `cargo coalescer ...`.
    let mut args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("coalescer") {
        args.remove(1);
    }

    let cli = Cli::parse_from(args);
    let plan = coalescer::discover_workspace(&cli.workspace)?;
    let report = coalescer::coalesce_bundle(&plan, cli.check)?;

    if cli.check && !report.changed_files.is_empty() {
        bail!(
            "bundle crate '{}' is out of date ({} file(s) would change)",
            plan.bundle.package_name,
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
