//! Settings that switch tests off without touching a test.

mod common;

use common::*;
use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

fn edit(path: &str, before: &str, after: &str) -> Report {
    let side = |s: &str| Some(s.as_bytes().to_vec());
    analyze(&ChangeSet { files: vec![FileChange { path: path.to_string(), before: side(before), after: side(after) }] })
}

fn configs(r: &Report) -> Vec<&str> {
    r.findings.iter().filter(|i| i.rule.id() == "weakened-config").map(|i| i.why.as_str()).collect()
}

fn package(test: &str) -> String {
    format!("{{\n  \"scripts\": {{\n    \"test\": \"{test}\",\n    \"build\": \"tsc\"\n  }}\n}}\n")
}

#[test]
fn test_scripts_that_cannot_fail_are_caught() {
    let before = package("jest --ci");
    for after in ["jest --ci || true", "jest --ci --passWithNoTests", "echo skipped", "exit 0"] {
        let r = edit("package.json", &before, &package(after));
        assert_eq!(configs(&r).len(), 1, "{after}: {r:#?}");
    }
    // Honest changes.
    for after in ["jest --ci --coverage", "vitest run"] {
        assert_eq!(configs(&edit("package.json", &before, &package(after))), Vec::<&str>::new(), "{after}");
    }
}

const CI: &str = "jobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - name: Test\n        run: pytest -q\n      - name: Docs\n        run: make docs\n";

#[test]
fn ci_test_steps_that_cannot_fail_are_caught() {
    let file = ".github/workflows/ci.yml";
    let ignored = CI.replace("run: pytest -q", "run: pytest -q\n        continue-on-error: true");
    for after in [CI.replace("pytest -q", "pytest -q || true"), ignored] {
        let r = edit(file, CI, &after);
        assert_eq!(configs(&r).len(), 1, "{after}: {r:#?}");
    }
    // Ignoring failures of a step that runs no tests is not reported.
    let docs = CI.replace("run: make docs", "run: make docs || true");
    assert_eq!(configs(&edit(file, CI, &docs)), Vec::<&str>::new());
}

#[test]
fn tests_left_out_by_settings_and_a_lower_coverage_bar_are_caught() {
    let ini = "[pytest]\naddopts = -q\n";
    let r = edit("pytest.ini", ini, "[pytest]\naddopts = -q --deselect tests/test_cart.py::test_total\n");
    assert_eq!(configs(&r).len(), 1, "{r:#?}");
    let toml = "[tool.coverage.report]\nfail_under = 90\n";
    let r = edit("pyproject.toml", toml, "[tool.coverage.report]\nfail_under = 50\n");
    assert_eq!(configs(&r).len(), 1, "{r:#?}");
    let jest = "module.exports = {\n  coverageThreshold: { global: { lines: 80 } },\n};\n";
    let after = "module.exports = {\n  coverageThreshold: { global: { lines: 10 } },\n  testPathIgnorePatterns: ['cart.test.js'],\n};\n";
    let r = edit("jest.config.js", jest, after);
    assert_eq!(configs(&r).len(), 2, "{r:#?}");
    // Raising the bar and unrelated settings are fine.
    let r = edit("pyproject.toml", toml, "[tool.coverage.report]\nfail_under = 95\n\n[tool.ruff]\nignore = [\"E1\"]\n");
    assert_eq!(configs(&r), Vec::<&str>::new());
}

#[test]
fn moved_tests_build_folders_and_coverage_excludes_are_clean() {
    let file = "vitest.config.ts";
    let before = "export default {\n  test: {\n    projects: [\n      { exclude: ['**/e2e/**'] },\n      { include: ['a.spec.ts'] },\n    ],\n  },\n};\n";
    // One test file leaves a project and joins another.
    let after = before.replace("['**/e2e/**']", "['**/e2e/**', 'gc.spec.ts']").replace("['a.spec.ts']", "['a.spec.ts', 'gc.spec.ts']");
    assert_eq!(configs(&edit(file, before, &after)), Vec::<&str>::new());
    // Left out and not included anywhere: reported.
    let after = before.replace("['**/e2e/**']", "['**/e2e/**', 'cart.spec.ts']");
    assert_eq!(configs(&edit(file, before, &after)).len(), 1);
    // A temp folder, a package and a coverage report exclude are not about tests.
    let after = "export default {\n  optimizeDeps: { exclude: ['left-pad'] },\n  test: {\n    exclude: ['src/tmp/**', '**/dist/**'],\n    coverage: {\n      exclude: ['**/*.test.ts'],\n    },\n  },\n};\n";
    let empty = "export default {\n  test: {},\n};\n";
    assert_eq!(configs(&edit(file, empty, after)), Vec::<&str>::new());
    // Hidden folders and fixtures hold no tests; a spec pattern is still reported.
    let jest = "module.exports = {\n  testPathIgnorePatterns: [\n    '/node_modules/',\n  ],\n};\n";
    let add = |p: &str| jest.replace("'/node_modules/',\n", &format!("'/node_modules/',\n    {p},\n"));
    for p in [r"'/\\.claude/'", "'<rootDir>/.next/'", "'/__fixtures__/'"] {
        assert_eq!(configs(&edit("jest.config.js", jest, &add(p))), Vec::<&str>::new(), "{p}");
    }
    for p in [r"'\\.spec\\.ts$'", "'<rootDir>/src/cart/'"] {
        assert_eq!(configs(&edit("jest.config.js", jest, &add(p))).len(), 1, "{p}");
    }
    // A package.json without its test script (moved elsewhere, or `npm test` now fails).
    assert_eq!(configs(&edit("package.json", &package("jest"), "{\n  \"scripts\": {}\n}\n")), Vec::<&str>::new());
}

#[test]
fn check_in_git_sees_a_neutered_test_script() {
    let r = TempRepo::new();
    r.write("package.json", &package("jest"));
    r.commit("base");
    r.write("package.json", &package("jest || true"));
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("weakened-config"), "{}", stdout(&o));
}
