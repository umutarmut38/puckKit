//! The `puck list` command: a table of the packs the pet can load.

use puckkit::pack::{PackSource, PackSummary};

use super::base_config;
use crate::cli::DEFAULT_APP;
use crate::error::CliError;

/// Prints one line per built-in and user pack.
pub fn list() -> Result<(), CliError> {
    let registry = base_config(DEFAULT_APP.to_owned()).pack_registry();
    print!("{}", table(&registry.list()));
    Ok(())
}

/// Formats the packs as aligned columns: id, name, clip count, source, and description.
fn table(packs: &[PackSummary]) -> String {
    let id_width = column_width(packs.iter().map(|pack| pack.id.as_str()));
    let name_width = column_width(packs.iter().map(|pack| pack.name.as_str()));
    let mut rows = String::new();
    for pack in packs {
        let clips = format!("{} clips", pack.clip_count);
        let source = source_label(&pack.source);
        rows.push_str(&format!(
            "{:<id_width$}  {:<name_width$}  {clips:<9}  {source:<8}  {}\n",
            pack.id, pack.name, pack.description,
        ));
    }
    rows
}

/// Returns the width of the widest cell.
fn column_width<'a>(cells: impl Iterator<Item = &'a str>) -> usize {
    cells.map(str::len).max().unwrap_or(0)
}

/// Names where a pack comes from in one word.
fn source_label(source: &PackSource) -> &'static str {
    match source {
        PackSource::Embedded => "built-in",
        PackSource::UserDir(_) => "user",
        PackSource::Registered => "app",
        PackSource::Path(_) => "path",
    }
}
