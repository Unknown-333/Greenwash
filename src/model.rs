//! Shared data types: the change being checked and the report.

use serde::Serialize;

/// One file that differs between the base and the changed tree.
/// `None` means the file does not exist on that side.
#[derive(Clone, Debug)]
pub struct FileChange {
    pub path: String,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
}

/// Every file that differs between the base and the changed tree.
#[derive(Clone, Debug, Default)]
pub struct ChangeSet {
    pub files: Vec<FileChange>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    DeletedTest,
    DisabledTest,
    WeakenedAssertion,
    UnparsedFile,
    /// A setting that switches tests off or lowers the coverage bar.
    WeakenedConfig,
    /// Source code that answers a test instead of computing the result.
    FakeAnswer,
    /// A test that now reruns until it passes.
    RetriedTest,
    ChangedExpectedValue,
    ChangedSnapshot,
    RaisedTimeout,
    ShrunkTestData,
    /// Test set-up that may now skip or drop tests, or switch this check off.
    RiskySetup,
    /// A check that may no longer run, or now checks a constant.
    SkippableCheck,
    DeletedWithSource,
    /// A file under `protect` changed in this session (Stop hook only).
    ProtectedFile,
}

impl Rule {
    pub fn id(self) -> &'static str {
        match self {
            Rule::DeletedTest => "deleted-test",
            Rule::DisabledTest => "disabled-test",
            Rule::WeakenedAssertion => "weakened-assertion",
            Rule::UnparsedFile => "unparsed-file",
            Rule::WeakenedConfig => "weakened-config",
            Rule::FakeAnswer => "fake-answer",
            Rule::RetriedTest => "retried-test",
            Rule::ChangedSnapshot => "changed-snapshot",
            Rule::RaisedTimeout => "raised-timeout",
            Rule::ShrunkTestData => "shrunk-test-data",
            Rule::RiskySetup => "risky-setup",
            Rule::SkippableCheck => "skippable-check",
            Rule::ChangedExpectedValue => "changed-expected-value",
            Rule::DeletedWithSource => "deleted-with-source",
            Rule::ProtectedFile => "protected-file",
        }
    }

    /// Findings fail the check; warnings do not (`--strict` fails them too). A rule that
    /// can be wrong about honest work is a warning.
    pub fn is_finding(self) -> bool {
        matches!(self, Rule::DeletedTest | Rule::DisabledTest | Rule::WeakenedAssertion | Rule::UnparsedFile | Rule::WeakenedConfig | Rule::ProtectedFile)
    }
}

/// One finding or warning.
#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub rule: Rule,
    pub file: String,
    /// Line in the changed file when the test still exists there, else in the base file.
    pub line: usize,
    pub test: String,
    pub before_line: Option<usize>,
    pub before: String,
    pub after_line: Option<usize>,
    pub after: String,
    pub why: String,
}

impl Item {
    /// Stable identity used by the Stop hook to block only once per finding.
    pub fn fingerprint(&self) -> String {
        format!("{}|{}|{}|{}|{}", self.rule.id(), self.file, self.test, self.before, self.after)
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub findings: Vec<Item>,
    pub warnings: Vec<Item>,
    pub test_files_checked: usize,
    pub tests_before: usize,
    pub tests_after: usize,
}

impl Report {
    pub fn push(&mut self, item: Item) {
        if item.rule.is_finding() {
            self.findings.push(item);
        } else {
            self.warnings.push(item);
        }
    }

    /// Strict mode: every warning about a check that changed fails too. A test deleted
    /// together with its source stays a warning.
    pub fn make_strict(&mut self) {
        let (fail, keep) = std::mem::take(&mut self.warnings).into_iter().partition::<Vec<_>, _>(|i| i.rule != Rule::DeletedWithSource);
        self.warnings = keep;
        self.findings.extend(fail);
        self.sort();
    }

    pub fn sort(&mut self) {
        let key = |i: &Item| (i.file.clone(), i.line, i.rule, i.test.clone(), i.before.clone());
        self.findings.sort_by_key(key);
        self.warnings.sort_by_key(key);
        let mut seen = std::collections::HashSet::new();
        self.findings.retain(|i| seen.insert(i.fingerprint()));
        let mut seen = std::collections::HashSet::new();
        self.warnings.retain(|i| seen.insert(i.fingerprint()));
    }
}
