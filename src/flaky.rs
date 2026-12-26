//! Retries added to tests, raised time limits, and test set-up that drops or skips tests.

use crate::model::{ChangeSet, Report};

/// Report what the change newly does.
pub fn check(_cs: &ChangeSet, _report: &mut Report) {}
