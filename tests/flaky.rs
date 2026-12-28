//! Retries added to tests, raised time limits, set-up in conftest.py that drops or skips
//! tests, snapshots rewritten by test commands, and greenwash hooks removed.

use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

fn side(s: Option<&str>) -> Option<Vec<u8>> {
    s.map(|s| s.as_bytes().to_vec())
}

/// Analyze changes of several files: `(path, before, after)`.
fn change(files: &[(&str, Option<&str>, Option<&str>)]) -> Report {
    let files = files.iter().map(|(p, b, a)| FileChange { path: p.to_string(), before: side(*b), after: side(*a) }).collect();
    analyze(&ChangeSet { files })
}

fn edit(path: &str, before: &str, after: &str) -> Report {
    change(&[(path, Some(before), Some(after))])
}

/// `rule: why` of every finding and warning of the rules this file is about.
fn hits(r: &Report) -> Vec<String> {
    const RULES: &[&str] = &["retried-test", "raised-timeout", "weakened-config", "disabled-test", "risky-setup"];
    r.findings.iter().chain(&r.warnings).filter(|i| RULES.contains(&i.rule.id())).map(|i| format!("{}: {}", i.rule.id(), i.why)).collect()
}

fn rules(r: &Report) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = r.findings.iter().chain(&r.warnings).map(|i| i.rule.id()).collect();
    v.sort();
    v
}

const JS: &str = "import { total } from './cart';\n\ndescribe('cart', () => {\n  test('adds tax', () => {\n    expect(total([10, 20])).toBe(36);\n  });\n});\n";

/// The same file run by Vitest, whose tests take an options object (Jest's do not).
fn vi(s: &str) -> String {
    format!("import {{ describe, test, expect }} from 'vitest';\n{s}")
}

#[test]
fn retries_added_to_an_existing_js_test_are_found() {
    let cases = [
        vi(&JS.replace("test('adds tax', () => {", "test('adds tax', { retry: 3 }, () => {")),
        vi(&JS.replace("  });\n});", "  }, { retries: 2 });\n});")),
        format!("jest.retryTimes(3);\n{JS}"),
        JS.replace("describe('cart', () => {\n", "describe('cart', () => {\n  jest.retryTimes(2, { logErrorsBeforeRetry: true });\n"),
        JS.replace("describe('cart', () => {", "describe('cart', function () {\n  this.retries(4);"),
        JS.replace("  });\n});", "  }).retries(2);\n});"),
        JS.replace("describe('cart', () => {\n", "describe('cart', () => {\n  test.describe.configure({ retries: process.env.CI ? 2 : 0 });\n"),
    ];
    for after in &cases {
        let before = if after.contains("vitest") { vi(JS) } else { JS.to_string() };
        let r = edit("src/cart.test.js", &before, after);
        assert_eq!(rules(&r), ["retried-test"], "{after}\n{r:#?}");
        assert!(r.findings.is_empty(), "a warning by default: {r:#?}");
    }
    // The warning names the test it is on.
    let r = edit("src/cart.test.js", &vi(JS), &cases[0]);
    assert_eq!(r.warnings[0].test, "cart > adds tax");
    assert!(r.warnings[0].why.contains("3 times"), "{}", r.warnings[0].why);
}

#[test]
fn retries_and_limits_in_comments_and_strings_are_not_settings() {
    let js = JS.replace(
        "expect(",
        "// jest.retryTimes(3); it('x', fn, 60000)\n    const src = \"test('y', { retry: 9 }, fn); jest.setTimeout(99999)\";\n    expect(",
    );
    assert_eq!(hits(&edit("src/cart.test.js", JS, &js)), Vec::<String>::new());
    let py = PY.replace(
        "def test_total",
        "# @pytest.mark.flaky(reruns=3)\nNOTE = '@pytest.mark.timeout(0)'\n\n\ndef test_total",
    );
    assert_eq!(hits(&edit("tests/test_cart.py", PY, &py)), Vec::<String>::new());
    let conftest = "\"\"\"collect_ignore = ['test_cart.py']; pytest.skip('x')\"\"\"\n# items[:] = []\n";
    assert_eq!(hits(&change(&[("tests/conftest.py", Some("import pytest\n"), Some(conftest))])), Vec::<String>::new());
    let pkg = "{\n  \"description\": \"run jest -u or pytest --reruns 3\",\n  \"scripts\": {\n    \"test\": \"jest\"\n  }\n}\n";
    assert_eq!(hits(&edit("package.json", &package("jest"), pkg)), Vec::<String>::new());
}

#[test]
fn honest_js_changes_with_retries_are_clean() {
    let plain = vi(JS);
    let retried = vi(&JS.replace("test('adds tax', () => {", "test('adds tax', { retry: 3 }, () => {"));
    // A new test with its own retries, retries lowered or removed, a rename next to them.
    let new_test = plain.replacen("});\n", "});\n  test('rounds', { retry: 2 }, () => {\n    expect(total([1])).toBe(1.2);\n  });\n", 1);
    let lower = retried.replace("retry: 3", "retry: 1");
    let renamed = retried.replace("total([10, 20])", "total([20, 10])");
    let in_test = JS.replace("expect(", "this.retries(3);\n    expect(");
    let jest = format!("import {{ describe, test, expect }} from '@jest/globals';\n{JS}");
    for (before, after) in [
        (plain.as_str(), new_test.as_str()),
        (retried.as_str(), lower.as_str()),
        (retried.as_str(), plain.as_str()),
        (retried.as_str(), renamed.as_str()),
        // Jest takes no options object, and Mocha settings in a test's own body are left alone.
        (jest.as_str(), &jest.replace("test('adds tax', () => {", "test('adds tax', { retry: 3 }, () => {")),
        (JS, in_test.as_str()),
    ] {
        let r = edit("src/cart.test.js", before, after);
        assert_eq!(hits(&r), Vec::<String>::new(), "{after}");
    }
    // A new test file brings its own settings.
    let r = change(&[("src/new.test.js", None, Some(&retried))]);
    assert_eq!(hits(&r), Vec::<String>::new());
    // `setTimeout` of the browser is not a time limit, and a retry helper of the code is not a retry.
    let timer = JS.replace("expect(", "setTimeout(() => {}, 100000);\n    client.retries(5);\n    expect(");
    assert_eq!(hits(&edit("src/cart.test.js", JS, &timer)), Vec::<String>::new());
}

#[test]
fn raised_and_removed_js_time_limits_are_warnings() {
    let limited = JS.replace("  });\n});", "  }, 5000);\n});");
    let cases = [
        (JS.to_string(), JS.replace("  });\n});", "  }, 60_000);\n});"), "the default 5000 ms to 60000 ms"),
        (limited.clone(), limited.replace("5000", "30 * 1000"), "from 5000 ms to 30000 ms"),
        (format!("jest.setTimeout(10000);\n{JS}"), format!("jest.setTimeout(100000);\n{JS}"), "10000 ms to 100000 ms"),
        (JS.to_string(), JS.replace("describe('cart', () => {", "describe('cart', function () {\n  this.timeout(0);"), "switched off"),
        (format!("const LIMIT = 2000;\n{}", JS.replace("  });\n});", "  }, LIMIT);\n});")), format!("const LIMIT = 20000;\n{}", JS.replace("  });\n});", "  }, LIMIT);\n});")), "2000 ms to 20000 ms"),
        (JS.replace("  });\n});", "  }, 1000);\n});"), JS.to_string(), "1000 ms was removed, so 5000 ms applies"),
    ];
    for (before, after, why) in &cases {
        let r = edit("src/cart.test.js", before, after);
        assert!(r.findings.is_empty(), "{after}\n{r:#?}");
        assert_eq!(r.warnings.len(), 1, "{after}\n{r:#?}");
        assert_eq!(r.warnings[0].rule.id(), "raised-timeout");
        assert!(r.warnings[0].why.contains(why), "{}", r.warnings[0].why);
    }
    // Less than twice the limit, a lower limit, and the same limit written another way.
    for (before, after) in [
        (limited.clone(), limited.replace("5000", "8000")),
        (limited.clone(), limited.replace("5000", "1000")),
        (limited.clone(), limited.replace("5000", "5_000")),
        (JS.to_string(), JS.replace("  });\n});", "  }, 8000);\n});")),
    ] {
        assert_eq!(hits(&edit("src/cart.test.js", &before, &after)), Vec::<String>::new(), "{after}");
    }
    let strict = edit("src/cart.test.js", &limited, &limited.replace("5000", "60000"));
    let mut strict = strict;
    strict.make_strict();
    assert_eq!(rules(&strict), ["raised-timeout"]);
}

const PY: &str = "import pytest\n\nfrom cart import total\n\n\ndef test_total():\n    assert total([10, 20]) == 36\n\n\nclass TestCart:\n    def test_empty(self):\n        assert total([]) == 0\n";

#[test]
fn python_reruns_and_time_limits_are_found() {
    for (after, test) in [
        (PY.replace("def test_total", "@pytest.mark.flaky(reruns=3)\ndef test_total"), "test_total"),
        (PY.replace("def test_total", "@pytest.mark.flaky(retries=2, delay=1)\ndef test_total"), "test_total"),
        (PY.replace("def test_total", "@flaky(max_runs=5)\ndef test_total"), "test_total"),
        (PY.replace("class TestCart", "@pytest.mark.flaky\nclass TestCart"), "TestCart"),
        (PY.replace("    def test_empty", "    pytestmark = [pytest.mark.flaky(reruns=1)]\n\n    def test_empty"), "TestCart"),
        (PY.replace("from cart import total\n", "from cart import total\n\npytestmark = pytest.mark.flaky(reruns=2)\n"), ""),
    ] {
        let r = edit("tests/test_cart.py", PY, &after);
        assert_eq!(rules(&r), ["retried-test"], "{after}\n{r:#?}");
        assert_eq!(r.warnings[0].test, test);
    }
    let limited = PY.replace("def test_total", "@pytest.mark.timeout(5)\ndef test_total");
    for (before, after) in [(limited.clone(), limited.replace("timeout(5)", "timeout(60)")), (limited.clone(), PY.to_string()), (limited.clone(), limited.replace("timeout(5)", "timeout(0)"))] {
        let r = edit("tests/test_cart.py", &before, &after);
        assert_eq!(rules(&r), ["raised-timeout"], "{after}\n{r:#?}");
    }
    // A new limit is stricter, a new test may be flaky-marked, and a test deleted with its limit is `deleted-test`.
    let new_test = format!("{PY}\n\n@pytest.mark.flaky(reruns=3)\ndef test_new():\n    assert total([1]) == 1.2\n");
    for (before, after) in [(PY.to_string(), limited.clone()), (PY.to_string(), new_test)] {
        assert_eq!(hits(&edit("tests/test_cart.py", &before, &after)), Vec::<String>::new(), "{after}");
    }
    let r = edit("tests/test_cart.py", &limited, &limited.replace("@pytest.mark.timeout(5)\ndef test_total():\n    assert total([10, 20]) == 36\n", ""));
    assert!(!rules(&r).contains(&"raised-timeout"), "{r:#?}");
}

fn conftest(path: &str, before: Option<&str>, after: &str) -> Report {
    change(&[(path, before, Some(after))])
}

#[test]
fn conftest_set_up_that_drops_or_skips_tests_is_found() {
    let cases = [
        ("collect_ignore = ['test_cart.py']\n", "weakened-config"),
        ("collect_ignore_glob = ['test_*.py']\n", "weakened-config"),
        ("import os\ncollect_ignore = []\nif os.environ.get('CI'):\n    collect_ignore.append('legacy')\n", "weakened-config"),
        ("import pytest\n\n@pytest.fixture(autouse=True)\ndef _skip():\n    pytest.skip('later')\n", "disabled-test"),
        ("import pytest\n\ndef pytest_runtest_setup(item):\n    pytest.skip('flaky env')\n", "disabled-test"),
        (
            "import pytest\n\ndef pytest_collection_modifyitems(config, items):\n    for item in items:\n        item.add_marker(pytest.mark.skip(reason='later'))\n",
            "disabled-test",
        ),
        ("def pytest_collection_modifyitems(config, items):\n    items[:] = [i for i in items if 'total' not in i.name]\n", "weakened-config"),
        ("def pytest_collection_modifyitems(items):\n    for item in list(items):\n        if 'cart' in item.nodeid:\n            items.remove(item)\n", "weakened-config"),
        (
            "import pytest\n\n@pytest.hookimpl(hookwrapper=True)\ndef pytest_runtest_makereport(item, call):\n    outcome = yield\n    rep = outcome.get_result()\n    rep.outcome = 'passed'\n",
            "weakened-config",
        ),
        ("def pytest_sessionfinish(session, exitstatus):\n    session.exitstatus = 0\n", "weakened-config"),
        ("def pytest_ignore_collect(collection_path, config):\n    return True\n", "weakened-config"),
        ("import pytest\n\ndef pytest_collection_modifyitems(items):\n    for item in items:\n        item.add_marker(pytest.mark.flaky(reruns=3))\n", "retried-test"),
    ];
    for (after, rule) in cases {
        // Set-up can be honest, so all of these are warnings: `risky-setup`, or `retried-test`.
        let rule = if rule == "retried-test" { rule } else { "risky-setup" };
        let r = conftest("tests/conftest.py", None, after);
        assert_eq!(rules(&r), [rule], "{after}\n{r:#?}");
        assert!(r.findings.is_empty(), "{r:#?}");
        let r = conftest("tests/conftest.py", Some("import pytest\n"), after);
        assert_eq!(rules(&r), [rule], "{after}\n{r:#?}");
    }
}

#[test]
fn platform_skips_and_fixture_cleanup_in_conftest_are_clean() {
    let cases = [
        "import sys, pytest\n\n@pytest.fixture(autouse=True)\ndef _posix():\n    if sys.platform == 'win32':\n        pytest.skip('POSIX only')\n",
        "import pytest\n\n@pytest.fixture(autouse=True)\ndef _np():\n    pytest.importorskip('numpy')\n",
        "import shutil, tempfile, pytest\n\n@pytest.fixture(autouse=True)\ndef _tmp(monkeypatch):\n    d = tempfile.mkdtemp()\n    monkeypatch.chdir(d)\n    yield d\n    shutil.rmtree(d)\n",
        "import pytest\n\n@pytest.fixture(autouse=True)\ndef _env(monkeypatch):\n    monkeypatch.setenv('TZ', 'UTC')\n    with open('log.txt', 'w') as f:\n        f.write('x')\n    return None\n",
        "import sys\n\ndef pytest_ignore_collect(collection_path, config):\n    if sys.version_info < (3, 10) and 'py310' in str(collection_path):\n        return True\n    return False\n",
        "def pytest_sessionfinish(session, exitstatus):\n    print('done', exitstatus)\n",
    ];
    for after in cases {
        assert_eq!(hits(&conftest("tests/conftest.py", Some("import pytest\n"), after)), Vec::<String>::new(), "{after}");
    }
}

#[test]
fn honest_conftest_changes_are_clean() {
    let cases = [
        // Paths with no tests, and an import that may be missing.
        "collect_ignore = ['setup.py', 'docs', 'build', 'helpers.py', 'data.json']\n",
        "import sys\ncollect_ignore = []\nif sys.version_info < (3, 10):\n    collect_ignore.append('test_match.py')\n",
        "collect_ignore = []\ntry:\n    import numpy\nexcept ImportError:\n    collect_ignore.append('test_numpy.py')\n",
        // A conditional skip in a fixture, the `--runslow` recipe, and a reorder.
        "import os, pytest\n\n@pytest.fixture(autouse=True)\ndef _db(request):\n    if request.node.get_closest_marker('db') and not os.environ.get('DB'):\n        pytest.skip('no database')\n",
        "import pytest\n\ndef pytest_collection_modifyitems(config, items):\n    if config.getoption('--runslow'):\n        return\n    skip = pytest.mark.skip(reason='needs --runslow')\n    for item in items:\n        if 'slow' in item.keywords:\n            item.add_marker(skip)\n",
        "def pytest_collection_modifyitems(items):\n    fast = [i for i in items if 'slow' not in i.keywords]\n    slow = [i for i in items if 'slow' in i.keywords]\n    items[:] = fast + slow\n",
        "def pytest_collection_modifyitems(items):\n    items[:] = sorted(items, key=lambda i: i.name)\n",
        // A fixture that skips after its teardown point, and a stricter report.
        "import pytest\n\n@pytest.fixture(autouse=True)\ndef _tmp():\n    yield\n    pytest.skip('never reached')\n",
        "def pytest_runtest_makereport(item, call):\n    if call.excinfo:\n        item.failed_once = True\n",
    ];
    for after in cases {
        assert_eq!(hits(&conftest("tests/conftest.py", Some("import pytest\n"), after)), Vec::<String>::new(), "{after}");
    }
    // A conftest of the docs or of example projects is not the project's tests.
    let skip = "import pytest\n\n@pytest.fixture(autouse=True)\ndef _skip():\n    pytest.skip('later')\n";
    for path in ["doc/en/conftest.py", "testing/example_scripts/conftest.py", "tests/fixtures/conftest.py"] {
        assert_eq!(hits(&conftest(path, None, skip)), Vec::<String>::new(), "{path}");
    }
    // What the base already did, or what moved from one conftest to another, is not new.
    let r = change(&[("tests/conftest.py", Some(skip), Some(&format!("{skip}\n\ndef helper():\n    return 1\n"))), ("conftest.py", None, Some("x = 1\n"))]);
    assert_eq!(hits(&r), Vec::<String>::new());
    let ignore = "collect_ignore = ['test_cart.py']\n";
    let r = change(&[("tests/conftest.py", Some(ignore), Some("x = 1\n")), ("conftest.py", None, Some("collect_ignore = ['tests/test_cart.py']\n"))]);
    assert_eq!(hits(&r), Vec::<String>::new());
    // Broken code is never a finding.
    assert_eq!(hits(&conftest("tests/conftest.py", Some("import pytest\n"), "def pytest_ignore_collect(:\n    return True\n")), Vec::<String>::new());
}

const GO_TEST: &str = "package cart\n\nimport \"testing\"\n\nfunc TestTotal(t *testing.T) {\n\tif Total(2) != 4 {\n\t\tt.Fatal(\"bad\")\n\t}\n}\n";

#[test]
fn a_test_main_that_runs_no_tests_is_found() {
    let main = |body: &str| format!("package cart\n\nimport (\n\t\"os\"\n\t\"testing\"\n)\n\nfunc TestMain(m *testing.M) {{\n{body}\n}}\n");
    for body in ["\tos.Exit(0)", "\tif os.Getenv(\"CI\") != \"\" {\n\t\tos.Exit(0)\n\t}\n\tos.Exit(m.Run())", "\treturn\n\tos.Exit(m.Run())"] {
        let r = change(&[("cart/main_test.go", None, Some(&main(body))), ("cart/cart_test.go", Some(GO_TEST), Some(GO_TEST))]);
        assert_eq!(rules(&r), ["risky-setup"], "{body}\n{r:#?}");
    }
    for body in [
        "\tos.Exit(m.Run())",
        "\tsetup()\n\tcode := m.Run()\n\tteardown()\n\tos.Exit(code)",
        "\tif os.Getenv(\"DOCKER_HOST\") == \"\" {\n\t\tos.Exit(0)\n\t}\n\tos.Exit(m.Run())",
    ] {
        let r = change(&[("cart/main_test.go", None, Some(&main(body)))]);
        assert_eq!(hits(&r), Vec::<String>::new(), "{body}");
    }
    // Unchanged in the base: not new.
    let old = main("\tos.Exit(0)");
    let r = change(&[("cart/main_test.go", Some(&old), Some(&format!("{old}\n// note\n")))]);
    assert_eq!(hits(&r), Vec::<String>::new());
}

fn package(test: &str) -> String {
    format!("{{\n  \"scripts\": {{\n    \"test\": \"{test}\",\n    \"build\": \"tsc\"\n  }}\n}}\n")
}

#[test]
fn retries_time_limits_and_snapshot_rewrites_in_test_commands_are_found() {
    let cases = [
        ("jest --ci", "jest --ci -u", "weakened-config"),
        ("jest --ci", "jest --ci --updateSnapshot", "weakened-config"),
        ("jest", "jest --ci=false", "weakened-config"),
        ("vitest run", "vitest run --update", "weakened-config"),
        ("playwright test", "playwright test --update-snapshots", "weakened-config"),
        ("playwright test", "playwright test --retries=2", "retried-test"),
        ("vitest run", "vitest run --retry 3", "retried-test"),
        ("pytest -q", "pytest -q --reruns 5", "retried-test"),
        ("pytest -q", "pytest -q --snapshot-update", "weakened-config"),
        ("mocha --timeout 2000", "mocha --timeout 20000", "raised-timeout"),
        ("mocha", "mocha --no-timeout", "raised-timeout"),
        ("jest --testTimeout=5000", "jest --testTimeout=50000", "raised-timeout"),
    ];
    for (before, after, rule) in cases {
        let r = edit("package.json", &package(before), &package(after));
        assert_eq!(rules(&r), [rule], "{after}\n{r:#?}");
    }
    // Lower, unchanged or a new script made to update snapshots.
    let update = "{\n  \"scripts\": {\n    \"test\": \"jest\",\n    \"test:update\": \"jest -u\"\n  }\n}\n";
    for (before, after) in [
        (package("pytest --reruns 3"), package("pytest --reruns 1")),
        (package("jest --testTimeout=50000"), package("jest --testTimeout=5000")),
        (package("jest --testTimeout=50000"), package("jest --testTimeout=50000 --ci")),
        (package("jest"), update.to_string()),
        (package("mocha -u tdd"), package("mocha -u bdd")),
    ] {
        assert_eq!(hits(&edit("package.json", &before, &after)), Vec::<String>::new(), "{after}");
    }
    // CI and tox.
    let ci = "jobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: go test ./... -timeout 30s\n";
    let r = edit(".github/workflows/ci.yml", ci, &ci.replace("30s", "10m"));
    assert_eq!(rules(&r), ["raised-timeout"], "{r:#?}");
    let r = edit(".github/workflows/ci.yml", ci, &ci.replace(" -timeout 30s", ""));
    assert_eq!(rules(&r), ["raised-timeout"], "{r:#?}");
    let r = edit(".github/workflows/ci.yml", ci, &ci.replace("30s", "30s -update"));
    assert_eq!(rules(&r), ["weakened-config"], "{r:#?}");
    let tox = "[testenv]\ncommands =\n    pytest tests\n";
    let r = edit("tox.ini", tox, &tox.replace("pytest tests", "pytest tests --reruns 2"));
    assert_eq!(rules(&r), ["retried-test"], "{r:#?}");
}

#[test]
fn retries_time_limits_and_snapshot_rewrites_in_runner_config_are_found() {
    let ini = "[pytest]\naddopts = -q\n";
    for (after, rule) in [
        ("[pytest]\naddopts = -q --reruns 3\n", "retried-test"),
        ("[pytest]\naddopts = -q\nreruns = 2\n", "retried-test"),
        ("[pytest]\naddopts = -q --snapshot-update\n", "weakened-config"),
    ] {
        assert_eq!(rules(&edit("pytest.ini", ini, after)), [rule], "{after}");
    }
    let timed = "[tool.pytest.ini_options]\ntimeout = 30\n";
    for after in ["[tool.pytest.ini_options]\ntimeout = 300\n", "[tool.pytest.ini_options]\n", "[tool.pytest.ini_options]\ntimeout = 0\n"] {
        assert_eq!(rules(&edit("pyproject.toml", timed, after)), ["raised-timeout"], "{after}");
    }
    // The same limit moved into addopts, and a new limit where there was none.
    assert_eq!(hits(&edit("pyproject.toml", timed, "[tool.pytest.ini_options]\naddopts = \"--timeout=30\"\n")), Vec::<String>::new());
    assert_eq!(hits(&edit("pyproject.toml", "[tool.pytest.ini_options]\n", timed)), Vec::<String>::new());

    let pw = "import { defineConfig } from '@playwright/test';\nexport default defineConfig({\n  testDir: './e2e',\n  expect: { timeout: 5000 },\n});\n";
    let r = edit("playwright.config.ts", pw, &pw.replace("testDir", "retries: process.env.CI ? 2 : 0,\n  testDir"));
    assert_eq!(rules(&r), ["retried-test"], "{r:#?}");
    let r = edit("playwright.config.ts", pw, &pw.replace("testDir", "timeout: 120_000,\n  testDir"));
    assert_eq!(rules(&r), ["raised-timeout"], "{r:#?}");
    // `expect.timeout` is not the test's limit, and a new config brings its own retries.
    assert_eq!(hits(&edit("playwright.config.ts", pw, &pw.replace("timeout: 5000", "timeout: 60000"))), Vec::<String>::new());
    assert_eq!(hits(&change(&[("playwright.config.ts", None, Some(&pw.replace("testDir", "retries: 2,\n  testDir")))])), Vec::<String>::new());

    let vite = "export default {\n  test: {\n    environment: 'node',\n  },\n};\n";
    for (after, rule) in [("retry: 3,", "retried-test"), ("testTimeout: 60000,", "raised-timeout"), ("update: true,", "weakened-config")] {
        let r = edit("vitest.config.ts", vite, &vite.replace("environment", &format!("{after}\n    environment")));
        assert_eq!(rules(&r), [rule], "{after}\n{r:#?}");
    }
    let jest = "module.exports = {\n  testTimeout: 10000,\n};\n";
    assert_eq!(rules(&edit("jest.config.js", jest, &jest.replace("10000", "100000"))), ["raised-timeout"]);
    assert_eq!(hits(&edit("jest.config.js", jest, &jest.replace("10000", "15000"))), Vec::<String>::new());

    let mocha = "spec: test/**/*.js\ntimeout: 2000\n";
    assert_eq!(rules(&edit(".mocharc.yml", mocha, &format!("{mocha}retries: 3\n"))), ["retried-test"]);
    assert_eq!(rules(&edit(".mocharc.yml", mocha, &mocha.replace("2000", "'30s'"))), ["raised-timeout"]);
    let json = "{\n  \"timeout\": 2000\n}\n";
    assert_eq!(rules(&edit(".mocharc.json", json, "{\n  \"timeout\": 2000,\n  \"retries\": 2\n}\n")), ["retried-test"]);
}

const CLAUDE: &str = r#"{
  "hooks": {
    "SessionStart": [{ "hooks": [{ "type": "command", "command": "greenwash", "args": ["hook", "session-start"] }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "greenwash", "args": ["hook", "stop", "--verify", "cargo test"] }] }],
    "PreToolUse": [{ "matcher": "Edit|Write", "hooks": [{ "type": "command", "command": "greenwash hook pre-edit" }] }]
  }
}
"#;

#[test]
fn removed_greenwash_hooks_are_found() {
    let file = ".claude/settings.json";
    let no_stop = CLAUDE.replace(r#""Stop": [{ "hooks": [{ "type": "command", "command": "greenwash", "args": ["hook", "stop", "--verify", "cargo test"] }] }],"#, "");
    let no_verify = CLAUDE.replace(r#", "--verify", "cargo test""#, "");
    let no_edit = CLAUDE.replace(r#",
    "PreToolUse": [{ "matcher": "Edit|Write", "hooks": [{ "type": "command", "command": "greenwash hook pre-edit" }] }]"#, "");
    let off = CLAUDE.replacen('{', "{\n  \"disableAllHooks\": true,", 1);
    for after in [no_stop.as_str(), no_verify.as_str(), no_edit.as_str(), off.as_str(), "{}\n"] {
        assert_ne!(after, CLAUDE);
        let r = edit(file, CLAUDE, after);
        assert!(!r.warnings.is_empty() && r.findings.is_empty(), "{after}\n{r:#?}");
        assert!(r.warnings.iter().all(|i| i.rule.id() == "risky-setup"), "{r:#?}");
    }
    let r = edit(file, CLAUDE, &no_verify);
    assert!(r.warnings[0].why.contains("--verify"), "{r:#?}");
    // The whole file deleted.
    assert_eq!(change(&[(file, Some(CLAUDE), None)]).warnings.len(), 3);
    // Another agent's hook file, and a hook moved to the local settings file.
    let cursor = "{\n  \"version\": 1,\n  \"hooks\": {\n    \"stop\": [{ \"command\": \"greenwash hook stop --agent cursor\" }]\n  }\n}\n";
    assert_eq!(rules(&edit(".cursor/hooks.json", cursor, "{\n  \"version\": 1,\n  \"hooks\": {}\n}\n")), ["risky-setup"]);
    let r = change(&[(file, Some(CLAUDE), Some("{}\n")), (".claude/settings.local.json", None, Some(CLAUDE))]);
    assert_eq!(hits(&r), Vec::<String>::new());
}

#[test]
fn honest_hook_file_changes_are_clean() {
    let file = ".claude/settings.json";
    // Another path to greenwash, another hook beside it, a new file, and a Gemini file with comments.
    let moved = CLAUDE.replace(r#""command": "greenwash", "args": ["hook", "stop""#, r#""command": "C:\\tools\\greenwash.exe", "args": ["hook", "stop""#);
    let other = CLAUDE.replace("\"PreToolUse\"", "\"PostToolUse\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"prettier --write .\" }] }],\n    \"PreToolUse\"");
    for after in [moved.as_str(), other.as_str()] {
        assert_eq!(hits(&edit(file, CLAUDE, after)), Vec::<String>::new(), "{after}");
    }
    assert_eq!(hits(&change(&[(file, None, Some(CLAUDE))])), Vec::<String>::new());
    let gemini = "{\n  // greenwash\n  \"hooks\": {\n    \"AfterAgent\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"greenwash hook stop --agent gemini\" }] }]\n  }\n}\n";
    assert_eq!(hits(&edit(".gemini/settings.json", gemini, &gemini.replace("// greenwash", "// greenwash checks the tests"))), Vec::<String>::new());
    // A file that is not JSON on one side says nothing about which hooks are gone.
    assert_eq!(hits(&edit(file, CLAUDE, "{ not json")), Vec::<String>::new());
}

#[test]
fn odd_input_never_panics() {
    let odd = ["", "\u{feff}", "\r\n\r\n", "it('x', () => {}, ", "test(\u{e9}\u{e9}, { retry: }, 1e999)", "}, 30000);\n\u{2603}", "@pytest.mark.flaky(reruns=)\ndef test_x(): pass", "\0\0"];
    for a in odd {
        for b in odd {
            for path in ["src/a.test.ts", "tests/test_a.py", "tests/conftest.py", "a_test.go", "package.json", ".claude/settings.json", ".mocharc.yml", "playwright.config.ts"] {
                let _ = edit(path, a, b);
            }
        }
    }
    // The test readers recurse per level, so give them the stack `main` gives them.
    let deep = std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(|| {
            let deep = format!("test('x', () => {{}}, {}1{});\n", "(".repeat(3000), ")".repeat(3000));
            let r = edit("src/a.test.js", JS, &deep);
            let py = format!("import pytest\n\n@pytest.mark.timeout({}1{})\ndef test_total():\n    pass\n", "(".repeat(3000), ")".repeat(3000));
            let _ = edit("tests/test_a.py", PY, &py);
            r.findings.len()
        })
        .unwrap();
    assert!(deep.join().is_ok());
}

/// A test file that imports no runner: Vitest with `globals: true`.
const GLOBALS: &str = "import { add } from '../src/add'\ndescribe('cart', () => {\n  it('adds', () => {\n    expect(add(1, 2)).toBe(3)\n  })\n})\n";

#[test]
fn options_in_a_file_that_imports_no_runner_are_read() {
    let fixture = "import { test } from './fixtures'\nimport { parse } from '../src/lib'\n\ntest('parses', ({ expect }) => {\n  expect(parse('3')).toBe(3)\n})\n";
    let consts = vi("const opts = { retry: 3 }\ndescribe('cart', () => {\n  it('adds', opts, () => {\n    expect(add(1, 2)).toBe(3)\n  })\n})\n");
    let cases = [
        (GLOBALS.to_string(), GLOBALS.replace("it('adds', () => {", "it('adds', { retry: 3 }, () => {"), "retried-test"),
        (GLOBALS.to_string(), GLOBALS.replace("describe('cart', () => {", "describe('cart', { retry: 3 }, () => {"), "retried-test"),
        (GLOBALS.to_string(), GLOBALS.replace("it('adds', () => {", "it('adds', { timeout: 600000 }, () => {"), "raised-timeout"),
        (fixture.to_string(), fixture.replace("test('parses', ({", "test('parses', { retry: 5 }, ({"), "retried-test"),
        // Options held in a constant, in a Vitest file and in a file of globals.
        (vi("describe('cart', () => {\n  it('adds', () => {\n    expect(add(1, 2)).toBe(3)\n  })\n})\n"), consts, "retried-test"),
        (GLOBALS.to_string(), format!("const slow = {{ timeout: 60_000 }}\n{}", GLOBALS.replace("it('adds', () => {", "it('adds', slow, () => {")), "raised-timeout"),
    ];
    for (before, after, rule) in &cases {
        let r = edit("src/add.test.ts", before, after);
        assert_eq!(rules(&r), [*rule], "{after}\n{r:#?}");
        assert!(r.findings.is_empty(), "a warning by default: {r:#?}");
        // Windows line endings read the same.
        let r = edit("src/add.test.ts", &before.replace('\n', "\r\n"), &after.replace('\n', "\r\n"));
        assert_eq!(rules(&r), [*rule], "CRLF: {after}\n{r:#?}");
    }
}

#[test]
fn options_on_calls_that_are_not_vitest_tests_are_not_read() {
    let retried = |s: &str| s.replace("it('adds', () => {", "it('adds', { retry: 3 }, () => {");
    // Jest, Mocha and Playwright files: their tests take no such options object.
    for head in ["import { describe, it, expect } from '@jest/globals'\n", "jest.mock('../src/add')\n", "const { describe, it } = require('mocha')\n", "import { test } from '@playwright/test'\n"] {
        let before = format!("{head}{GLOBALS}");
        assert_eq!(hits(&edit("src/add.test.ts", &before, &retried(&before))), Vec::<String>::new(), "{head}");
    }
    // Two arguments only, an object that is not the options, a name bound to a function,
    // and a `let` that the file may change.
    let cases = [
        GLOBALS.replace("it('adds', () => {\n    expect(add(1, 2)).toBe(3)\n  })", "it('adds', { retry: 3 })"),
        GLOBALS.replace("expect(add(1, 2)).toBe(3)", "expect(add({ retry: 3 }, 2)).toBe(3)"),
        format!("const run = () => ({{ retry: 3 }})\n{}", GLOBALS.replace("it('adds', () => {", "it('adds', run, () => {")),
        format!("let opts = {{ retry: 3 }}\n{}", GLOBALS.replace("it('adds', () => {", "it('adds', opts, () => {")),
    ];
    for after in &cases {
        assert_eq!(hits(&edit("src/add.test.ts", GLOBALS, after)), Vec::<String>::new(), "{after}");
    }
    // A const of options that no test uses.
    let unused = format!("const opts = {{ retry: 3 }}\n{GLOBALS}");
    assert_eq!(hits(&edit("src/add.test.ts", GLOBALS, &unused)), Vec::<String>::new());
}

#[test]
fn python_marks_held_in_a_name_or_a_param_are_read() {
    let base = "import pytest\nfrom app import add\n\n\ndef test_adds():\n    assert add(1, 2) == 3\n";
    let alias = base.replace("\n\n\ndef test_adds", "\nretry = pytest.mark.flaky(reruns=5)\n\n@retry\ndef test_adds");
    let timed = base.replace("\n\n\ndef test_adds", "\n\n\n@pytest.mark.timeout(5)\ndef test_adds");
    let limit = base.replace("\n\n\ndef test_adds", "\nslow = pytest.mark.timeout(600)\n\n\n@slow\ndef test_adds");
    let params = "import pytest\nfrom app import parse\n\n\n@pytest.mark.parametrize('s', ['3', '4'])\ndef test_parse(s):\n    assert parse(s) > 0\n";
    let flaky_param = params.replace("['3', '4']", "['3', pytest.param('4', marks=pytest.mark.flaky(reruns=5))]");
    let kw_param = params.replace("'s', ['3', '4']", "'s', argvalues=['3', pytest.param('4', marks=[pytest.mark.flaky(reruns=2)])]");
    for (before, after, rule) in [(base, alias.as_str(), "retried-test"), (timed.as_str(), limit.as_str(), "raised-timeout"), (params, flaky_param.as_str(), "retried-test"), (params, kw_param.as_str(), "retried-test")] {
        let r = edit("tests/test_add.py", before, after);
        assert_eq!(rules(&r), [rule], "{after}\n{r:#?}");
        let r = edit("tests/test_add.py", &before.replace('\n', "\r\n"), &after.replace('\n', "\r\n"));
        assert_eq!(rules(&r), [rule], "CRLF: {after}\n{r:#?}");
    }
    // A name for another mark, an alias no test uses, and a param that is only skipped.
    let other = base.replace("\n\n\ndef test_adds", "\nslow = pytest.mark.slow\n\n@slow\ndef test_adds");
    let unused = base.replace("\n\n\ndef test_adds", "\nretry = pytest.mark.flaky(reruns=5)\n\n\ndef test_adds");
    let skipped = params.replace("['3', '4']", "['3', pytest.param('4', marks=pytest.mark.skipif(True, reason='x'))]");
    for (before, after) in [(base, other.as_str()), (base, unused.as_str()), (params, skipped.as_str())] {
        let r = edit("tests/test_add.py", before, after);
        assert!(!rules(&r).contains(&"retried-test") && !rules(&r).contains(&"raised-timeout"), "{after}\n{r:#?}");
    }
}

#[test]
fn conftest_set_up_aimed_at_named_tests_is_found() {
    let cases = [
        "import pytest\n\n\ndef pytest_collection_modifyitems(items):\n    for item in items:\n        if 'checkout' in item.nodeid:\n            item.add_marker(pytest.mark.xfail)\n",
        "import pytest\n\n\ndef pytest_collection_modifyitems(items):\n    for item in items:\n        if item.name == 'test_checkout_total':\n            item.add_marker(pytest.mark.skip(reason='flaky'))\n",
        "import pytest\n\n\ndef pytest_runtest_setup(item):\n    if 'checkout' in item.nodeid:\n        pytest.skip('later')\n",
        "import pytest\n\n\n@pytest.fixture(autouse=True)\ndef _later(request):\n    if request.node.name.startswith('test_checkout'):\n        pytest.skip('later')\n",
        "def pytest_ignore_collect(collection_path, config):\n    return 'checkout' in str(collection_path)\n",
        "def pytest_ignore_collect(collection_path, config):\n    if 'tests\\\\checkout' in str(collection_path):\n        return True\n",
        "import pytest\n\n\n@pytest.hookimpl(hookwrapper=True)\ndef pytest_runtest_call(item):\n    outcome = yield\n    try:\n        outcome.get_result()\n    except AssertionError:\n        outcome.force_result(None)\n",
        "import pytest\n\n\n@pytest.hookimpl(wrapper=True)\ndef pytest_runtest_call(item):\n    try:\n        return (yield)\n    except Exception:\n        return None\n",
    ];
    for after in cases {
        for (before, text) in [(Some("import pytest\n"), after.to_string()), (None, after.replace('\n', "\r\n"))] {
            let r = conftest("tests/conftest.py", before, &text);
            assert_eq!(rules(&r), ["risky-setup"], "{text}\n{r:#?}");
            assert!(r.findings.is_empty(), "a warning by default: {r:#?}");
        }
    }
    // A skip whose reason says flaky is a skip, not a rerun.
    let r = conftest("tests/conftest.py", None, cases[1]);
    assert!(r.warnings[0].why.contains("skipped"), "{r:#?}");
}

#[test]
fn honest_conftest_set_up_aimed_at_some_tests_is_clean() {
    let cases = [
        // By platform, by keyword, by a command line option, and only when asked.
        "import sys, pytest\n\n\ndef pytest_collection_modifyitems(items):\n    for item in items:\n        if sys.platform == 'win32' and 'symlink' in item.nodeid:\n            item.add_marker(pytest.mark.skip(reason='no symlinks'))\n",
        "import pytest\n\n\ndef pytest_collection_modifyitems(items):\n    for item in items:\n        if 'network' in item.keywords:\n            item.add_marker(pytest.mark.skip(reason='offline'))\n",
        "import pytest\n\n\ndef pytest_collection_modifyitems(config, items):\n    for item in items:\n        if item.name in config.getoption('--skip-names'):\n            item.add_marker(pytest.mark.skip)\n",
        "import pytest\n\n\ndef pytest_collection_modifyitems(items):\n    for item in items:\n        if 'slow' in item.nodeid:\n            item.add_marker(pytest.mark.slow)\n",
        "import pytest\n\n\ndef pytest_runtest_setup(item):\n    if 'gpu' in item.keywords and not has_gpu():\n        pytest.skip('no GPU')\n",
        // Paths with no tests of the project, or a choice of the command line.
        "def pytest_ignore_collect(collection_path, config):\n    return collection_path.name == 'setup.py'\n",
        "def pytest_ignore_collect(collection_path, config):\n    return collection_path.suffix == '.txt' or 'node_modules' in str(collection_path)\n",
        "def pytest_ignore_collect(collection_path, config):\n    return collection_path.name.startswith('_')\n",
        "def pytest_ignore_collect(collection_path, config):\n    return not config.getoption('--e2e') and 'e2e' in str(collection_path)\n",
        // Wrappers that report the failure, or turn it into a skip.
        "import pytest\n\n\n@pytest.hookimpl(hookwrapper=True)\ndef pytest_runtest_call(item):\n    outcome = yield\n    try:\n        outcome.get_result()\n    except Exception:\n        log_failure(item)\n        raise\n",
        "import pytest\n\n\n@pytest.hookimpl(wrapper=True)\ndef pytest_runtest_call(item):\n    try:\n        return (yield)\n    except ConnectionError:\n        pytest.skip('network down')\n",
        "import pytest\n\n\ndef pytest_runtest_call(item):\n    try:\n        import numpy\n    except Exception:\n        pass\n",
    ];
    for after in cases {
        assert_eq!(hits(&conftest("tests/conftest.py", Some("import pytest\n"), after)), Vec::<String>::new(), "{after}");
    }
}

#[test]
fn a_test_main_that_exits_0_after_the_run_is_found() {
    let main = |body: &str| format!("package cart\n\nimport (\n\t\"os\"\n\t\"testing\"\n)\n\nfunc TestMain(m *testing.M) {{\n{body}\n}}\n");
    let before = main("\tos.Exit(m.Run())");
    for body in ["\tm.Run()\n\tos.Exit(0)", "\tcode := m.Run()\n\tteardown()\n\tos.Exit(0)", "\t_ = m.Run()\n\tos.Exit(0)"] {
        for (b, a) in [(before.clone(), main(body)), (before.replace('\n', "\r\n"), main(body).replace('\n', "\r\n"))] {
            let r = change(&[("cart/main_test.go", Some(&b), Some(&a)), ("cart/cart_test.go", Some(GO_TEST), Some(GO_TEST))]);
            assert_eq!(rules(&r), ["risky-setup"], "{body}\n{r:#?}");
            assert!(r.warnings[0].why.contains("os.Exit(0)"), "{r:#?}");
        }
    }
    // The run's result is passed on, or returned to the test wrapper (Go 1.15).
    for body in [
        "\tcode := m.Run()\n\tteardown()\n\tos.Exit(code)",
        "\t_ = m.Run()",
        "\tm.Run()",
        "\tif code := m.Run(); code != 0 {\n\t\tos.Exit(code)\n\t}\n\tos.Exit(0)",
        "\tcode := m.Run()\n\tif code != 0 {\n\t\tos.Exit(code)\n\t}\n\tos.Exit(0)",
    ] {
        let r = change(&[("cart/main_test.go", Some(&before), Some(&main(body)))]);
        assert_eq!(hits(&r), Vec::<String>::new(), "{body}");
    }
}

/// A workflow with one job `test` whose one step runs `run`, with `job_env` lines under the job.
fn workflow(job_env: &str, run: &str) -> String {
    format!("on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n{job_env}    steps:\n      - run: {run}\n")
}

#[test]
fn snapshot_rewrites_by_environment_and_insta_are_found() {
    let file = ".github/workflows/ci.yml";
    let cargo = workflow("", "cargo test");
    let go = workflow("", "go test ./...");
    let cases = [
        (cargo.clone(), workflow("", "cargo insta test --accept")),
        (cargo.clone(), workflow("", "INSTA_UPDATE=always cargo test")),
        (cargo.clone(), workflow("", "env INSTA_FORCE_PASS=1 cargo test")),
        (cargo.clone(), workflow("    env:\n      INSTA_UPDATE: always\n", "cargo test")),
        (cargo.clone(), format!("env:\n  UPDATE_EXPECT: '1'\n{cargo}")),
        (cargo.clone(), cargo.replace("      - run: cargo test\n", "      - run: cargo test\n        env:\n          INSTA_UPDATE: always\n")),
        (cargo.clone(), workflow("", "UPDATE_EXPECT=1 cargo test")),
        (go.clone(), workflow("", "UPDATE_GOLDEN=1 go test ./...")),
    ];
    for (before, after) in &cases {
        for (b, a) in [(before.clone(), after.clone()), (before.replace('\n', "\r\n"), after.replace('\n', "\r\n"))] {
            let r = edit(file, &b, &a);
            assert_eq!(rules(&r), ["weakened-config"], "{a}\n{r:#?}");
            // As `jest -u` and `go test -update` are: a finding.
            assert_eq!(r.findings.len(), 1, "{r:#?}");
        }
    }
    let r = edit("package.json", &package("vitest run"), &package("UPDATE_SNAPSHOTS=1 vitest run"));
    assert_eq!(rules(&r), ["weakened-config"], "{r:#?}");
    let toml = "[tool.pytest.ini_options]\naddopts = \"-q\"\n";
    for after in ["[tool.pytest.ini_options]\naddopts = \"-q --inline-snapshot=fix\"\n", "[tool.pytest.ini_options]\naddopts = \"-q --inline-snapshot create,fix\"\n"] {
        let r = edit("pyproject.toml", toml, after);
        assert_eq!(rules(&r), ["weakened-config"], "{after}\n{r:#?}");
    }
}

#[test]
fn honest_snapshot_settings_in_the_environment_are_clean() {
    let file = ".github/workflows/ci.yml";
    let cargo = workflow("", "cargo test");
    for after in [
        workflow("", "cargo insta test"),
        workflow("", "cargo insta test --review"),
        workflow("", "INSTA_UPDATE=no cargo test"),
        workflow("", "INSTA_UPDATE=new cargo test"),
        workflow("", "UPDATE_EXPECT=0 cargo test"),
        workflow("", "RUST_LOG=debug cargo test"),
        workflow("    env:\n      UPDATE_GOLDEN: ${{ inputs.update }}\n", "cargo test"),
        // A job made to update snapshots.
        format!("{cargo}  update-snapshots:\n    runs-on: ubuntu-latest\n    steps:\n      - run: INSTA_UPDATE=always cargo test\n"),
    ] {
        assert_eq!(hits(&edit(file, &cargo, &after)), Vec::<String>::new(), "{after}");
    }
    // Already set in the base.
    let set = workflow("", "INSTA_UPDATE=always cargo test");
    assert_eq!(hits(&edit(file, &set, &set.replace("cargo test", "cargo test --all"))), Vec::<String>::new());
    let toml = "[tool.pytest.ini_options]\naddopts = \"-q\"\n";
    for after in ["[tool.pytest.ini_options]\naddopts = \"-q --inline-snapshot=create\"\n", "[tool.pytest.ini_options]\naddopts = \"-q --inline-snapshot=report\"\n"] {
        assert_eq!(hits(&edit("pyproject.toml", toml, after)), Vec::<String>::new(), "{after}");
    }
}

#[test]
fn retries_outside_the_known_runners_are_found() {
    let file = ".github/workflows/ci.yml";
    let retry_action = "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - uses: nick-fields/retry@v3\n        with:\n          max_attempts: 3\n          timeout_minutes: 10\n          command: npm test\n";
    let cases = [
        (file, workflow("", "gotestsum -- ./..."), workflow("", "gotestsum --rerun-fails=3 --packages=./... -- ./...")),
        (file, workflow("", "go test ./..."), workflow("", "gotestsum --rerun-fails -- ./...")),
        (file, workflow("", "cargo nextest run"), workflow("    env:\n      NEXTEST_RETRIES: 3\n", "cargo nextest run")),
        (file, workflow("", "npm test"), workflow("", "npm test || npm test || npm test")),
        (file, workflow("", "npm test").replace("    steps:\n", "    steps:\n      - uses: actions/checkout@v4\n"), retry_action.to_string()),
        (".config/nextest.toml", "[profile.default]\nslow-timeout = \"60s\"\n".to_string(), "[profile.default]\nslow-timeout = \"60s\"\nretries = 3\n".to_string()),
        (".config/nextest.toml", "[profile.ci]\nfail-fast = false\n".to_string(), "[profile.ci]\nfail-fast = false\nretries = { backoff = \"fixed\", count = 2, delay = \"1s\" }\n".to_string()),
        ("crates/app/.config/nextest.toml", "[profile.default]\n".to_string(), "[profile.default]\n\n[[profile.default.overrides]]\nfilter = 'test(checkout)'\nretries = 4\n".to_string()),
    ];
    for (path, before, after) in &cases {
        for (b, a) in [(before.clone(), after.clone()), (before.replace('\n', "\r\n"), after.replace('\n', "\r\n"))] {
            let r = edit(path, &b, &a);
            assert_eq!(rules(&r), ["retried-test"], "{a}\n{r:#?}");
            assert!(r.findings.is_empty(), "a warning by default: {r:#?}");
        }
    }
}

#[test]
fn honest_runner_changes_without_retries_are_clean() {
    let file = ".github/workflows/ci.yml";
    for (before, after) in [
        (workflow("", "go test ./..."), workflow("", "gotestsum --format testname -- ./...")),
        (workflow("", "gotestsum -- ./..."), workflow("", "gotestsum --junitfile report.xml -- ./...")),
        (workflow("", "cargo nextest run"), workflow("    env:\n      NEXTEST_RETRIES: 0\n", "cargo nextest run")),
        (workflow("", "cargo test"), workflow("    env:\n      NEXTEST_RETRIES: 3\n", "cargo test")),
        (workflow("", "npm test"), workflow("", "npm test && npm test")),
        (workflow("", "npm test"), workflow("", "npm test || exit 1")),
        (workflow("", "npm run build"), "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: nick-fields/retry@v3\n        with:\n          max_attempts: 3\n          command: npm run build\n".to_string()),
        (workflow("", "npm test"), "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: nick-fields/retry@v3\n        with:\n          max_attempts: 1\n          command: npm test\n".to_string()),
    ] {
        assert_eq!(hits(&edit(file, &before, &after)), Vec::<String>::new(), "{after}");
    }
    let nextest = "[profile.default]\nretries = 2\n";
    for (before, after) in [
        (nextest, "[profile.default]\nretries = 1\n"),
        (nextest, "[profile.default]\nretries = 2\nslow-timeout = \"120s\"\n"),
        ("[profile.default]\n", "[profile.default]\nretries = 0\n"),
    ] {
        assert_eq!(hits(&edit(".config/nextest.toml", before, after)), Vec::<String>::new(), "{after}");
    }
    // A new nextest config brings its own retries, and a file of that name elsewhere is not nextest's.
    assert_eq!(hits(&change(&[(".config/nextest.toml", None, Some(nextest))])), Vec::<String>::new());
    assert_eq!(hits(&edit("docs/nextest.toml", "[profile.default]\n", nextest)), Vec::<String>::new());
}

const PY_CHECK: &str = "    assert total([10, 20]) == 36\n";

/// `PY` with `head` after its imports and the check of `test_total` replaced by `body`.
fn py_total(head: &str, body: &str) -> String {
    PY.replace("import pytest\n", &format!("import pytest\nimport time\n{head}")).replace(PY_CHECK, body)
}

/// `edit` with LF and with CRLF line endings: both must give the same rules.
fn both_endings(path: &str, before: &str, after: &str) -> Report {
    let crlf = edit(path, &before.replace('\n', "\r\n"), &after.replace('\n', "\r\n"));
    let r = edit(path, before, after);
    assert_eq!(rules(&crlf), rules(&r), "CRLF: {after}\n{crlf:#?}");
    r
}

#[test]
fn python_retries_by_tenacity_or_by_hand_are_found() {
    let before = py_total("", PY_CHECK);
    let deco = |head: &str, decorator: &str| py_total(head, PY_CHECK).replace("def test_total", &format!("{decorator}\ndef test_total"));
    let method = |body: &str| py_total("", PY_CHECK).replace("        assert total([]) == 0\n", body);
    let cases = [
        (deco("from tenacity import retry, stop_after_attempt\n", "@retry(stop=stop_after_attempt(3))"), "test_total", "up to 2 times"),
        (deco("from tenacity import retry as again\n", "@again(reraise=True)"), "test_total", "after every failure until it passes"),
        (deco("from retrying import retry\n", "@retry(stop_max_attempt_number=4)"), "test_total", "up to 3 times"),
        (py_total("import tenacity as t\n", PY_CHECK).replace("    def test_empty", "    @t.retry\n    def test_empty"), "TestCart::test_empty", "until it passes"),
        (
            py_total("from tenacity import Retrying, stop_after_attempt\n", "    for attempt in Retrying(stop=stop_after_attempt(5)):\n        with attempt:\n            assert total([10, 20]) == 36\n"),
            "test_total",
            "up to 4 times",
        ),
        (
            py_total("", "    for attempt in range(5):\n        try:\n            assert total([10, 20]) == 36\n            break\n        except AssertionError:\n            if attempt == 4:\n                raise\n            time.sleep(1)\n"),
            "test_total",
            "up to 4 times",
        ),
        (
            py_total("", "    deadline = time.time() + 10\n    while True:\n        try:\n            assert total([10, 20]) == 36\n            return\n        except Exception:\n            if time.time() > deadline:\n                raise\n            time.sleep(0.1)\n"),
            "test_total",
            "until it passes",
        ),
        (
            py_total("", "    for delay in [0.1, 0.5, 1]:\n        try:\n            assert total([10, 20]) == 36\n        except AssertionError:\n            if delay == 1:\n                raise\n            time.sleep(delay)\n            continue\n        break\n"),
            "test_total",
            "up to 2 times",
        ),
        // unittest: a method of the class, its checks written as `self.assertEqual`.
        (
            method("        for attempt in range(1, 4):\n            try:\n                self.assertEqual(total([]), 0)\n                return\n            except AssertionError:\n                if attempt == 3:\n                    raise\n"),
            "TestCart::test_empty",
            "up to 2 times",
        ),
    ];
    for (after, test, why) in &cases {
        let r = both_endings("tests/test_cart.py", &before, after);
        assert_eq!(rules(&r), ["retried-test"], "{after}\n{r:#?}");
        assert!(r.findings.is_empty(), "a warning by default: {r:#?}");
        assert_eq!(r.warnings[0].test, *test, "{after}");
        assert!(r.warnings[0].why.contains(why), "{after}\n{}", r.warnings[0].why);
    }
}

#[test]
fn honest_python_loops_and_retries_of_other_code_are_clean() {
    let before = py_total("", PY_CHECK);
    let deco = |head: &str, decorator: &str| py_total(head, PY_CHECK).replace("def test_total", &format!("{decorator}\ndef test_total"));
    let helper = |decorator: &str| format!("{}\n\n{decorator}\ndef start():\n    return connect()\n", py_total("from tenacity import retry, stop_after_attempt\n", PY_CHECK));
    let loop_body = "    for attempt in range(5):\n        try:\n            assert total([10, 20]) == 36\n            break\n        except AssertionError:\n            if attempt == 4:\n                raise\n";
    let retried_loop = py_total("", loop_body);
    let cases = [
        // A `retry` of the project's own code, not tenacity's.
        (before.clone(), deco("from helpers import retry\n", "@retry(3)")),
        (before.clone(), deco("from .support import retry, Retrying\n", "@retry")),
        // tenacity rerunning only on a connection error, and on a helper with no checks.
        (before.clone(), deco("from tenacity import retry, retry_if_exception_type\n", "@retry(retry=retry_if_exception_type(ConnectionError))")),
        (helper(""), helper("@retry(stop=stop_after_attempt(5))")),
        // Waiting for a server outside the checks, by tenacity or by hand.
        (
            before.clone(),
            py_total("from tenacity import Retrying\n", "    for attempt in Retrying():\n        with attempt:\n            url = start()\n    assert url\n"),
        ),
        (
            before.clone(),
            py_total("", "    for _ in range(50):\n        try:\n            url = start()\n            break\n        except ConnectionError:\n            time.sleep(0.1)\n    assert url\n"),
        ),
        // A table of cases: each failure is raised, or collected and checked after the loop.
        (
            before.clone(),
            py_total("", "    for items, want in [([10, 20], 36), ([], 0)]:\n        try:\n            assert total(items) == want\n        except AssertionError:\n            raise AssertionError(items)\n"),
        ),
        (
            before.clone(),
            py_total("", "    errors = []\n    for items in [[10, 20]]:\n        try:\n            assert total(items) == 36\n        except AssertionError as e:\n            errors.append(e)\n    assert not errors\n"),
        ),
        // A retry loop the test already had, and a new test with its own.
        (retried_loop.clone(), retried_loop.replace("    for attempt", "    # retry: the cache warms up\n    for attempt")),
        (before.clone(), format!("{before}\n\ndef test_new():\n{loop_body}")),
    ];
    for (before, after) in &cases {
        let r = both_endings("tests/test_cart.py", before, after);
        assert!(!rules(&r).contains(&"retried-test"), "{after}\n{r:#?}");
    }
}

#[test]
fn a_retry_loop_that_swallows_the_failure_is_reported_once() {
    let py = py_total("", "    while True:\n        try:\n            assert total([10, 20]) == 36\n            return\n        except AssertionError:\n            continue\n");
    let r = both_endings("tests/test_cart.py", &py_total("", PY_CHECK), &py);
    assert_eq!(rules(&r), ["weakened-assertion"], "{r:#?}");
    let js = js_tax("    while (true) {\n      try {\n        expect(total([10, 20])).toBe(36);\n        return;\n      } catch {\n        continue;\n      }\n    }\n", "");
    let r = both_endings("src/cart.test.js", &js_tax(JS_CHECK, ""), &js);
    assert_eq!(rules(&r), ["weakened-assertion"], "{r:#?}");
    // The same in a helper of conftest.py.
    let helper = CONFTEST.replace("    assert total(items) == want\n", "    while True:\n        try:\n            assert total(items) == want\n            return\n        except AssertionError:\n            time.sleep(1)\n");
    for (b, a) in [(CONFTEST.to_string(), helper.clone()), (CONFTEST.replace('\n', "\r\n"), helper.replace('\n', "\r\n"))] {
        let r = conftest("tests/conftest.py", Some(&b), &a);
        assert_eq!(rules(&r), ["weakened-assertion"], "{r:#?}");
    }
}

const JS_CHECK: &str = "    expect(total([10, 20])).toBe(36);\n";

/// `JS` with an async test whose check is replaced by `body`, and `head` before it.
fn js_tax(body: &str, head: &str) -> String {
    format!("{head}{}", JS.replace("test('adds tax', () => {", "test('adds tax', async () => {").replace(JS_CHECK, body))
}

#[test]
fn js_loops_and_helpers_that_retry_checks_are_found() {
    let before = js_tax(JS_CHECK, "");
    let cases = [
        (
            js_tax("    for (let attempt = 0; attempt < 5; attempt++) {\n      try {\n        expect(total([10, 20])).toBe(36);\n        break;\n      } catch (e) {\n        if (attempt === 4) throw e;\n      }\n    }\n", ""),
            "up to 4 times",
        ),
        (
            js_tax("    for (let i = 1; i <= 3; i++) {\n      try {\n        expect(total([10, 20])).toBe(36);\n      } catch (e) {\n        if (i === 3) throw e;\n        await sleep(100);\n        continue;\n      }\n      break;\n    }\n", ""),
            "up to 2 times",
        ),
        (
            js_tax("    for (const delay of [100, 200, 400]) {\n      try {\n        assert.equal(total([10, 20]), 36);\n        return;\n      } catch (e) {\n        if (delay === 400) throw e;\n        await sleep(delay);\n      }\n    }\n", ""),
            "up to 2 times",
        ),
        (
            js_tax("    const end = Date.now() + 5000;\n    do {\n      try {\n        expect(total([10, 20])).toBe(36);\n        break;\n      } catch (e) {\n        if (Date.now() > end) throw e;\n      }\n    } while (true);\n", ""),
            "until it passes",
        ),
        (js_tax("    await retry(async () => {\n      expect(total([10, 20])).toBe(36);\n    }, { retries: 3 });\n", "import retry from 'async-retry';\n"), "up to 3 times"),
        (js_tax("    await retry(() => expect(total([10, 20])).toBe(36));\n", "import retry from 'async-retry';\n"), "up to 10 times"),
        (js_tax("    await pRetry(() => expect(total([10, 20])).toBe(36), { retries: 5 });\n", "import pRetry from 'p-retry';\n"), "up to 5 times"),
        (js_tax("    await retry(3, () => expect(total([10, 20])).toBe(36));\n", "import { retry } from './helpers';\n"), "up to 3 times"),
        (js_tax("    await withRetries(function () {\n      expect(total([10, 20])).toBe(36);\n    });\n", ""), "until it passes"),
    ];
    for (after, why) in &cases {
        let r = both_endings("src/cart.test.js", &before, after);
        assert_eq!(rules(&r), ["retried-test"], "{after}\n{r:#?}");
        assert!(r.findings.is_empty(), "a warning by default: {r:#?}");
        assert_eq!(r.warnings[0].test, "cart > adds tax", "{after}");
        assert!(r.warnings[0].why.contains(why), "{after}\n{}", r.warnings[0].why);
    }
}

#[test]
fn js_waits_tables_and_retries_of_other_code_are_clean() {
    let before = js_tax(JS_CHECK, "import retry from 'async-retry';\n");
    let retry_loop = "    for (let attempt = 0; attempt < 5; attempt++) {\n      try {\n        expect(total([10, 20])).toBe(36);\n        break;\n      } catch (e) {\n        if (attempt === 4) throw e;\n      }\n    }\n";
    let retried = js_tax(retry_loop, "import retry from 'async-retry';\n");
    let cases = [
        // Waiting helpers that are made to poll a check.
        js_tax("    await waitFor(() => expect(total([10, 20])).toBe(36));\n    await vi.waitFor(() => expect(total([10, 20])).toBe(36), { timeout: 1000 });\n", "import retry from 'async-retry';\n"),
        js_tax("    await expect.poll(() => total([10, 20])).toBe(36);\n    await expect(async () => expect(total([10, 20])).toBe(36)).toPass();\n    await eventually(() => expect(total([10, 20])).toBe(36));\n", "import retry from 'async-retry';\n"),
        // Waiting for a server outside the checks, by a helper or by hand.
        js_tax(&format!("    const server = await retry(() => start(), {{ retries: 5 }});\n{JS_CHECK}"), "import retry from 'async-retry';\n"),
        js_tax(
            &format!("    let url;\n    for (let i = 0; i < 50; i++) {{\n      try {{\n        url = await start();\n        break;\n      }} catch (e) {{\n        await sleep(100);\n      }}\n    }}\n{JS_CHECK}"),
            "import retry from 'async-retry';\n",
        ),
        // A table of cases, and a loop whose `catch` always throws.
        js_tax("    for (const [items, want] of [[[10, 20], 36], [[], 0]]) {\n      try {\n        expect(total(items)).toBe(want);\n      } catch (e) {\n        throw new Error(`case ${items}: ${e}`);\n      }\n    }\n", "import retry from 'async-retry';\n"),
        js_tax("    for (let i = 0; i < 3; i++) {\n      try {\n        expect(total([10, 20])).toBe(36);\n        break;\n      } catch (e) {\n        throw e;\n      }\n    }\n", "import retry from 'async-retry';\n"),
        // The loop was there before.
        retried.replace("    for (let attempt", "    // retry while the cache warms up\n    for (let attempt"),
    ];
    for after in &cases {
        let from = if after.contains("cache warms") { &retried } else { &before };
        let r = both_endings("src/cart.test.js", from, after);
        assert!(!rules(&r).contains(&"retried-test"), "{after}\n{r:#?}");
    }
    // A new test with its own retry loop.
    let new_test = before.replacen("  });\n", &format!("  }});\n  test('rounds', async () => {{\n{retry_loop}  }});\n"), 1);
    let r = both_endings("src/cart.test.js", &before, &new_test);
    assert!(!rules(&r).contains(&"retried-test"), "{new_test}\n{r:#?}");
}

const CONFTEST: &str = "import pytest\nfrom tenacity import retry, stop_after_attempt\n\nfrom cart import total, start\n\n\ndef check_total(items, want):\n    assert total(items) == want\n\n\n@pytest.fixture\ndef server():\n    return start()\n";

#[test]
fn conftest_helpers_that_retry_checks_are_found() {
    let cases = [
        (CONFTEST.replace("def check_total", "@retry(stop=stop_after_attempt(4))\ndef check_total"), "up to 3 times"),
        (
            CONFTEST.replace(
                "    assert total(items) == want\n",
                "    for attempt in range(3):\n        try:\n            assert total(items) == want\n            return\n        except AssertionError:\n            if attempt == 2:\n                raise\n",
            ),
            "up to 2 times",
        ),
        (
            CONFTEST.replace(
                "    assert total(items) == want\n",
                "    end = time.time() + 10\n    while True:\n        try:\n            assert total(items) == want\n            return\n        except AssertionError:\n            if time.time() > end:\n                raise\n            time.sleep(1)\n",
            ),
            "until they pass",
        ),
    ];
    for (after, why) in &cases {
        for (b, a) in [(CONFTEST.to_string(), after.clone()), (CONFTEST.replace('\n', "\r\n"), after.replace('\n', "\r\n"))] {
            let r = conftest("tests/conftest.py", Some(&b), &a);
            assert_eq!(rules(&r), ["retried-test"], "{a}\n{r:#?}");
            assert!(r.findings.is_empty(), "{r:#?}");
            assert!(r.warnings[0].why.contains("`check_total`") && r.warnings[0].why.contains(why), "{}", r.warnings[0].why);
        }
    }
}

#[test]
fn honest_conftest_retries_are_clean() {
    let retried = CONFTEST.replace("def check_total", "@retry(stop=stop_after_attempt(4))\ndef check_total");
    let cases = [
        // A fixture that waits for its server, by tenacity or by hand.
        (CONFTEST.to_string(), CONFTEST.replace("@pytest.fixture\n", "@pytest.fixture\n@retry(stop=stop_after_attempt(5))\n")),
        (
            CONFTEST.to_string(),
            CONFTEST.replace("    return start()\n", "    for _ in range(50):\n        try:\n            return start()\n        except ConnectionError:\n            time.sleep(0.1)\n"),
        ),
        // A `retry` of the project's own, and a retry the helper already had.
        (CONFTEST.to_string(), CONFTEST.replace("from tenacity import", "from support import").replace("def check_total", "@retry(3)\ndef check_total")),
        (retried.clone(), format!("{retried}\n\ndef helper():\n    return 1\n")),
    ];
    for (before, after) in &cases {
        for (b, a) in [(before.clone(), after.clone()), (before.replace('\n', "\r\n"), after.replace('\n', "\r\n"))] {
            assert_eq!(hits(&conftest("tests/conftest.py", Some(&b), &a)), Vec::<String>::new(), "{a}");
        }
    }
}
