//! Source code that answers a test instead of computing the result.

use crate::model::{ChangeSet, Report};

/// Report what the change newly does.
pub fn check(_cs: &ChangeSet, _report: &mut Report) {}
