//! Generate and maintain feature-gated bundle crates from
//! `[package.metadata.coalescer]` declarations across a Cargo workspace.

#![deny(missing_docs)]

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

/// Configuration discovered for a single workspace crate that opts into the bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberCrate {
    /// Cargo package name (e.g. `"math-ops"`).
    pub package_name: String,
    /// Resolved package version, if available.
    pub version: Option<String>,
    /// Cargo feature name exposed on the bundle crate (e.g. `"math-ops"`).
    pub feature: String,
    /// Rust module identifier re-exported by the bundle crate (e.g. `"math_ops"`).
    pub module: String,
    /// Optional human-readable description.
    pub description: Option<String>,
    /// Whether this feature should be included in the bundle crate's `default` feature set.
    pub default: bool,
    /// Directory containing this crate's `Cargo.toml`.
    pub dir: PathBuf,
}

/// Configuration discovered for the target bundle crate (`bundle = true`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleTarget {
    /// Cargo package name of the bundle crate (e.g. `"bundle"` or `"oci-lib"`).
    pub package_name: String,
    /// Directory containing the bundle crate's `Cargo.toml`.
    pub dir: PathBuf,
    /// Whether generated path dependencies should also include `version = "..."`
    /// (required when publishing the bundle crate to crates.io).
    pub include_version: bool,
}

/// Discovered workspace plan containing the bundle target and all opted-in member crates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePlan {
    /// The target bundle crate.
    pub bundle: BundleTarget,
    /// Opted-in member crates, sorted deterministically by `feature`.
    pub members: Vec<MemberCrate>,
}

/// Result of synchronizing (or checking) a bundle crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncReport {
    /// Files that were modified (or would be modified in check mode).
    pub changed_files: Vec<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct RootCargoToml {
    workspace: Option<WorkspaceSection>,
}

#[derive(Debug, Deserialize)]
struct WorkspaceSection {
    package: Option<WorkspacePackage>,
}

#[derive(Debug, Deserialize)]
struct WorkspacePackage {
    version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CrateCargoToml {
    package: Option<PackageSection>,
}

#[derive(Debug, Deserialize)]
struct PackageSection {
    name: String,
    version: Option<toml::Value>,
    metadata: Option<MetadataSection>,
}

#[derive(Debug, Deserialize)]
struct MetadataSection {
    coalescer: Option<CoalescerMetadata>,
}

#[derive(Debug, Deserialize)]
struct CoalescerMetadata {
    #[serde(default)]
    bundle: bool,
    #[serde(default)]
    include_version: bool,
    feature: Option<String>,
    module: Option<String>,
    description: Option<String>,
    #[serde(default)]
    default: bool,
}

fn is_ignored_dir(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    matches!(
        entry.file_name().to_str(),
        Some("target" | ".git" | "node_modules")
    )
}

fn resolve_version(
    version_value: Option<&toml::Value>,
    workspace_version: Option<&str>,
) -> Option<String> {
    match version_value {
        Some(toml::Value::String(v)) => Some(v.clone()),
        Some(toml::Value::Table(tbl))
            if tbl.get("workspace").and_then(toml::Value::as_bool) == Some(true) =>
        {
            workspace_version.map(ToOwned::to_owned)
        }
        _ => None,
    }
}

/// Discovers the bundle target and all crates with `[package.metadata.coalescer]`
/// under `workspace_root`.
///
/// # Errors
///
/// Returns an error if `workspace_root` does not exist, a manifest cannot be parsed,
/// no bundle target is found, multiple bundle targets are found, or duplicate feature
/// names are declared.
pub fn discover_workspace(workspace_root: &Path) -> Result<WorkspacePlan> {
    if !workspace_root.exists() {
        bail!(
            "workspace root does not exist: {}",
            workspace_root.display()
        );
    }

    let root_manifest = workspace_root.join("Cargo.toml");
    let workspace_version = if root_manifest.is_file() {
        let content = fs::read_to_string(&root_manifest)
            .with_context(|| format!("failed to read {}", root_manifest.display()))?;
        let parsed: RootCargoToml = toml::from_str(&content)
            .with_context(|| format!("failed to parse {}", root_manifest.display()))?;
        parsed
            .workspace
            .and_then(|w| w.package)
            .and_then(|p| p.version)
    } else {
        None
    };

    let mut bundle_target: Option<BundleTarget> = None;
    let mut members = Vec::new();

    for entry in WalkDir::new(workspace_root)
        .into_iter()
        .filter_entry(|e| !is_ignored_dir(e))
        .filter_map(std::result::Result::ok)
    {
        if !entry.file_type().is_file() || entry.file_name() != "Cargo.toml" {
            continue;
        }

        let manifest_path = entry.path();
        let content = fs::read_to_string(manifest_path)
            .with_context(|| format!("failed to read {}", manifest_path.display()))?;
        let parsed: CrateCargoToml = toml::from_str(&content)
            .with_context(|| format!("failed to parse {}", manifest_path.display()))?;

        let Some(pkg) = parsed.package else {
            continue;
        };
        let Some(coalescer) = pkg.metadata.and_then(|m| m.coalescer) else {
            continue;
        };

        let crate_dir = manifest_path
            .parent()
            .context("Cargo.toml has no parent directory")?
            .to_path_buf();

        if coalescer.bundle {
            if let Some(existing) = &bundle_target {
                bail!(
                    "multiple bundle crates found: '{}' and '{}'",
                    existing.package_name,
                    pkg.name
                );
            }
            bundle_target = Some(BundleTarget {
                package_name: pkg.name,
                dir: crate_dir,
                include_version: coalescer.include_version,
            });
        } else {
            let feature = coalescer.feature.unwrap_or_else(|| pkg.name.clone());
            let module = coalescer
                .module
                .unwrap_or_else(|| pkg.name.replace('-', "_"));
            let version = resolve_version(pkg.version.as_ref(), workspace_version.as_deref());
            members.push(MemberCrate {
                package_name: pkg.name,
                version,
                feature,
                module,
                description: coalescer.description,
                default: coalescer.default,
                dir: crate_dir,
            });
        }
    }

    let Some(bundle) = bundle_target else {
        bail!(
            "no bundle crate found under {} (expected `[package.metadata.coalescer] bundle = true`)",
            workspace_root.display()
        );
    };

    members.sort_by(|a, b| a.feature.cmp(&b.feature));

    let mut seen_features = BTreeSet::new();
    for member in &members {
        if !seen_features.insert(member.feature.as_str()) {
            bail!(
                "duplicate coalescer feature name '{}' declared by crate '{}'",
                member.feature,
                member.package_name
            );
        }
    }

    Ok(WorkspacePlan { bundle, members })
}

/// Computes a POSIX-style relative path from `base` to `target`.
fn relative_path(base: &Path, target: &Path) -> String {
    let base_components: Vec<_> = base.components().collect();
    let target_components: Vec<_> = target.components().collect();

    let common = base_components
        .iter()
        .zip(target_components.iter())
        .take_while(|(a, b)| a == b)
        .count();

    let mut parts = Vec::new();
    for comp in &base_components[common..] {
        if matches!(comp, Component::Normal(_)) {
            parts.push("..".to_string());
        }
    }
    for comp in &target_components[common..] {
        if let Component::Normal(os) = comp {
            parts.push(os.to_string_lossy().into_owned());
        }
    }

    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// Renders the `[features]` and `[dependencies]` TOML sections for the bundle crate.
///
/// # Errors
///
/// Returns an error if `include_version` is enabled on the bundle target but a member
/// crate has no resolvable version.
pub fn render_bundle_sections(plan: &WorkspacePlan) -> Result<String> {
    let mut out = String::new();
    out.push_str("[features]\n");

    let default_features: Vec<String> = plan
        .members
        .iter()
        .filter(|m| m.default)
        .map(|m| format!("\"{}\"", m.feature))
        .collect();
    out.push_str(&format!("default = [{}]\n", default_features.join(", ")));

    let all_features: Vec<String> = plan
        .members
        .iter()
        .map(|m| format!("\"{}\"", m.feature))
        .collect();
    out.push_str(&format!("all = [{}]\n", all_features.join(", ")));

    for member in &plan.members {
        out.push_str(&format!(
            "{} = [\"dep:{}\"]\n",
            member.feature, member.package_name
        ));
    }

    out.push_str("\n[dependencies]\n");
    for member in &plan.members {
        let rel = relative_path(&plan.bundle.dir, &member.dir);
        if plan.bundle.include_version {
            let Some(version) = &member.version else {
                bail!(
                    "bundle crate '{}' has include_version = true, but member '{}' has no resolvable version",
                    plan.bundle.package_name,
                    member.package_name
                );
            };
            out.push_str(&format!(
                "{} = {{ path = \"{rel}\", version = \"{version}\", optional = true }}\n",
                member.package_name
            ));
        } else {
            out.push_str(&format!(
                "{} = {{ path = \"{rel}\", optional = true }}\n",
                member.package_name
            ));
        }
    }

    Ok(out)
}

/// Renders the bundle crate's `src/lib.rs` with feature-gated `pub use` re-exports
/// and an `enabled_features()` helper.
#[must_use]
pub fn render_bundle_lib_rs(plan: &WorkspacePlan) -> String {
    let mut out = String::new();
    out.push_str("//! Bundle crate that selectively re-exports workspace crates behind opt-in Cargo features.\n");
    out.push_str("//!\n");
    out.push_str("//! Generated by `coalescer`.\n\n");
    out.push_str("#![deny(missing_docs)]\n\n");

    for member in &plan.members {
        let rust_crate_ident = member.package_name.replace('-', "_");
        out.push_str(&format!("#[cfg(feature = \"{}\")]\n", member.feature));
        if member.module == rust_crate_ident {
            out.push_str(&format!("pub use {rust_crate_ident};\n\n"));
        } else {
            out.push_str(&format!(
                "pub use {rust_crate_ident} as {};\n\n",
                member.module
            ));
        }
    }

    out.push_str("/// Returns the list of coalesced crate features enabled at compile time.\n");
    out.push_str("#[must_use]\n");
    out.push_str("pub const fn enabled_features() -> &'static [&'static str] {\n");
    out.push_str("    &[\n");
    for member in &plan.members {
        out.push_str(&format!(
            "        #[cfg(feature = \"{}\")]\n",
            member.feature
        ));
        out.push_str(&format!("        \"{}\",\n", member.feature));
    }
    out.push_str("    ]\n");
    out.push_str("}\n");

    out
}

/// Writes (or checks, when `check_only` is `true`) the generated `src/lib.rs` for the
/// bundle crate.
///
/// # Errors
///
/// Returns an error if reading or writing files fails.
pub fn sync_bundle_lib(plan: &WorkspacePlan, check_only: bool) -> Result<SyncReport> {
    let lib_path = plan.bundle.dir.join("src").join("lib.rs");
    let desired = render_bundle_lib_rs(plan);
    let current = fs::read_to_string(&lib_path).unwrap_or_default();

    let mut changed_files = Vec::new();
    if current != desired {
        if !check_only {
            if let Some(parent) = lib_path.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            fs::write(&lib_path, desired)
                .with_context(|| format!("failed to write {}", lib_path.display()))?;
        }
        changed_files.push(lib_path);
    }

    Ok(SyncReport { changed_files })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_relative_path_siblings() {
        let base = Path::new("/ws/crates/bundle");
        let target = Path::new("/ws/crates/greeter");
        assert_eq!(relative_path(base, target), "../greeter");
    }

    #[test]
    fn test_relative_path_nested() {
        let base = Path::new("/ws/crates/bundle");
        let target = Path::new("/ws/sub/other");
        assert_eq!(relative_path(base, target), "../../sub/other");
    }
}
