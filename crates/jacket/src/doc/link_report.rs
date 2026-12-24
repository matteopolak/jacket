//! What a build says about the links it could not make.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::DocArgs;
use super::imports::not_built;
use super::site::Site;

/// Partial module builds omit external pages, so only a full site can validate its links.
/// Prints intra-doc links that lead nowhere and doc-comment links that name nothing, and returns
/// them all. The second kind are errors unless `lenient`.
pub(super) fn report_broken_links(site: &Site, lenient: bool) -> Vec<String> {
    let mut broken = site.broken_links();

    for link in &broken {
        crate::status::warning(format_args!("intra-doc link to `{link}` leads nowhere"));
    }

    for module in &site.modules {
        for link in &module.unresolved {
            let text = format!("{link} names nothing");

            if lenient {
                crate::status::warning(text);
            } else {
                crate::status::error(text);
            }

            broken.push(link.clone());
        }
    }

    broken
}

/// Prints the types that have no page to link to. Returns them, and how to get the generated modules in none of `folders`
/// that they may come from.
pub(super) fn report_unlinked(
    site: &Site,
    stdlib: &Path,
    folders: &[PathBuf],
) -> Result<(Vec<String>, Vec<String>), String> {
    let unlinked = site.unlinked_types();

    for name in &unlinked {
        crate::status::warning(format_args!("unlinked type in {name}"));
    }

    let missing = if unlinked.is_empty() {
        Vec::new()
    } else {
        not_built(stdlib, &site.modules, folders)?
    };

    Ok((unlinked, missing))
}

/// The exit code for the links of a site; `missing` says how to get the libraries whose types it lacks.
pub(super) fn link_status(
    args: &DocArgs,
    broken: &[String],
    unlinked: &[String],
    missing: &[String],
    filtered: bool,
) -> ExitCode {
    if !unlinked.is_empty() && !filtered {
        let notes: String = missing
            .iter()
            .map(|text| format!("\nnote: {text}"))
            .collect();

        crate::status::error(format_args!(
            "{} unlinked type name(s){notes}",
            unlinked.len()
        ));

        return ExitCode::from(1);
    }

    if !broken.is_empty() && !args.allow_broken_links && !filtered {
        crate::status::error(format_args!(
            "{} broken intra-doc link(s); fix the doc comment or pass --allow-broken-links",
            broken.len()
        ));
        return ExitCode::from(1);
    }

    ExitCode::SUCCESS
}
