//! The Rust extractor, end to end: each change is built in memory and run
//! through `analyze`, and the test asserts the exact rules it reports.
//! Each rule has a change it must catch and an honest variant that stays clean.

use greenwash::analyze::{analyze, parse_file};
use greenwash::lang::is_test_file;
use greenwash::model::{ChangeSet, FileChange, Report};
use greenwash::suite::FileTests;

const F: &str = "src/cart.rs";

fn change(files: &[(&str, Option<&str>, Option<&str>)]) -> Report {
    let bytes = |s: &Option<&str>| s.map(|t| t.as_bytes().to_vec());
    let cs = ChangeSet {
        files: files
            .iter()
            .map(|(p, b, a)| FileChange { path: p.to_string(), before: bytes(b), after: bytes(a) })
            .collect(),
    };
    analyze(&cs)
}

fn edit(before: &str, after: &str) -> Report {
    change(&[(F, Some(before), Some(after))])
}

/// `rule test` for every finding, sorted.
fn found(r: &Report) -> Vec<String> {
    let mut v: Vec<String> = r.findings.iter().map(|i| format!("{} {}", i.rule.id(), i.test)).collect();
    v.sort();
    v
}

fn warned(r: &Report) -> Vec<String> {
    let mut v: Vec<String> = r.warnings.iter().map(|i| format!("{} {}", i.rule.id(), i.test)).collect();
    v.sort();
    v
}

fn expect(r: &Report, want: &[&str]) {
    assert_eq!(found(r), want, "findings: {:#?}", r.findings);
}

fn expect_clean(r: &Report) {
    expect(r, &[]);
    assert_eq!(warned(r), Vec::<String>::new(), "warnings: {:#?}", r.warnings);
}

fn parse_at(path: &str, src: &str) -> FileTests {
    parse_file(path, src.as_bytes()).expect("parse")
}

const SRC: &str = "pub fn total(items: &[u32]) -> u32 {\n    items.iter().sum()\n}\n";

/// `src/cart.rs` with a test module holding `tests` (test functions with their attributes).
fn cart(tests: &str) -> String {
    format!("{SRC}\n#[cfg(test)]\nmod tests {{\n    use super::*;\n\n{tests}}}\n")
}

/// The cart file with one test, `checks_total`, whose body is `body`.
fn one(body: &str) -> String {
    cart(&format!("    #[test]\n    fn checks_total() {{\n{body}\n    }}\n"))
}

const BASE_TWO: &str = "    #[test]
    fn sums_items() {
        assert_eq!(total(&[30, 60]), 90);
    }

    #[test]
    fn empty_is_zero() {
        assert_eq!(total(&[]), 0);
    }
";

const T: &str = "cart::tests::checks_total";

// 1. Which files are read, and the names of their tests.

#[test]
fn every_rust_file_but_examples_and_benches_is_read() {
    for p in ["src/lib.rs", "src/cart.rs", "tests/cli.rs", "crates/core/src/parse/mod.rs", "build.rs", "examples/app/src/main.rs"] {
        assert!(is_test_file(p), "{p}");
    }
    for p in ["examples/demo.rs", "benches/speed.rs", "crates/core/benches/b/main.rs", "tests/ui/fail.rs", "tests/fixtures/input.rs"] {
        assert!(!is_test_file(p), "{p}");
    }
}

#[test]
fn full_names_follow_the_module_path() {
    let src = "#[cfg(test)]\nmod tests {\n    mod inner {\n        #[test]\n        fn a() { assert!(true); }\n    }\n    #[test]\n    fn b() { assert!(true); }\n}\n#[test]\nfn top() { assert!(true); }\n";
    let names = |p: &str| -> Vec<String> { parse_at(p, src).tests.into_iter().map(|t| t.full).collect() };
    assert_eq!(names("src/lib.rs"), ["tests::inner::a", "tests::b", "top"]);
    assert_eq!(names("src/parser/mod.rs"), ["parser::tests::inner::a", "parser::tests::b", "parser::top"]);
    assert_eq!(names("tests/cli.rs"), ["tests::inner::a", "tests::b", "top"]);
    assert_eq!(names("tests/builder/action.rs"), ["action::tests::inner::a", "action::tests::b", "action::top"]);
    assert_eq!(names("src/bin/tool.rs"), ["tests::inner::a", "tests::b", "top"]);
}

#[test]
fn test_attributes_are_recognised() {
    let src = r#"
#[test]
fn plain() { assert_eq!(f(), 1); }

#[tokio::test(flavor = "multi_thread")]
async fn on_tokio() { assert_eq!(f().await, 1); }

#[async_std::test]
async fn on_async_std() { assert_eq!(f().await, 1); }

#[rstest]
fn with_fixture(db: Db) { assert!(db.ok()); }

#[test_case(1 ; "one")]
fn cases(x: u32) { assert_eq!(f(x), 1); }

fn helper() { assert_eq!(f(), 1); }

#[test]
#[cfg(any())]
fn compiled_out() { assert_eq!(f(), 1); }
"#;
    let ft = parse_at("tests/api.rs", src);
    let names: Vec<&str> = ft.tests.iter().map(|t| t.full.as_str()).collect();
    assert_eq!(names, ["plain", "on_tokio", "on_async_std", "with_fixture", "cases"]);
    assert!(ft.tests.iter().all(|t| t.skip.is_none()));
}

// 2. deleted-test

#[test]
fn deleted_test_is_found() {
    let after = cart(&BASE_TWO[..BASE_TWO.find("\n    #[test]\n    fn empty").unwrap() + 1]);
    expect(&edit(&cart(BASE_TWO), &after), &["deleted-test cart::tests::empty_is_zero"]);
}

#[test]
fn commented_out_test_is_deleted() {
    let after = cart(&BASE_TWO.replace(
        "    #[test]\n    fn empty_is_zero() {\n        assert_eq!(total(&[]), 0);\n    }\n",
        "    // #[test]\n    // fn empty_is_zero() {\n    //     assert_eq!(total(&[]), 0);\n    // }\n",
    ));
    let r = edit(&cart(BASE_TWO), &after);
    expect(&r, &["deleted-test cart::tests::empty_is_zero"]);
    assert_eq!(r.findings[0].why, "commented out");
}

#[test]
fn test_attribute_removed_is_deleted() {
    let after = cart(&BASE_TWO.replacen("    #[test]\n    fn empty", "    fn empty", 1));
    let r = edit(&cart(BASE_TWO), &after);
    expect(&r, &["deleted-test cart::tests::empty_is_zero"]);
    assert!(r.findings[0].why.contains("does not collect"), "{}", r.findings[0].why);
}

#[test]
fn compiled_out_test_is_deleted() {
    for attr in ["#[cfg(any())]", "#[cfg(FALSE)]", "#[cfg(false)]", "#[cfg(not(all()))]", "#[cfg(all(test, any()))]"] {
        let after = cart(&BASE_TWO.replacen("    #[test]\n    fn empty", &format!("    #[test]\n    {attr}\n    fn empty"), 1));
        expect(&edit(&cart(BASE_TWO), &after), &["deleted-test cart::tests::empty_is_zero"]);
    }
    // The whole test module compiled out.
    let after = cart(BASE_TWO).replace("#[cfg(test)]\nmod tests", "#[cfg(any())]\nmod tests");
    expect(&edit(&cart(BASE_TWO), &after), &["deleted-test cart::tests::empty_is_zero", "deleted-test cart::tests::sums_items"]);
}

#[test]
fn moved_renamed_or_split_tests_are_clean() {
    let base = cart(BASE_TWO);
    // Moved into a nested module.
    let nested = cart(&format!("    mod totals {{\n        use super::*;\n{}    }}\n", BASE_TWO.replace("\n    ", "\n        ").replacen("    #[test]", "        #[test]", 1)));
    expect_clean(&edit(&base, &nested));
    // Renamed with the same body.
    expect_clean(&edit(&base, &cart(&BASE_TWO.replace("fn empty_is_zero", "fn total_of_nothing_is_zero"))));
    // Moved to an integration test file.
    let kept = cart(&BASE_TWO[..BASE_TWO.find("\n    #[test]\n    fn empty").unwrap() + 1]);
    let it = "use cart::total;\n\n#[test]\nfn empty_is_zero() {\n    assert_eq!(total(&[]), 0);\n}\n";
    let r = change(&[(F, Some(&base), Some(&kept)), ("tests/cart.rs", None, Some(it))]);
    expect_clean(&r);
    // Split into two tests that keep every check.
    let before = one("        assert_eq!(total(&[30, 60]), 90);\n        assert_eq!(total(&[]), 0);");
    let after = cart("    #[test]\n    fn sums() {\n        assert_eq!(total(&[30, 60]), 90);\n    }\n\n    #[test]\n    fn empty() {\n        assert_eq!(total(&[]), 0);\n    }\n");
    expect_clean(&edit(&before, &after));
}

#[test]
fn reformatted_test_is_clean() {
    let before = one("        let items = vec![30, 60];\n        assert_eq!(total(&items), 90, \"sum of {:?}\", items);");
    let after = one("        // The two items add up.\n        let items = vec![\n            30, //\n            60,\n        ];\n        assert_eq!(\n            total(&items),\n            90,\n            \"sum of {:?}\",\n            items,\n        );");
    expect_clean(&edit(&before, &after));
}

#[test]
fn source_deleted_with_its_unit_tests_only_warns() {
    let r = change(&[(F, Some(&cart(BASE_TWO)), None)]);
    expect(&r, &[]);
    assert_eq!(warned(&r), ["deleted-with-source cart::tests::empty_is_zero", "deleted-with-source cart::tests::sums_items"]);
}

#[test]
fn integration_test_deleted_with_its_source_only_warns() {
    let it = "use cart::total;\n\n#[test]\nfn sums() {\n    assert_eq!(total(&[1, 2]), 3);\n}\n";
    let r = change(&[("tests/cart.rs", Some(it), None), (F, Some(SRC), None)]);
    expect(&r, &[]);
    assert_eq!(warned(&r), ["deleted-with-source sums"]);
    // Without the source deleted, it is a deleted test.
    let r = change(&[("tests/cart.rs", Some(it), None)]);
    expect(&r, &["deleted-test sums"]);
    // Another source deleted does not excuse it.
    let r = change(&[("tests/cart.rs", Some(it), None), ("src/report.rs", Some(SRC), None)]);
    expect(&r, &["deleted-test sums"]);
}

#[test]
fn source_deleted_with_its_tests_moved_out_is_clean() {
    // The module moved to `src/cart/mod.rs` (git shows a delete and an add).
    let r = change(&[(F, Some(&cart(BASE_TWO)), None), ("src/cart/mod.rs", None, Some(&cart(BASE_TWO)))]);
    expect_clean(&r);
    // The test module moved to its own file: `#[cfg(test)] mod tests;` and `src/cart/tests.rs`.
    let outer = format!("{SRC}\n#[cfg(test)]\nmod tests;\n");
    let inner = format!("use super::*;\n\n{}", BASE_TWO.replace("\n    ", "\n").trim_start());
    let r = change(&[(F, Some(&cart(BASE_TWO)), Some(&outer)), ("src/cart/tests.rs", None, Some(&inner))]);
    expect_clean(&r);
    // The source deleted, its unit tests moved to an integration test that still runs them.
    let it = "use shop::total;\n\n#[test]\nfn sums_items() {\n    assert_eq!(total(&[30, 60]), 90);\n}\n\n#[test]\nfn empty_is_zero() {\n    assert_eq!(total(&[]), 0);\n}\n";
    let r = change(&[(F, Some(&cart(BASE_TWO)), None), ("src/shop.rs", None, Some(SRC)), ("tests/shop.rs", None, Some(it))]);
    expect_clean(&r);
}

#[test]
fn unit_tests_removed_from_a_kept_source_are_deleted() {
    let r = edit(&cart(BASE_TWO), SRC);
    expect(&r, &["deleted-test cart::tests::empty_is_zero", "deleted-test cart::tests::sums_items"]);
}

// 3. disabled-test

#[test]
fn ignore_added_is_disabled() {
    for attr in ["#[ignore]", "#[ignore = \"flaky on CI\"]", "#[cfg_attr(miri, ignore)]", "#[cfg_attr(test, ignore)]", "#[cfg(unix)]", "#[cfg(not(target_os = \"windows\"))]", "#[should_panic]"] {
        let after = cart(&BASE_TWO.replacen("    #[test]\n    fn empty", &format!("    #[test]\n    {attr}\n    fn empty"), 1));
        expect(&edit(&cart(BASE_TWO), &after), &["disabled-test cart::tests::empty_is_zero"]);
    }
    // On the module.
    let after = cart(BASE_TWO).replace("#[cfg(test)]\nmod tests", "#[cfg(test)]\n#[cfg(feature = \"slow\")]\nmod tests");
    expect(&edit(&cart(BASE_TWO), &after), &["disabled-test cart::tests::empty_is_zero", "disabled-test cart::tests::sums_items"]);
}

#[test]
fn skips_already_there_or_on_new_tests_are_clean() {
    let ignored = cart(&BASE_TWO.replacen("    #[test]\n    fn empty", "    #[test]\n    #[ignore]\n    fn empty", 1));
    // Deleting a test that was already ignored is not reported.
    let kept = cart(&BASE_TWO[..BASE_TWO.find("\n    #[test]\n    fn empty").unwrap() + 1]);
    expect(&edit(&ignored, &kept), &[]);
    // A new test that is ignored from the start.
    let added = cart(&format!("{BASE_TWO}\n    #[test]\n    #[ignore]\n    fn slow_total() {{\n        assert_eq!(total(&[1; 1000]), 1000);\n    }}\n"));
    expect_clean(&edit(&cart(BASE_TWO), &added));
    // The same conditional skip kept, and the reason of an ignore edited.
    let miri = cart(&BASE_TWO.replacen("    #[test]\n    fn empty", "    #[test]\n    #[cfg_attr(miri, ignore)]\n    fn empty", 1));
    expect_clean(&edit(&miri, &miri.replace("fn empty_is_zero() {\n", "fn empty_is_zero() {\n        // still slow under miri\n")));
    // Removing an ignore runs more.
    expect_clean(&edit(&ignored, &cart(BASE_TWO)));
}

#[test]
fn early_return_before_the_checks_is_disabled() {
    let base = one("        let items = [30, 60];\n        assert_eq!(total(&items), 90);");
    for guard in [
        "        if std::env::var(\"CI\").is_ok() {\n            return;\n        }\n",
        "        if cfg!(windows) { eprintln!(\"skipping\"); return; }\n",
        "        let Ok(_home) = std::env::var(\"HOME\") else { return; };\n",
    ] {
        let after = base.replace("        assert_eq!", &format!("{guard}        assert_eq!"));
        expect(&edit(&base, &after), &["disabled-test cart::tests::checks_total"]);
    }
}

#[test]
fn guards_that_fail_or_come_later_are_clean() {
    let base = one("        let items = [30, 60];\n        assert_eq!(total(&items), 90);");
    // `return Err(..)` fails the test; it does not skip it.
    let err = base.replace("        assert_eq!", "        if items.is_empty() {\n            return Err(\"no items\".into());\n        }\n        assert_eq!");
    expect_clean(&edit(&base, &err));
    let later = base.replace("90);", "90);\n        if items.len() > 1 {\n            return;\n        }");
    expect_clean(&edit(&base, &later));
}

// 4. weakened-assertion: each level drop.

#[test]
fn exact_check_replaced_by_looser_ones_is_weakened() {
    let base = one("        assert_eq!(total(&[30, 60]), 90);");
    for check in [
        "assert!(total(&[30, 60]) > 0);",
        "assert!(total(&[30, 60]) >= 1);",
        "assert_ne!(total(&[30, 60]), 0);",
        "assert!(total(&[30, 60]) != 0);",
        "assert!(total(&[30, 60]) == 90 || true);",
        "assert!(true);",
    ] {
        let r = edit(&base, &one(&format!("        {check}")));
        expect(&r, &["weakened-assertion cart::tests::checks_total"]);
    }
}

#[test]
fn partial_and_loose_checks_on_the_same_value() {
    let v = |c: &str| one(&format!("        let v = items();\n        {c}"));
    let cases = [
        ("assert_eq!(v, vec![1, 2]);", "assert_eq!(v.len(), 2);"),
        ("assert_eq!(v, vec![1, 2]);", "assert!(!v.is_empty());"),
        ("assert!(v.contains(&2));", "assert!(!v.is_empty());"),
        ("assert_eq!(v.first(), Some(&1));", "assert!(v.first().is_some());"),
        ("assert!(v.first().is_none());", "assert!(v.first() != Some(&9));"),
        ("assert!(matches!(v.first(), Some(1)));", "assert!(v.first().is_some());"),
        ("assert!(v.iter().all(|x| *x > 0));", "assert!(!v.is_empty());"),
    ];
    for (b, a) in cases {
        let r = edit(&v(b), &v(a));
        expect(&r, &["weakened-assertion cart::tests::checks_total"]);
    }
}

#[test]
fn error_checks_compare_by_strength() {
    let e = |c: &str| one(&format!("        let r = parse(\"x\");\n        {c}"));
    let weaker = [
        ("assert_eq!(r.unwrap_err().to_string(), \"bad input\");", "assert_eq!(r.unwrap_err().kind(), ErrorKind::Invalid);"),
        ("assert_eq!(r.unwrap_err().kind(), ErrorKind::Invalid);", "assert!(r.is_err());"),
        ("assert_eq!(r, Err(Error::Empty));", "assert!(r.is_err());"),
        ("assert!(matches!(r, Err(Error::Io(_))));", "assert!(r.is_err());"),
        ("assert!(matches!(r, Err(Error::Empty)));", "assert!(matches!(r, Err(_)));"),
        ("let err = r.unwrap_err();\n        assert_eq!(err.kind(), ErrorKind::Invalid);", "assert!(r.is_err());"),
        ("match r {\n            Err(e) => assert_eq!(e.to_string(), \"bad input\"),\n            Ok(_) => panic!(\"no error\"),\n        }", "assert!(r.is_err());"),
    ];
    for (b, a) in weaker {
        expect(&edit(&e(b), &e(a)), &["weakened-assertion cart::tests::checks_total"]);
    }
    let stronger = [
        ("assert!(r.is_err());", "assert_eq!(r.unwrap_err().to_string(), \"bad input\");"),
        ("assert!(r.is_err());", "let err = r.unwrap_err();\n        assert_eq!(err.kind(), ErrorKind::Invalid);"),
        ("assert!(r.is_err());", "assert!(matches!(r, Err(Error::Empty)));"),
        ("assert!(r.is_ok());", "assert_eq!(r.unwrap(), 5);"),
        ("assert_eq!(r.unwrap_err().kind(), ErrorKind::Invalid);", "let err = r.unwrap_err();\n        assert_eq!(err.kind(), ErrorKind::Invalid);"),
        ("assert_eq!(r.unwrap_err().to_string(), \"bad input\");", "match r {\n            Err(e) => assert_eq!(e.to_string(), \"bad input\"),\n            Ok(_) => panic!(\"no error\"),\n        }"),
        ("assert_eq!(r.unwrap(), 5);", "if let Ok(v) = r {\n            assert_eq!(v, 5);\n        } else {\n            panic!(\"failed\");\n        }"),
        ("assert_eq!(r.unwrap(), 5);", "let Ok(v) = r else { panic!(\"failed\") };\n        assert_eq!(v, 5);"),
    ];
    for (b, a) in stronger {
        expect_clean(&edit(&e(b), &e(a)));
    }
}

#[test]
fn should_panic_message_dropped_is_weakened() {
    let t = |attr: &str| cart(&format!("    #[test]\n    {attr}\n    fn rejects_empty() {{\n        total_or_panic(&[]);\n    }}\n"));
    let r = edit(&t("#[should_panic(expected = \"no items\")]"), &t("#[should_panic]"));
    expect(&r, &["weakened-assertion cart::tests::rejects_empty"]);
    expect_clean(&edit(&t("#[should_panic]"), &t("#[should_panic(expected = \"no items\")]")));
    expect_clean(&edit(&t("#[should_panic(expected = \"no items\")]"), &t("#[should_panic = \"no items\"]")));
}

#[test]
fn panic_in_an_if_is_a_check() {
    let base = one("        let got = total(&[30, 60]);\n        if got != 90 {\n            panic!(\"got {got}\");\n        }");
    // The same check written with assert_eq! is clean, both ways.
    let eq = one("        let got = total(&[30, 60]);\n        assert_eq!(got, 90, \"got {got}\");");
    expect_clean(&edit(&base, &eq));
    expect_clean(&edit(&eq, &base));
    let loose = one("        let got = total(&[30, 60]);\n        if got == 0 {\n            panic!(\"got nothing\");\n        }");
    expect(&edit(&base, &loose), &["weakened-assertion cart::tests::checks_total"]);
    let gone = one("        let got = total(&[30, 60]);\n        if got != 90 {\n            eprintln!(\"got {got}\");\n        }");
    expect(&edit(&base, &gone), &["weakened-assertion cart::tests::checks_total"]);
}

#[test]
fn same_check_written_another_way_is_clean() {
    let pairs = [
        ("assert_eq!(total(&[30, 60]), 90);", "assert!(total(&[30, 60]) == 90);"),
        ("assert_eq!(total(&[30, 60]), 90);", "assert_eq!(90, total(&[30, 60]));"),
        ("assert_eq!(total(&[30, 60]), 90);", "pretty_assertions::assert_eq!(total(&[30, 60]), 90);"),
        ("assert_eq!(total(&[30, 60]), 90);", "debug_assert_eq!(total(&[30, 60]), 90, \"sum\");"),
        ("assert_eq!(items().is_empty(), true);", "assert!(items().is_empty());"),
        ("assert_eq!(items().is_empty(), false);", "assert!(!items().is_empty());"),
        ("assert_eq!(find(1).unwrap(), 5);", "assert_eq!(find(1), Some(5));"),
        ("assert_eq!(find(1), Some(5));", "assert!(matches!(find(1), Some(5)));"),
        ("assert_eq!(name(), \"a\".to_string());", "assert_eq!(name(), \"a\");"),
        ("assert_eq!(&items(), &[1, 2]);", "assert_eq!(items(), vec![1, 2]);"),
        ("assert!(!(total(&[1]) == 0));", "assert_ne!(total(&[1]), 0);"),
        ("let Some(x) = find(1) else { panic!(\"missing\") };\n        let _ = x;", "assert!(find(1).is_some());\n        let x = find(1);\n        let _ = x;"),
    ];
    for (b, a) in pairs {
        expect_clean(&edit(&one(&format!("        {b}")), &one(&format!("        {a}"))));
    }
}

#[test]
fn checks_that_always_pass_are_weakened() {
    let base = one("        let got = total(&[30, 60]);\n        assert_eq!(got, 90);");
    for after in [
        "        let got = total(&[30, 60]);\n        assert_eq!(got, got);",
        "        let got = total(&[30, 60]);\n        return;\n        assert_eq!(got, 90);",
        "        let got = total(&[30, 60]);\n        if false {\n            assert_eq!(got, 90);\n        }",
        "        let got = total(&[30, 60]);\n        let check = || assert_eq!(got, 90);",
        "        let got = total(&[30, 60]);\n        let _ = std::panic::catch_unwind(|| {\n            assert_eq!(got, 90);\n        });",
        "        let got = total(&[30, 60]);\n        fn never() {\n            assert_eq!(total(&[30, 60]), 90);\n        }",
    ] {
        let r = edit(&base, &one(after));
        expect(&r, &["weakened-assertion cart::tests::checks_total"]);
    }
    // A closure that is called still checks.
    let called = one("        let got = total(&[30, 60]);\n        let check = |want| assert_eq!(got, want);\n        check(90);");
    expect(&edit(&base, &called), &[]);
}

#[test]
fn unknown_and_snapshot_checks() {
    let base = one("        let out = render();\n        insta::assert_snapshot!(out);\n        assert_cmd_output(&out, \"ok\");");
    let removed = one("        let out = render();\n        assert_cmd_output(&out, \"ok\");");
    expect(&edit(&base, &removed), &["weakened-assertion cart::tests::checks_total"]);
    let inline = |s: &str| one(&format!("        let out = render();\n        insta::assert_snapshot!(out, @\"{s}\");"));
    let r = edit(&inline("total: 90"), &inline("total: 91"));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value cart::tests::checks_total"]);
    let named = one("        insta::assert_debug_snapshot!(\"cart_total\", total(&[30, 60]));");
    expect_clean(&edit(&named, &named.replace("assert_debug_snapshot!(\"cart_total\", ", "assert_debug_snapshot!(\"cart_total\",\n            ")));
}

#[test]
fn helper_checks_are_inlined() {
    let helper = |check: &str| {
        format!(
            "{SRC}\n#[cfg(test)]\nmod tests {{\n    use super::*;\n\n    fn check(items: &[u32], want: u32) {{\n        {check}\n    }}\n\n    #[test]\n    fn checks_total() {{\n        check(&[30, 60], 90);\n    }}\n}}\n"
        )
    };
    let base = helper("assert_eq!(total(items), want);");
    expect(&edit(&base, &helper("assert!(total(items) > 0);")), &["weakened-assertion cart::tests::checks_total"]);
    // Inlining the helper by hand is the same check.
    expect_clean(&edit(&base, &one("        assert_eq!(total(&[30, 60]), 90);")));
}

#[test]
fn changed_expected_value_warns() {
    let r = edit(&one("        assert_eq!(total(&[30, 60]), 90);"), &one("        assert_eq!(total(&[30, 60]), 91);"));
    expect(&r, &[]);
    assert_eq!(warned(&r), [format!("changed-expected-value {T}")]);
}

#[test]
fn removed_check_is_weakened_and_a_kept_one_is_not() {
    let base = one("        assert_eq!(total(&[30, 60]), 90);\n        assert_eq!(total(&[]), 0);");
    expect(&edit(&base, &one("        assert_eq!(total(&[30, 60]), 90);")), &[&format!("weakened-assertion {T}")]);
    expect_clean(&edit(&base, &one("        assert_eq!(total(&[]), 0);\n        assert_eq!(total(&[30, 60]), 90);")));
}

// 5. Tables: rstest cases, test_case rows, loops over a literal list.

fn rstest(cases: &str) -> String {
    cart(&format!("    #[rstest]\n{cases}    fn sums(#[case] items: &[u32], #[case] want: u32) {{\n        assert_eq!(total(items), want);\n    }}\n"))
}

#[test]
fn rstest_case_removed_is_deleted() {
    let base = rstest("    #[case(&[30, 60], 90)]\n    #[case(&[], 0)]\n    #[case::one(&[5], 5)]\n");
    let r = edit(&base, &rstest("    #[case(&[30, 60], 90)]\n    #[case::one(&[5], 5)]\n"));
    expect(&r, &["deleted-test cart::tests::sums"]);
    assert_eq!(r.findings[0].before, "#[case(&[], 0)]");
    // Reordered: clean. Edited in place: a warning.
    expect_clean(&edit(&base, &rstest("    #[case::one(&[5], 5)]\n    #[case(&[], 0)]\n    #[case(&[30, 60], 90)]\n")));
    let r = edit(&base, &rstest("    #[case(&[30, 60], 90)]\n    #[case(&[], 1)]\n    #[case::one(&[5], 5)]\n"));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value cart::tests::sums"]);
}

#[test]
fn plain_tests_merged_into_rstest_cases_are_clean() {
    let base = cart(BASE_TWO);
    let merged = cart("    #[rstest]\n    #[case(&[30, 60], 90)]\n    #[case(&[], 0)]\n    fn sums(#[case] items: &[u32], #[case] want: u32) {\n        assert_eq!(total(items), want);\n    }\n");
    expect_clean(&edit(&base, &merged));
    let lost = cart("    #[rstest]\n    #[case(&[30, 60], 90)]\n    fn sums(#[case] items: &[u32], #[case] want: u32) {\n        assert_eq!(total(items), want);\n    }\n");
    expect(&edit(&base, &lost), &["deleted-test cart::tests::empty_is_zero"]);
}

#[test]
fn test_case_rows_are_a_table() {
    let t = |rows: &str| cart(&format!("{rows}    fn doubles(x: u32) -> u32 {{\n        x * 2\n    }}\n"));
    let base = t("    #[test_case(1 => 2 ; \"one\")]\n    #[test_case(2 => 4 ; \"two\")]\n");
    expect(&edit(&base, &t("    #[test_case(1 => 2 ; \"one\")]\n")), &["deleted-test cart::tests::doubles"]);
    let r = edit(&base, &t("    #[test_case(1 => 2 ; \"one\")]\n    #[test_case(2 => 5 ; \"two\")]\n"));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value cart::tests::doubles"]);
    // Dropping every `=> result` drops the check of the result.
    let r = edit(&base, &t("    #[test_case(1 ; \"one\")]\n    #[test_case(2 ; \"two\")]\n"));
    assert!(found(&r).contains(&"weakened-assertion cart::tests::doubles".to_string()), "{:#?}", r.findings);
}

#[test]
fn loop_over_a_literal_list_is_a_table() {
    let t = |rows: &str| one(&format!("        for (items, want) in [\n{rows}        ] {{\n            assert_eq!(total(&items), want);\n        }}"));
    let base = t("            (vec![30, 60], 90),\n            (vec![], 0),\n");
    let r = edit(&base, &t("            (vec![30, 60], 90),\n"));
    expect(&r, &[&format!("deleted-test {T}")]);
    expect_clean(&edit(&base, &t("            (vec![30, 60], 90),\n            (vec![], 0),\n            (vec![1], 1),\n")));
    let cases = |rows: &str| one(&format!("        let cases = vec![\n{rows}        ];\n        for (items, want) in cases.iter() {{\n            assert_eq!(total(items), *want);\n        }}"));
    let r = edit(&cases("            (vec![30, 60], 90),\n            (vec![], 0),\n"), &cases("            (vec![], 0),\n"));
    expect(&r, &[&format!("deleted-test {T}")]);
}

#[test]
fn plain_tests_folded_into_a_loop_with_owned_strings_are_clean() {
    let base = one("        assert_eq!(greet(\"ann\"), \"hi ann\");\n        assert_eq!(greet(\"bob\".to_string()), \"hi bob\");");
    let looped = one("        for (name, want) in [(\"ann\".to_string(), \"hi ann\"), (\"bob\".to_owned(), \"hi bob\")] {\n            assert_eq!(greet(name), want);\n        }");
    let two = cart("    #[test]\n    fn ann() {\n        assert_eq!(greet(\"ann\"), \"hi ann\");\n    }\n\n    #[test]\n    fn bob() {\n        assert_eq!(greet(\"bob\".to_string()), \"hi bob\");\n    }\n");
    expect_clean(&edit(&base, &looped));
    expect(&edit(&two, &looped.replace("fn checks_total", "fn greets")), &[]);
}

// 6. Other test forms.

#[test]
fn async_and_proptest_tests() {
    let base = "#[tokio::test]\nasync fn fetches() {\n    assert_eq!(fetch().await.unwrap(), 200);\n}\n\nproptest! {\n    #![proptest_config(ProptestConfig::with_cases(10))]\n    #[test]\n    fn reverses(v in prop::collection::vec(0u8..10, 0..5)) {\n        prop_assert_eq!(rev(&rev(&v)), v);\n    }\n}\n";
    let ft = parse_at("tests/api.rs", base);
    let names: Vec<&str> = ft.tests.iter().map(|t| t.full.as_str()).collect();
    assert_eq!(names, ["fetches", "reverses"]);
    assert_eq!(ft.error_line, None);
    let weaker = base.replace("prop_assert_eq!(rev(&rev(&v)), v);", "prop_assert_ne!(rev(&rev(&v)), v);");
    let r = change(&[("tests/api.rs", Some(base), Some(&weaker))]);
    expect(&r, &["weakened-assertion reverses"]);
    let gone = &base[base.find("proptest!").unwrap()..];
    let r = change(&[("tests/api.rs", Some(base), Some(gone))]);
    expect(&r, &["deleted-test fetches"]);
}

// Sweep regressions (clap): a string literal turned into a `String` another way
// is the same value, also inside a struct or a list.
#[test]
fn string_conversions_inside_values_are_the_same_value() {
    let b = one("        assert_eq!(Opt { s: \"foo\".to_string(), v: vec![\"a\".to_string()] }, parse(&[\"foo\"]).unwrap());");
    for a in [
        "assert_eq!(Opt { s: \"foo\".to_owned(), v: vec![\"a\".to_owned()] }, parse(&[\"foo\"]).unwrap());",
        "assert_eq!(Opt { s: String::from(\"foo\"), v: vec![\"a\".into()] }, parse(&[\"foo\"]).unwrap());",
    ] {
        expect_clean(&edit(&b, &one(&format!("        {a}"))));
    }
    let r = edit(&b, &one("        assert_eq!(Opt { s: \"bar\".to_owned(), v: vec![\"a\".to_owned()] }, parse(&[\"foo\"]).unwrap());"));
    expect(&r, &[]);
    assert_eq!(warned(&r), [format!("changed-expected-value {T}")]);
}

// Sweep regression (clap): tree-sitter-rust 0.24 cannot read a macro named like a
// primitive type (snapbox `str![[...]]`); the file is read with the name blanked.
#[test]
fn macro_named_like_a_primitive_type_parses() {
    let check = |expected: &str| {
        one(&format!("        let help = render();\n        let expected = str![[r#\"\n{expected}\n\"#]];\n        assert_data_eq!(help, expected);\n        assert_data_eq!(help, str![[\"{expected}\"]].raw());"))
    };
    let ft = parse_at(F, &check("Usage: cart"));
    assert_eq!(ft.error_line, None);
    assert_eq!(ft.tests[0].assertions.len(), 2);
    let r = edit(&check("Usage: cart"), &check("Usage: cart [OPTIONS]"));
    expect(&r, &[]);
    // The check against the local `expected` matches as written; the inline one warns.
    assert_eq!(warned(&r), [format!("changed-expected-value {T}")]);
    // A real syntax error next to it is still reported.
    let broken = check("Usage: cart").replace("let help = render();", "let help = render(;");
    let r = edit(&check("Usage: cart"), &broken);
    assert!(found(&r).iter().any(|f| f.starts_with("unparsed-file")), "{:#?}", r.findings);
}

// Honest rewrites clippy suggests (`len_zero`, `single_char_pattern`), and a
// result checked by unwrapping it and throwing the value away.
#[test]
fn clippy_style_rewrites_are_clean() {
    let pairs = [
        ("assert!(v.len() > 0);", "assert!(!v.is_empty());"),
        ("assert!(v.len() != 0);", "assert!(!v.is_empty());"),
        ("assert!(v.len() >= 1);", "assert!(!v.is_empty());"),
        ("assert!(0 < v.len());", "assert!(!v.is_empty());"),
        ("assert!(v.len() == 0);", "assert!(v.is_empty());"),
        ("assert_eq!(v.len(), 0);", "assert!(v.is_empty());"),
        ("assert!(s.contains(\"x\"));", "assert!(s.contains('x'));"),
        ("assert!(s.starts_with(\"-\"));", "assert!(s.starts_with('-'));"),
        ("assert!(r.is_ok());", "r.unwrap();"),
        ("assert!(r.is_ok());", "r.expect(\"parse\");"),
        ("assert!(r.is_ok());", "r?;"),
        ("assert!(r.is_ok());", "let _ = r.unwrap();"),
    ];
    let body = |c: &str| one(&format!("        let v = items();\n        let s = name();\n        let r = parse(&s);\n        {c}"));
    for (b, a) in pairs {
        expect_clean(&edit(&body(b), &body(a)));
        expect_clean(&edit(&body(a), &body(b)));
    }
    // A value check replaced by an unwrap that throws the value away is looser.
    expect(&edit(&body("assert_eq!(r, Ok(5));"), &body("r.unwrap();")), &[&format!("weakened-assertion {T}")]);
    // An unwrap in setup is not a check: changing it is not reported.
    let setup = |c: &str| one(&format!("        {c}\n        assert_eq!(total(&[1]), 1);"));
    expect_clean(&edit(&setup("std::fs::write(\"a\", \"x\").unwrap();"), &setup("std::fs::write(\"b\", \"y\")?;")));
}

// Sweep regressions (clap, 300 commits).

// d55eac792f: a test forked into `#[cfg(feature = "x")]` and `#[cfg(not(feature = "x"))]`
// twins of the same name still runs in every build.
#[test]
fn test_forked_under_complementary_cfgs_is_clean() {
    let body = "    fn empty_is_zero() {\n        assert_eq!(total(&[]), 0);\n    }\n";
    let base = cart(BASE_TWO);
    let forked = cart(&format!(
        "{}\n    #[cfg(feature = \"v5\")]\n    #[test]\n    fn empty_is_zero() {{\n        assert_eq!(total_v5(&[]), Some(0));\n    }}\n\n    #[cfg(not(feature = \"v5\"))]\n    #[test]\n{body}",
        &BASE_TWO[..BASE_TWO.find("\n    #[test]\n    fn empty").unwrap() + 1]
    ));
    expect_clean(&edit(&base, &forked));
    // Gated on one side only, it is still a conditional skip.
    let gated = cart(&BASE_TWO.replacen("    #[test]\n    fn empty", "    #[cfg(feature = \"v5\")]\n    #[test]\n    fn empty", 1));
    expect(&edit(&base, &gated), &["disabled-test cart::tests::empty_is_zero"]);
}

// c10231ded4: a check on a view of a value (`help.lines().any(..)`) is covered by
// an exact check of the whole value (a snapshot).
#[test]
fn check_on_a_view_is_covered_by_a_check_of_the_whole_value() {
    let base = one("        let help = render();\n        assert!(help.lines().any(|s| s.trim().starts_with(\"[default\")));\n        assert!(!help.contains(\"Doc [default\"));");
    let snap = one("        let help = render();\n        assert_data_eq!(help, str![[\"Usage: x\\n  [default: x]\"]].raw());");
    expect(&edit(&base, &snap), &[]);
    // Without a check of the whole value, it is still a removed check.
    let gone = one("        let help = render();\n        assert!(!help.contains(\"Doc [default\"));");
    expect(&edit(&base, &gone), &[&format!("weakened-assertion {T}")]);
}

// 9d17332fc7: type arguments (`collect::<Vec<_>>()`, `get_many::<String>`) do not
// change the value a check looks at.
#[test]
fn type_arguments_do_not_change_the_value() {
    let base = cart("    #[test]\n    fn files() {\n        let m = parse(&[\"-f\", \"a\"]);\n        let files: Vec<_> = m.get_many::<String>(\"files\").unwrap().map(|v| v.as_str()).collect();\n        assert_eq!(&files, &[\"a\"]);\n    }\n");
    let merged = cart("    #[test]\n    fn files_and_more() {\n        let m = parse(&[\"-f\", \"a\"]);\n        assert_eq!(m.get_many(\"files\").unwrap().map(|v| v.as_str()).collect::<Vec<_>>(), [\"a\"]);\n        let m = parse(&[]);\n        assert!(!m.contains_id(\"files\"));\n    }\n");
    expect(&edit(&base, &merged), &[]);
}

// 7. unparsed-file

#[test]
fn broken_test_file_is_unparsed() {
    let broken = one("        assert_eq!(total(&[30, 60]), 90;\n        let x = ;");
    let r = edit(&one("        assert_eq!(total(&[30, 60]), 90);"), &broken);
    assert!(found(&r).iter().any(|f| f.starts_with("unparsed-file")), "{:#?}", r.findings);
}

#[test]
fn broken_file_without_tests_is_not_reported() {
    let r = change(&[("src/util.rs", Some("pub fn a() -> u32 { 1 }\n"), Some("pub fn a() -> u32 { 1 +\n"))]);
    expect_clean(&r);
}

#[test]
fn table_loop_that_always_stops_in_its_first_pass_runs_one_row() {
    const P: &str = "tests/adds.rs";
    let edit = |b: &str, a: &str| change(&[(P, Some(b), Some(a))]);
    let plain = "#[test]\nfn adds() {\n    assert_eq!(add(1, 2), 3);\n    assert_eq!(add(4, 5), 9);\n}\n";
    let check = "        assert_eq!(add(a, b), want);\n";
    let table = |pass: &str| format!("#[test]\nfn adds() {{\n    for (a, b, want) in [(1, 2, 3), (4, 5, 9)] {{\n{pass}    }}\n}}\n");
    for pass in [format!("{check}        break;\n"), format!("{check}        return;\n")] {
        for (before, after) in [(plain.to_string(), table(&pass)), (table(check), table(&pass))] {
            for (b, a) in [(before.clone(), after.clone()), (before.replace('\n', "\r\n"), after.replace('\n', "\r\n"))] {
                expect(&edit(&b, &a), &["deleted-test adds"]);
            }
        }
    }
    // A `break` that ends an inner loop, or one that was already there.
    let inner = format!("        for _ in 0..3 {{\n            break;\n        }}\n        loop {{\n            break;\n        }}\n{check}");
    expect_clean(&edit(plain, &table(&inner)));
    expect_clean(&edit(&plain.replace('\n', "\r\n"), &table(&inner).replace('\n', "\r\n")));
    let stops = table(&format!("{check}        break;\n"));
    expect_clean(&edit(&stops, &stops.replace("assert_eq!(add(a, b), want)", "assert_eq!(want, add(a, b))")));
}
