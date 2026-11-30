//! Coalesce multiple Cargo workspace crates into a single, self-contained,
//! feature-gated bundle crate that can be published to crates.io on its own.

#![deny(missing_docs)]

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

/// Configuration discovered for a single workspace crate that opts into the bundle.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberCrate {
    /// Cargo package name (e.g. `"math-ops"`).
    pub package_name: String,
    /// Resolved package version, if available.
    pub version: Option<String>,
    /// Cargo feature name exposed on the bundle crate (e.g. `"math-ops"`).
    pub feature: String,
    /// Rust module identifier exposed by the bundle crate (e.g. `"math_ops"`).
    pub module: String,
    /// Optional human-readable description.
    pub description: Option<String>,
    /// Whether this feature should be included in the bundle crate's `default` feature set.
    pub default: bool,
    /// Directory containing this crate's `Cargo.toml`.
    pub dir: PathBuf,
    /// Raw `[dependencies]` table from this crate's `Cargo.toml`.
    pub dependencies: BTreeMap<String, toml::Value>,
    /// Raw `[target.<cfg>.dependencies]` tables from this crate's `Cargo.toml`.
    pub target_dependencies: BTreeMap<String, BTreeMap<String, toml::Value>>,
}

/// Configuration discovered for the target bundle crate (`bundle = true`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleTarget {
    /// Cargo package name of the bundle crate (e.g. `"bundle"` or `"oci-lib"`).
    pub package_name: String,
    /// Directory containing the bundle crate's `Cargo.toml`.
    pub dir: PathBuf,
}

/// Discovered workspace plan containing the bundle target and all opted-in member crates.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspacePlan {
    /// The target bundle crate.
    pub bundle: BundleTarget,
    /// Opted-in member crates, sorted deterministically by `feature`.
    pub members: Vec<MemberCrate>,
}

/// Result of coalescing (or checking) a bundle crate.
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
    #[serde(default)]
    dependencies: BTreeMap<String, toml::Value>,
    #[serde(default)]
    target: BTreeMap<String, TargetSection>,
}

#[derive(Debug, Deserialize)]
struct TargetSection {
    #[serde(default)]
    dependencies: BTreeMap<String, toml::Value>,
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
            });
        } else {
            let feature = coalescer.feature.unwrap_or_else(|| pkg.name.clone());
            let module = coalescer
                .module
                .unwrap_or_else(|| pkg.name.replace('-', "_"));
            let version = resolve_version(pkg.version.as_ref(), workspace_version.as_deref());
            let target_dependencies = parsed
                .target
                .into_iter()
                .filter(|(_, t)| !t.dependencies.is_empty())
                .map(|(k, t)| (k, t.dependencies))
                .collect();

            members.push(MemberCrate {
                package_name: pkg.name,
                version,
                feature,
                module,
                description: coalescer.description,
                default: coalescer.default,
                dir: crate_dir,
                dependencies: parsed.dependencies,
                target_dependencies,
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

fn make_dep_optional(val: &toml::Value) -> toml::Value {
    match val {
        toml::Value::String(ver) => {
            let mut tbl = toml::map::Map::new();
            tbl.insert("version".to_string(), toml::Value::String(ver.clone()));
            tbl.insert("optional".to_string(), toml::Value::Boolean(true));
            toml::Value::Table(tbl)
        }
        toml::Value::Table(tbl) => {
            let mut cloned = tbl.clone();
            cloned.insert("optional".to_string(), toml::Value::Boolean(true));
            toml::Value::Table(cloned)
        }
        other => other.clone(),
    }
}

fn merge_dep_spec(existing: &mut toml::Value, incoming: &toml::Value) {
    let incoming_opt = make_dep_optional(incoming);
    if let (toml::Value::Table(ex_tbl), toml::Value::Table(in_tbl)) = (existing, incoming_opt) {
        if let Some(toml::Value::Array(in_feats)) = in_tbl.get("features") {
            let mut merged: BTreeSet<String> = ex_tbl
                .get("features")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(toml::Value::as_str)
                .map(ToOwned::to_owned)
                .collect();
            for f in in_feats.iter().filter_map(toml::Value::as_str) {
                merged.insert(f.to_owned());
            }
            if !merged.is_empty() {
                ex_tbl.insert(
                    "features".to_string(),
                    toml::Value::Array(merged.into_iter().map(toml::Value::String).collect()),
                );
            }
        }
    }
}

/// Renders the coalesced `Cargo.toml` for the bundle crate, preserving its `[package]`
/// metadata while replacing `[features]`, `[dependencies]`, and `[target.*.dependencies]`
/// with the merged, optional external dependencies of all member crates.
///
/// Internal workspace dependencies between coalesced members are converted into feature
/// dependencies rather than Cargo path dependencies, so the bundle crate is completely
/// self-contained and publishable on its own.
///
/// # Errors
///
/// Returns an error if the existing bundle `Cargo.toml` cannot be read or parsed.
pub fn render_bundle_cargo_toml(plan: &WorkspacePlan) -> Result<String> {
    let manifest_path = plan.bundle.dir.join("Cargo.toml");
    let raw = fs::read_to_string(&manifest_path)
        .with_context(|| format!("failed to read {}", manifest_path.display()))?;
    let mut doc: toml::Table = toml::from_str(&raw)
        .with_context(|| format!("failed to parse {}", manifest_path.display()))?;

    let member_by_pkg: BTreeMap<&str, &MemberCrate> = plan
        .members
        .iter()
        .map(|m| (m.package_name.as_str(), m))
        .collect();

    let mut merged_deps: BTreeMap<String, toml::Value> = BTreeMap::new();
    let mut merged_target_deps: BTreeMap<String, BTreeMap<String, toml::Value>> = BTreeMap::new();
    let mut features_table = toml::map::Map::new();

    let default_features: Vec<toml::Value> = plan
        .members
        .iter()
        .filter(|m| m.default)
        .map(|m| toml::Value::String(m.feature.clone()))
        .collect();
    features_table.insert("default".to_string(), toml::Value::Array(default_features));

    let all_features: Vec<toml::Value> = plan
        .members
        .iter()
        .map(|m| toml::Value::String(m.feature.clone()))
        .collect();
    features_table.insert("all".to_string(), toml::Value::Array(all_features));

    for member in &plan.members {
        let mut feature_entries: BTreeSet<String> = BTreeSet::new();

        for (dep_name, dep_val) in &member.dependencies {
            if let Some(internal) = member_by_pkg.get(dep_name.as_str()) {
                feature_entries.insert(internal.feature.clone());
            } else {
                feature_entries.insert(format!("dep:{dep_name}"));
                merged_deps
                    .entry(dep_name.clone())
                    .and_modify(|existing| merge_dep_spec(existing, dep_val))
                    .or_insert_with(|| make_dep_optional(dep_val));
            }
        }

        for (cfg, deps) in &member.target_dependencies {
            let target_map = merged_target_deps.entry(cfg.clone()).or_default();
            for (dep_name, dep_val) in deps {
                if let Some(internal) = member_by_pkg.get(dep_name.as_str()) {
                    feature_entries.insert(internal.feature.clone());
                } else {
                    feature_entries.insert(format!("dep:{dep_name}"));
                    target_map
                        .entry(dep_name.clone())
                        .and_modify(|existing| merge_dep_spec(existing, dep_val))
                        .or_insert_with(|| make_dep_optional(dep_val));
                }
            }
        }

        features_table.insert(
            member.feature.clone(),
            toml::Value::Array(
                feature_entries
                    .into_iter()
                    .map(toml::Value::String)
                    .collect(),
            ),
        );
    }

    doc.insert("features".to_string(), toml::Value::Table(features_table));

    if merged_deps.is_empty() {
        doc.remove("dependencies");
    } else {
        let mut deps_tbl = toml::map::Map::new();
        for (k, v) in merged_deps {
            deps_tbl.insert(k, v);
        }
        doc.insert("dependencies".to_string(), toml::Value::Table(deps_tbl));
    }

    if merged_target_deps.is_empty() {
        doc.remove("target");
    } else {
        let mut target_root = toml::map::Map::new();
        for (cfg, deps) in merged_target_deps {
            let mut deps_tbl = toml::map::Map::new();
            for (k, v) in deps {
                deps_tbl.insert(k, v);
            }
            let mut cfg_tbl = toml::map::Map::new();
            cfg_tbl.insert("dependencies".to_string(), toml::Value::Table(deps_tbl));
            target_root.insert(cfg, toml::Value::Table(cfg_tbl));
        }
        doc.insert("target".to_string(), toml::Value::Table(target_root));
    }

    toml::to_string_pretty(&doc).context("failed to serialize bundle Cargo.toml")
}

/// Renders the bundle crate's `src/lib.rs` declaring feature-gated inlined modules
/// (`pub mod <module>;`) and an `enabled_features()` helper.
#[must_use]
pub fn render_bundle_lib_rs(plan: &WorkspacePlan) -> String {
    let mut out = String::new();
    out.push_str(
        "//! Self-contained bundle crate coalesced from workspace crates behind opt-in Cargo features.\n",
    );
    out.push_str("//!\n");
    out.push_str("//! Generated by `coalescer`.\n\n");
    out.push_str("#![deny(missing_docs)]\n\n");

    for member in &plan.members {
        out.push_str(&format!("#[cfg(feature = \"{}\")]\n", member.feature));
        out.push_str(&format!("pub mod {};\n\n", member.module));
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

fn rewrite_member_source(
    source: &str,
    bundle_crate_ident: &str,
    member: &MemberCrate,
    all_members: &[MemberCrate],
) -> String {
    let mut out = source.replace("crate::", &format!("crate::{}::", member.module));
    for other in all_members {
        if other.package_name == member.package_name {
            continue;
        }
        let ident = other.package_name.replace('-', "_");
        out = out.replace(&format!("{ident}::"), &format!("crate::{}::", other.module));
    }

    // Rewrite self-crate references inside doc comments (`///` / `//!`) so doctests
    // compile against the coalesced bundle crate (e.g. `greeter::` -> `bundle::greeter::`).
    let self_ident = member.package_name.replace('-', "_");
    let self_prefix = format!("{self_ident}::");
    let bundle_prefix = format!("{bundle_crate_ident}::{}::", member.module);
    let mut result = out
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with("///") || trimmed.starts_with("//!") {
                line.replace(&self_prefix, &bundle_prefix)
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    if source.ends_with('\n') {
        result.push('\n');
    }
    result
}

fn write_or_check(
    path: &Path,
    desired: &str,
    check_only: bool,
    changed: &mut Vec<PathBuf>,
) -> Result<()> {
    let current = fs::read_to_string(path).unwrap_or_default();
    if current != desired {
        if !check_only {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            fs::write(path, desired)
                .with_context(|| format!("failed to write {}", path.display()))?;
        }
        changed.push(path.to_path_buf());
    }
    Ok(())
}

/// Coalesces all opted-in member crates into the bundle crate:
/// - Updates `<bundle>/Cargo.toml` with merged optional external dependencies and features
/// - Inlines each member's library source files into `<bundle>/src/<module>/`
/// - Generates `<bundle>/src/lib.rs` with `#[cfg(feature = "...")] pub mod <module>;`
///
/// When `check_only` is `true`, no files are written and `SyncReport::changed_files`
/// lists every file that would change.
///
/// # Errors
///
/// Returns an error if any manifest or source file cannot be read or written.
pub fn coalesce_bundle(plan: &WorkspacePlan, check_only: bool) -> Result<SyncReport> {
    let mut changed_files = Vec::new();

    // 1. Sync bundle Cargo.toml
    let bundle_manifest = plan.bundle.dir.join("Cargo.toml");
    let desired_manifest = render_bundle_cargo_toml(plan)?;
    write_or_check(
        &bundle_manifest,
        &desired_manifest,
        check_only,
        &mut changed_files,
    )?;

    // 2. Sync bundle src/lib.rs
    let bundle_lib = plan.bundle.dir.join("src").join("lib.rs");
    let desired_lib = render_bundle_lib_rs(plan);
    write_or_check(&bundle_lib, &desired_lib, check_only, &mut changed_files)?;

    // 3. Inline each member crate's library sources into src/<module>/
    for member in &plan.members {
        let member_src = member.dir.join("src");
        let target_mod_dir = plan.bundle.dir.join("src").join(&member.module);

        for entry in WalkDir::new(&member_src)
            .into_iter()
            .filter_map(std::result::Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(&member_src)
                .context("failed to compute relative source path")?;

            // Skip binary entrypoints (`src/main.rs` and `src/bin/**`)
            if rel == Path::new("main.rs") || rel.starts_with("bin") {
                continue;
            }
            if rel.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }

            let dest_rel = if rel == Path::new("lib.rs") {
                PathBuf::from("mod.rs")
            } else {
                rel.to_path_buf()
            };
            let dest_path = target_mod_dir.join(dest_rel);
            let raw_src = fs::read_to_string(entry.path())
                .with_context(|| format!("failed to read {}", entry.path().display()))?;
            let bundle_crate_ident = plan.bundle.package_name.replace('-', "_");
            let rewritten =
                rewrite_member_source(&raw_src, &bundle_crate_ident, member, &plan.members);
            write_or_check(&dest_path, &rewritten, check_only, &mut changed_files)?;
        }
    }

    Ok(SyncReport { changed_files })
}
