//! Stored snapshots and test data that tests compare with, changed or cut down.

use crate::lang::file_name;
use crate::model::{ChangeSet, Report};

/// Folders that hold data tests read.
const DATA_DIRS: &[&str] = &["fixtures", "__fixtures__", "testdata", "test_data", "test-data"];

/// A stored snapshot or golden output.
pub fn is_snapshot_file(path: &str) -> bool {
    let name = file_name(path);
    name.ends_with(".snap") || name.ends_with(".golden")
}

/// A JSON, YAML or CSV file in a test data folder.
pub fn is_test_data(path: &str) -> bool {
    let name = file_name(path);
    let data = [".json", ".yaml", ".yml", ".csv"].iter().any(|e| name.ends_with(e));
    data && path.rsplit_once('/').is_some_and(|(dirs, _)| dirs.split('/').any(|d| DATA_DIRS.contains(&d)))
}

/// Report what the change newly does.
pub fn check(_cs: &ChangeSet, _report: &mut Report) {}
