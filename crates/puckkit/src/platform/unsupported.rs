//! Stand-in shell for systems that have no native pet overlay.

use super::CommandSource;
use crate::config::{PuckConfig, RunError};

/// Reports that the overlay is not available, without opening anything.
pub(crate) fn run(_config: PuckConfig, _source: CommandSource) -> Result<(), RunError> {
    Err(RunError::UnsupportedPlatform)
}
