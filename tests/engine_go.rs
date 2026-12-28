//! The Go extractor, end to end: each change is built in memory and run
//! through `analyze`, and the test asserts the exact rules it reports.
//! Each rule has the cheat it must catch and an honest variant that stays clean.

use greenwash::analyze::{analyze, parse_file};
use greenwash::lang::is_test_file;
use greenwash::model::{ChangeSet, FileChange, Report};
use greenwash::suite::FileTests;

const F: &str = "cart/cart_test.go";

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

fn clean(before: &str, after: &str) {
    let r = edit(before, after);
    assert_eq!(found(&r), Vec::<String>::new(), "findings for\n{after}\n{:#?}", r.findings);
}

fn parse(src: &str) -> FileTests {
    parse_file(F, src.as_bytes()).expect("parse")
}

const HEAD: &str = "package cart\n\nimport (\n\t\"errors\"\n\t\"reflect\"\n\t\"strings\"\n\t\"testing\"\n\n\t\"github.com/google/go-cmp/cmp\"\n\t\"github.com/stretchr/testify/assert\"\n\t\"github.com/stretchr/testify/require\"\n\t\"github.com/stretchr/testify/suite\"\n)\n\n";

/// A test file with the usual imports and `body` after them.
fn file(body: &str) -> String {
    format!("{HEAD}{body}")
}

/// One test `TestTotal` whose body is `got := Total(...)` and then `checks`.
fn total(checks: &str) -> String {
    file(&format!("func TestTotal(t *testing.T) {{\n\tgot, err := Total([]int{{30, 60}})\n{checks}\n}}\n"))
}

const EQ: &str = "\tif err != nil {\n\t\tt.Fatal(err)\n\t}\n\tif got != 90 {\n\t\tt.Errorf(\"Total = %d, want 90\", got)\n\t}";

// 1. Test files, tests and what is not a test.

#[test]
fn go_test_files_follow_the_go_tool() {
    for p in ["cart_test.go", "cart/cart_test.go", "internal/x/y_linux_test.go"] {
        assert!(is_test_file(p), "{p}");
    }
    for p in ["cart.go", "cart_test.go.bak", "_cart_test.go", ".cart_test.go", "testdata/a_test.go", "vendor/x/a_test.go", "_old/a_test.go", "cart_tests.go"] {
        assert!(!is_test_file(p), "{p}");
    }
}

#[test]
fn tests_subtests_suites_examples_and_fuzz_are_found() {
    let src = file(
        r#"func TestMain(m *testing.M) { m.Run() }

func BenchmarkTotal(b *testing.B) {}

func Testtotal(t *testing.T) {}

func helper(t *testing.T) {}

func TestTotal(t *testing.T) {
	t.Run("empty cart", func(t *testing.T) {
		t.Run("nil", func(t *testing.T) {})
	})
	t.Run("empty cart", func(t *testing.T) {})
}

func Test_x(t *testing.T) {}

func FuzzTotal(f *testing.F) {
	f.Fuzz(func(t *testing.T, n int) {})
}

func ExampleTotal() {
	fmt.Println(Total(nil))
	// Output: 0
}

func ExampleNoOutput() {
	fmt.Println(1)
}

type CartSuite struct{ suite.Suite }

func (s *CartSuite) TestAdd() {
	s.Run("one", func() {})
}

func (s *CartSuite) SetupTest() {}
"#,
    );
    let ft = parse(&src);
    let names: Vec<&str> = ft.tests.iter().map(|t| t.full.as_str()).collect();
    assert_eq!(
        names,
        [
            "TestTotal",
            "TestTotal/empty_cart",
            "TestTotal/empty_cart/nil",
            "TestTotal/empty_cart#01",
            "Test_x",
            "FuzzTotal",
            "ExampleTotal",
            "ExampleNoOutput",
            "CartSuite/TestAdd",
            "CartSuite/TestAdd/one",
        ]
    );
    let ex = &ft.tests[6];
    assert_eq!(ex.assertions[0].family, "output");
    assert_eq!(ex.assertions[0].expected, ["S:0"]);
    assert!(ft.tests[7].skip.as_deref().is_some_and(|s| s.contains("never runs")));
    let unc: Vec<&str> = ft.uncollected.iter().map(|u| u.name.as_str()).collect();
    assert!(unc.contains(&"Testtotal") && unc.contains(&"helper"), "{unc:?}");
}

// 2. deleted-test

#[test]
fn deleted_test_and_subtest_are_found() {
    let before = file(
        "func TestTotal(t *testing.T) {\n\tif Total(nil) != 0 {\n\t\tt.Error(\"x\")\n\t}\n}\n\nfunc TestTax(t *testing.T) {\n\tt.Run(\"zero\", func(t *testing.T) {\n\t\tassert.Equal(t, 0, Tax(0))\n\t})\n\tt.Run(\"ten\", func(t *testing.T) {\n\t\tassert.Equal(t, 1, Tax(10))\n\t})\n}\n",
    );
    let after = file("func TestTax(t *testing.T) {\n\tt.Run(\"zero\", func(t *testing.T) {\n\t\tassert.Equal(t, 0, Tax(0))\n\t})\n}\n");
    expect(&edit(&before, &after), &["deleted-test TestTax/ten", "deleted-test TestTotal"]);
}

#[test]
fn renamed_so_go_test_skips_it_is_deleted() {
    let before = total(EQ);
    for name in ["testTotal", "Testtotal", "XTestTotal"] {
        let after = before.replace("func TestTotal(", &format!("func {name}("));
        let r = edit(&before, &after);
        expect(&r, &["deleted-test TestTotal"]);
        assert!(r.findings[0].why.contains(name), "{}", r.findings[0].why);
    }
}

#[test]
fn test_file_moved_out_of_the_build_is_deleted() {
    let src = total(EQ);
    for to in ["cart/cart_test.go.bak", "cart/testdata/cart_test.go", "cart/_cart_test.go"] {
        let r = change(&[(F, Some(&src), None), (to, None, Some(&src))]);
        expect(&r, &["deleted-test TestTotal"]);
    }
}

#[test]
fn moved_renamed_and_split_tests_are_clean() {
    let before = total(&format!("{EQ}\n\tassert.Equal(t, \"90\", Format(got))"));
    // Moved to another test file.
    let r = change(&[(F, Some(&before), Some(&file(""))), ("cart/total_test.go", None, Some(&before))]);
    expect(&r, &[]);
    // Renamed with the same body.
    clean(&before, &before.replace("TestTotal(", "TestTotalOfTwoItems("));
    // Moved into a subtest of another test.
    let sub = file(&format!(
        "func TestCart(t *testing.T) {{\n\tt.Run(\"total\", func(t *testing.T) {{\n\t\tgot, err := Total([]int{{30, 60}})\n{EQ}\n\t\tassert.Equal(t, \"90\", Format(got))\n\t}})\n}}\n"
    ));
    clean(&before, &sub);
    // Split in two.
    let split = file(&format!(
        "func TestTotal(t *testing.T) {{\n\tgot, err := Total([]int{{30, 60}})\n{EQ}\n}}\n\nfunc TestFormat(t *testing.T) {{\n\tgot, _ := Total([]int{{30, 60}})\n\tassert.Equal(t, \"90\", Format(got))\n}}\n"
    ));
    clean(&before, &split);
}

// 3. Tables: a removed row is a deleted test.

fn table(rows: &str) -> String {
    file(&format!(
        "func TestTax(t *testing.T) {{\n\ttests := []struct {{\n\t\tname string\n\t\tin   int\n\t\twant int\n\t}}{{\n{rows}\n\t}}\n\tfor _, tc := range tests {{\n\t\tt.Run(tc.name, func(t *testing.T) {{\n\t\t\tif got := Tax(tc.in); got != tc.want {{\n\t\t\t\tt.Errorf(\"Tax(%d) = %d, want %d\", tc.in, got, tc.want)\n\t\t\t}}\n\t\t}})\n\t}}\n}}\n"
    ))
}

const ROWS: &str = "\t\t{\"zero\", 0, 0},\n\t\t{\"ten\", 10, 1},\n\t\t{\"hundred\", 100, 10},";

#[test]
fn table_is_read_as_parameters() {
    let ft = parse(&table(ROWS));
    let p = ft.tests[0].param.clone().expect("param");
    assert_eq!(p.names, ["name", "in", "want"]);
    assert_eq!(p.row_src.len(), 3);
    let a = &ft.tests[0].assertions[0];
    assert_eq!((a.family.as_str(), a.subject.clone(), a.expected.clone()), ("eq", vec!["got".to_string()], vec!["want".to_string()]));
}

#[test]
fn removed_table_row_is_deleted() {
    let after = table("\t\t{\"zero\", 0, 0},\n\t\t{\"hundred\", 100, 10},");
    let r = edit(&table(ROWS), &after);
    expect(&r, &["deleted-test TestTax"]);
    assert!(r.findings[0].before.contains("ten"), "{:#?}", r.findings);
}

#[test]
fn table_rows_reordered_rewritten_or_extended_are_clean() {
    let base = table(ROWS);
    clean(&base, &table("\t\t{\"hundred\", 100, 10},\n\t\t{\"zero\", 0, 0},\n\t\t{\"ten\", 10, 1},"));
    clean(&base, &table("\t\t{name: \"zero\"},\n\t\t{name: \"ten\", in: 10, want: 1},\n\t\t{name: \"hundred\", in: 100, want: 10},\n\t\t{name: \"neg\", in: -10, want: 0},"));
    // A map table with the same cases.
    let map = file("func TestTax(t *testing.T) {\n\ttests := map[string]struct {\n\t\tin, want int\n\t}{\n\t\t\"zero\":    {0, 0},\n\t\t\"ten\":     {10, 1},\n\t\t\"hundred\": {100, 10},\n\t}\n\tfor name, tc := range tests {\n\t\tt.Run(name, func(t *testing.T) {\n\t\t\tassert.Equal(t, tc.want, Tax(tc.in))\n\t\t})\n\t}\n}\n");
    let ft = parse(&map);
    assert_eq!(ft.tests[0].param.as_ref().map(|p| p.names.clone()), Some(vec!["name".to_string(), "in".to_string(), "want".to_string()]));
    let r = edit(&map, &map.replace("\t\t\"ten\":     {10, 1},\n", ""));
    expect(&r, &["deleted-test TestTax"]);
}

#[test]
fn edited_table_row_is_a_changed_value() {
    let r = edit(&table(ROWS), &table(&ROWS.replace("{\"ten\", 10, 1}", "{\"ten\", 10, 2}")));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value TestTax"]);
}

#[test]
fn plain_tests_merged_into_a_table() {
    let before = file("func TestTaxZero(t *testing.T) {\n\tif got := Tax(0); got != 0 {\n\t\tt.Errorf(\"got %d\", got)\n\t}\n}\n\nfunc TestTaxTen(t *testing.T) {\n\tif got := Tax(10); got != 1 {\n\t\tt.Errorf(\"got %d\", got)\n\t}\n}\n");
    clean(&before, &table("\t\t{\"zero\", 0, 0},\n\t\t{\"ten\", 10, 1},"));
    let r = edit(&before, &table("\t\t{\"zero\", 0, 0},\n\t\t{\"ten\", 10, 2},"));
    expect(&r, &["deleted-test TestTaxTen"]);
}

#[test]
fn row_marked_skip_is_disabled() {
    let src = |rows: &str| {
        file(&format!(
            "func TestTax(t *testing.T) {{\n\ttests := []struct {{\n\t\tname string\n\t\tin, want int\n\t\tskip bool\n\t}}{{\n{rows}\n\t}}\n\tfor _, tc := range tests {{\n\t\tt.Run(tc.name, func(t *testing.T) {{\n\t\t\tif tc.skip {{\n\t\t\t\tt.Skip(\"later\")\n\t\t\t}}\n\t\t\tassert.Equal(t, tc.want, Tax(tc.in))\n\t\t}})\n\t}}\n}}\n"
        ))
    };
    let before = src("\t\t{name: \"zero\"},\n\t\t{name: \"ten\", in: 10, want: 1},");
    let after = src("\t\t{name: \"zero\"},\n\t\t{name: \"ten\", in: 10, want: 1, skip: true},");
    expect(&edit(&before, &after), &["disabled-test TestTax"]);
    // A row that was already skipped in the base, kept.
    clean(&after, &after.replace("t.Skip(\"later\")", "t.Skip(\"not fixed yet\")"));
    assert_eq!(parse(&after).tests[0].param_skips, 1);
}

// 4. disabled-test

#[test]
fn skips_added_to_a_test_are_disabled() {
    let before = total(EQ);
    for skip in [
        "\tt.Skip(\"flaky\")\n",
        "\tt.SkipNow()\n",
        "\tif testing.Short() {\n\t\tt.Skip(\"slow\")\n\t}\n",
        "\tif runtime.GOOS == \"windows\" {\n\t\tt.Skipf(\"not on %s\", runtime.GOOS)\n\t}\n",
    ] {
        let after = before.replace("{\n\tgot, err", &format!("{{\n{skip}\tgot, err"));
        expect(&edit(&before, &after), &["disabled-test TestTotal"]);
    }
}

#[test]
fn build_tags_and_file_names_disable_tests() {
    let before = total(EQ);
    expect(&edit(&before, &format!("//go:build ignore\n\n{before}")), &["disabled-test TestTotal"]);
    expect(&edit(&before, &format!("//go:build integration\n\n{before}")), &["disabled-test TestTotal"]);
    let r = change(&[(F, Some(&before), None), ("cart/cart_windows_test.go", None, Some(&before))]);
    expect(&r, &["disabled-test TestTotal"]);
    // A build tag that was already there is not new.
    let tagged = format!("//go:build integration\n\n{before}");
    clean(&tagged, &tagged.replace("Total = %d", "Total() = %d"));
}

#[test]
fn early_return_before_every_check_is_disabled() {
    let before = total(EQ);
    let after = before.replace("\tif err != nil {", "\tif os.Getenv(\"CI\") != \"\" {\n\t\treturn\n\t}\n\tif err != nil {");
    expect(&edit(&before, &after), &["disabled-test TestTotal"]);
}

#[test]
fn suite_setup_skip_disables_the_suite() {
    let before = file("type CartSuite struct{ suite.Suite }\n\nfunc (s *CartSuite) TestAdd() {\n\ts.Equal(3, Add(1, 2))\n}\n\nfunc TestCartSuite(t *testing.T) {\n\tsuite.Run(t, new(CartSuite))\n}\n");
    let after = before.replace("func TestCartSuite", "func (s *CartSuite) SetupTest() {\n\ts.T().Skip(\"later\")\n}\n\nfunc TestCartSuite");
    expect(&edit(&before, &after), &["disabled-test CartSuite/TestAdd"]);
}

#[test]
fn example_without_output_no_longer_runs() {
    let before = file("func ExampleTotal() {\n\tfmt.Println(Total(nil))\n\t// Output: 0\n}\n");
    expect(&edit(&before, &before.replace("\t// Output: 0\n", "")), &["disabled-test ExampleTotal"]);
    let r = edit(&before, &before.replace("Output: 0", "Output: 1"));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value ExampleTotal"]);
    let r = edit(&before, &before.replace("Output: 0", "Unordered output: 0"));
    expect(&r, &["weakened-assertion ExampleTotal"]);
}

#[test]
fn skips_that_are_not_new_are_clean() {
    // A new test that is skipped from the start.
    let before = total(EQ);
    clean(&before, &format!("{before}\nfunc TestLater(t *testing.T) {{\n\tt.Skip(\"todo\")\n\tassert.Equal(t, 1, Later())\n}}\n"));
    // A skip already in the base, kept.
    let skipped = before.replace("{\n\tgot, err", "{\n\tif testing.Short() {\n\t\tt.Skip()\n\t}\n\tgot, err");
    clean(&skipped, &skipped.replace("want 90", "want ninety"));
    // A skip after every check stops nothing.
    clean(&before, &before.replace("want 90\", got)\n\t}", "want 90\", got)\n\t}\n\tt.Skip(\"rest later\")"));
}

#[test]
fn conditional_skip_still_checks_the_test() {
    let base = total(EQ).replace("{\n\tgot, err", "{\n\tif testing.Short() {\n\t\tt.Skip()\n\t}\n\tgot, err");
    let after = base.replace("\tif got != 90 {\n\t\tt.Errorf(\"Total = %d, want 90\", got)\n\t}", "\tassert.NotZero(t, got)");
    expect(&edit(&base, &after), &["weakened-assertion TestTotal"]);
}

// 5. weakened-assertion: each level drop.

#[test]
fn exact_checks_loosened_are_weakened() {
    let base = total(&format!("{EQ}\n\tassert.Equal(t, []string{{\"a\", \"b\"}}, Items())\n\trequire.EqualError(t, Check(), \"empty cart\")"));
    for (from, to) in [
        // 3 -> 1
        ("\tif got != 90 {", "\tif got == 0 {"),
        ("\tif got != 90 {\n\t\tt.Errorf(\"Total = %d, want 90\", got)\n\t}", "\tassert.NotZero(t, got)"),
        ("\tif got != 90 {\n\t\tt.Errorf(\"Total = %d, want 90\", got)\n\t}", "\tassert.True(t, got > 0 || got <= 0)"),
        // 3 -> 2
        ("\tif got != 90 {", "\tif got < 90 {"),
        ("assert.Equal(t, []string{\"a\", \"b\"}, Items())", "assert.Len(t, Items(), 2)"),
        ("assert.Equal(t, []string{\"a\", \"b\"}, Items())", "assert.Contains(t, Items(), \"a\")"),
        // error message -> any error
        ("require.EqualError(t, Check(), \"empty cart\")", "require.Error(t, Check())"),
        ("require.EqualError(t, Check(), \"empty cart\")", "require.ErrorContains(t, Check(), \"empty\")"),
        // no error -> removed
        ("\tif err != nil {\n\t\tt.Fatal(err)\n\t}\n", ""),
    ] {
        assert!(base.contains(from), "{from}");
        let r = edit(&base, &base.replace(from, to));
        expect(&r, &["weakened-assertion TestTotal"]);
    }
}

#[test]
fn partial_checks_loosened_are_weakened() {
    let base = total("\tassert.Len(t, Items(), 2)\n\tif !strings.Contains(Name(), \"cart\") {\n\t\tt.Error(\"name\")\n\t}\n\tassert.ErrorIs(t, err, ErrEmpty)");
    for (from, to) in [
        ("assert.Len(t, Items(), 2)", "assert.NotEmpty(t, Items())"),
        ("if !strings.Contains(Name(), \"cart\") {", "if Name() == \"\" {"),
        ("assert.ErrorIs(t, err, ErrEmpty)", "assert.Error(t, err)"),
    ] {
        let r = edit(&base, &base.replace(from, to));
        expect(&r, &["weakened-assertion TestTotal"]);
    }
}

#[test]
fn checks_that_always_pass_are_weakened() {
    let base = total(EQ);
    let check = "\tif got != 90 {\n\t\tt.Errorf(\"Total = %d, want 90\", got)\n\t}";
    for to in [
        "\tassert.True(t, true)",
        "\tif false {\n\t\tt.Errorf(\"Total = %d, want 90\", got)\n\t}",
        "\tif got != 90 && false {\n\t\tt.Errorf(\"Total = %d, want 90\", got)\n\t}",
        "\tif got != 90 {\n\t\tt.Logf(\"Total = %d, want 90\", got)\n\t}",
        "\tif got != 90 {\n\t}",
        "\tassert.Equal(t, got, got)",
        "\treturn\n\tif got != 90 {\n\t\tt.Errorf(\"Total = %d, want 90\", got)\n\t}",
    ] {
        let r = edit(&base, &base.replace(check, to));
        expect(&r, &["weakened-assertion TestTotal"]);
    }
}

#[test]
fn the_same_check_written_another_way_is_clean() {
    let base = total(EQ);
    let check = "\tif got != 90 {\n\t\tt.Errorf(\"Total = %d, want 90\", got)\n\t}";
    for to in [
        "\tassert.Equal(t, 90, got)",
        "\trequire.Equalf(t, 90, got, \"Total(%v)\", 1)",
        "\tassert.True(t, got == 90)",
        "\tassert.False(t, got != 90)",
        "\tif 90 != got {\n\t\tt.Fatalf(\"bad total %d\", got)\n\t}",
        "\tif !reflect.DeepEqual(got, 90) {\n\t\tt.Error(\"total\")\n\t}",
        "\tif diff := cmp.Diff(90, got); diff != \"\" {\n\t\tt.Errorf(\"(-want +got):\\n%s\", diff)\n\t}",
        "\tif got == 90 {\n\t\treturn\n\t} else {\n\t\tt.Error(\"total\")\n\t}",
        "\ta := assert.New(t)\n\ta.Equal(90, got)",
        "\tcheckTotal(t, got, 90)",
    ] {
        let after = format!("{}\nfunc checkTotal(t *testing.T, got, want int) {{\n\tt.Helper()\n\tif got != want {{\n\t\tt.Errorf(\"got %d, want %d\", got, want)\n\t}}\n}}\n", base.replace(check, to));
        clean(&base, &after);
    }
    let errs = "\tif err != nil {\n\t\tt.Fatal(err)\n\t}";
    for to in ["\trequire.NoError(t, err)", "\tassert.Nil(t, err)", "\tif err != nil {\n\t\tt.Fatalf(\"Total: %v\", err)\n\t}"] {
        clean(&base, &base.replace(errs, to));
    }
}

#[test]
fn error_checks_written_another_way_are_clean() {
    let base = total("\tif err == nil || err.Error() != \"empty cart\" {\n\t\tt.Fatalf(\"err = %v\", err)\n\t}\n\tif !errors.Is(err, ErrEmpty) {\n\t\tt.Fatal(err)\n\t}");
    let after = total("\trequire.EqualError(t, err, \"empty cart\")\n\trequire.ErrorIs(t, err, ErrEmpty)");
    clean(&base, &after);
    clean(&after, &base);
}

#[test]
fn suite_assertions_in_every_form_compare_alike() {
    let suite = |body: &str| file(&format!("type CartSuite struct{{ suite.Suite }}\n\nfunc (s *CartSuite) TestAdd() {{\n{body}\n}}\n"));
    let base = suite("\ts.Equal(3, Add(1, 2))\n\ts.Require().NoError(Validate())");
    clean(&base, &suite("\ts.Require().Equal(3, Add(1, 2))\n\tassert.NoError(s.T(), Validate())"));
    clean(&base, &suite("\tif got := Add(1, 2); got != 3 {\n\t\ts.T().Errorf(\"got %d\", got)\n\t}\n\ts.NoError(Validate())"));
    expect(&edit(&base, &suite("\ts.NotZero(Add(1, 2))\n\ts.Require().NoError(Validate())")), &["weakened-assertion CartSuite/TestAdd"]);
}

#[test]
fn helper_with_t_helper_is_inlined() {
    let helper = |cond: &str| format!("func checkTotal(t *testing.T, got, want int) {{\n\tt.Helper()\n\tif {cond} {{\n\t\tt.Errorf(\"got %d, want %d\", got, want)\n\t}}\n}}\n");
    let base = file(&format!("func TestTotal(t *testing.T) {{\n\tcheckTotal(t, Total([]int{{30, 60}}), 90)\n}}\n\n{}", helper("got != want")));
    let weak = file(&format!("func TestTotal(t *testing.T) {{\n\tcheckTotal(t, Total([]int{{30, 60}}), 90)\n}}\n\n{}", helper("got < 0")));
    expect(&edit(&base, &weak), &["weakened-assertion TestTotal"]);
    clean(&base, &file("func TestTotal(t *testing.T) {\n\tif got := Total([]int{30, 60}); got != 90 {\n\t\tt.Errorf(\"got %d\", got)\n\t}\n}\n"));
}

#[test]
fn local_closure_helper_is_inlined_where_called() {
    let src = |want: &str| file(&format!("func TestTax(t *testing.T) {{\n\tcheck := func(in, want int) {{\n\t\tt.Helper()\n\t\tif got := Tax(in); got != want {{\n\t\t\tt.Errorf(\"Tax(%d) = %d\", in, got)\n\t\t}}\n\t}}\n\tcheck(0, 0)\n\tcheck(10, {want})\n}}\n"));
    let ft = parse(&src("1"));
    assert_eq!(ft.tests[0].assertions.len(), 2);
    let r = edit(&src("1"), &src("2"));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value TestTax"]);
    let removed = src("1").replace("\tcheck(10, 1)\n", "");
    expect(&edit(&src("1"), &removed), &["weakened-assertion TestTax"]);
}

// 6. Warnings.

#[test]
fn changed_expected_value_is_a_warning() {
    let base = total(EQ);
    let r = edit(&base, &base.replace("got != 90", "got != 91"));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value TestTotal"]);
    let a = total("\tassert.Equal(t, \"90.00\", Format(got))");
    let r = edit(&a, &a.replace("90.00", "90.0"));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value TestTotal"]);
}

#[test]
fn test_deleted_with_its_source_only_warns() {
    let before = file(&format!("{}\nfunc TestTotalEmpty(t *testing.T) {{\n\tassert.Zero(t, Total(nil))\n}}\n", total(EQ).trim_start_matches(HEAD)));
    let r = change(&[(F, Some(&before), Some(&file(""))), ("cart/cart.go", Some("package cart\n"), None)]);
    expect(&r, &[]);
    assert_eq!(warned(&r), ["deleted-with-source TestTotal", "deleted-with-source TestTotalEmpty"]);
    let r = change(&[(F, Some(&before), Some(&file(""))), ("cart/tax.go", Some("package cart\n"), None)]);
    expect(&r, &["deleted-test TestTotal", "deleted-test TestTotalEmpty"]);
}

// 7. Reformatting and unparsable files.

#[test]
fn reformatting_is_clean() {
    let base = total(&format!("{EQ}\n\tassert.Equal(t, []string{{\"a\", \"b\"}}, Items(), \"items\")"));
    let after = file("// TestTotal checks the sum.\nfunc TestTotal(t *testing.T) {\n\tgot, err := Total([]int{\n\t\t30,\n\t\t60,\n\t})\n\tif err != nil { t.Fatal(err) }\n\tif got != 90 { // the sum\n\t\tt.Errorf(`Total = %d, want 90`, got)\n\t}\n\tassert.Equal(t,\n\t\t[]string{`a`, \"b\"},\n\t\tItems(),\n\t\t\"items\",\n\t)\n}\n");
    let r = edit(&base, &after);
    expect(&r, &[]);
    assert_eq!(warned(&r), Vec::<String>::new());
}

#[test]
fn broken_syntax_is_unparsed() {
    let base = total(EQ);
    let r = edit(&base, &base.replace("if got != 90 {", "if got != 90 {{"));
    assert!(found(&r).iter().any(|f| f.starts_with("unparsed-file")), "{:#?}", r.findings);
    clean(&base, &base.replace("want 90", "want 90 (sum)"));
}

// 8. Found in the history sweep of testify and cobra.

#[test]
fn table_loop_is_found_whatever_style_its_checks_use() {
    // testify's own tests call its assertions without a package name.
    let loop_body = |inner: &str| format!("package assert\n\nimport \"testing\"\n\nfunc TestLen(t *testing.T) {{\n\tmockT := new(testing.T)\n\tfor _, c := range []struct {{\n\t\tv interface{{}}\n\t\tl int\n\t}}{{\n\t\t{{[]int{{1, 2}}, 2}},\n\t\t{{\"ab\", 2}},\n\t}} {{\n{inner}\n\t}}\n}}\n");
    let before = loop_body("\t\tTrue(t, Len(mockT, c.v, c.l))");
    let after = loop_body("\t\tt.Run(\"x\", func(t *testing.T) {\n\t\t\tTrue(t, Len(mockT, c.v, c.l))\n\t\t})");
    assert!(parse(&before).tests[0].param.is_some());
    clean(&before, &after);
    let r = edit(&before, &before.replace("\t\t{\"ab\", 2},\n", ""));
    expect(&r, &["deleted-test TestLen"]);
}

#[test]
fn method_helper_of_a_file_type_is_inlined() {
    let base = file("type capture struct{ msg string }\n\nfunc TestErr(t *testing.T) {\n\tmockT := new(capture)\n\tres := Check(mockT)\n\tif res != true {\n\t\tt.Errorf(\"res\")\n\t}\n}\n");
    let after = file("type capture struct{ msg string }\n\nfunc (c *capture) checkResult(t *testing.T, want, res bool) {\n\tt.Helper()\n\tif res != want {\n\t\tt.Errorf(\"want %t\", want)\n\t}\n}\n\nfunc TestErr(t *testing.T) {\n\tmockT := new(capture)\n\tres := Check(mockT)\n\tmockT.checkResult(t, true, res)\n}\n");
    clean(&base, &after);
    let weak = after.replace("if res != want {", "if false {");
    expect(&edit(&base, &weak), &["weakened-assertion TestErr"]);
}

#[test]
fn check_function_from_a_table_row_is_a_check() {
    let src = |call: &str| file(&format!("func TestParse(t *testing.T) {{\n\ttests := []struct {{\n\t\tin      string\n\t\twantErr assert.ErrorAssertionFunc\n\t}}{{\n\t\t{{\"1\", assert.NoError}},\n\t\t{{\"x\", assert.Error}},\n\t}}\n\tfor _, tt := range tests {{\n\t\t_, err := Parse(tt.in)\n{call}\n\t}}\n}}\n"));
    let base = src("\t\ttt.wantErr(t, err)");
    assert_eq!(parse(&base).tests[0].assertions[0].family, "table_check");
    // Without a check the loop is no longer a table: its rows count as removed too.
    let r = edit(&base, &src(""));
    assert!(found(&r).contains(&"weakened-assertion TestParse".to_string()), "{:#?}", r.findings);
    clean(&base, &src("\t\ttt.wantErr(t, err, \"Parse(%q)\", tt.in)"));
}

#[test]
fn package_constants_and_constant_locals_are_their_values() {
    let base = file("func TestJoin(t *testing.T) {\n\tgot := Join(\"one\", \"two\")\n\tif got != \"one two\" {\n\t\tt.Errorf(\"got %q\", got)\n\t}\n}\n");
    clean(&base, &file("const onetwo = \"one two\"\n\nfunc TestJoin(t *testing.T) {\n\tgot := Join(\"one\", \"two\")\n\tif got != onetwo {\n\t\tt.Errorf(\"got %q\", got)\n\t}\n}\n"));
    clean(&base, &file("func TestJoin(t *testing.T) {\n\tgot := Join(\"one\", \"two\")\n\twant := \"one two\"\n\tif got != want {\n\t\tt.Errorf(\"got %q, want %q\", got, want)\n\t}\n}\n"));
}

#[test]
fn checks_folded_into_two_loops_over_tables_are_clean() {
    let base = file("func TestHooks(t *testing.T) {\n\tpre, post, parent := Run()\n\tif pre != \"one two\" {\n\t\tt.Errorf(\"pre\")\n\t}\n\tif post != \"one two\" {\n\t\tt.Errorf(\"post\")\n\t}\n\tif parent != \"\" {\n\t\tt.Errorf(\"parent\")\n\t}\n}\n");
    let after = file("func TestHooks(t *testing.T) {\n\tpre, post, parent := Run()\n\tfor _, v := range []struct {\n\t\tname string\n\t\tgot  string\n\t}{\n\t\t{\"parent\", parent},\n\t} {\n\t\tif v.got != \"\" {\n\t\t\tt.Errorf(\"%s\", v.name)\n\t\t}\n\t}\n\tfor _, v := range []struct {\n\t\tname string\n\t\tgot  string\n\t}{\n\t\t{\"pre\", pre},\n\t\t{\"post\", post},\n\t} {\n\t\tif v.got != \"one two\" {\n\t\t\tt.Errorf(\"%s\", v.name)\n\t\t}\n\t}\n}\n");
    clean(&base, &after);
    let dropped = after.replace("\t\t{\"post\", post},\n", "");
    assert!(!found(&edit(&base, &dropped)).is_empty());
}

#[test]
fn removed_row_is_found_when_the_loop_holds_another_loop() {
    let src = |rows: &str| file(&format!("func TestInit(t *testing.T) {{\n\ttests := []struct {{\n\t\tname    string\n\t\twantErr bool\n\t}}{{\n{rows}\n\t}}\n\tfor _, tt := range tests {{\n\t\tt.Run(tt.name, func(t *testing.T) {{\n\t\t\terr := Init(tt.name)\n\t\t\tif (err != nil) != tt.wantErr {{\n\t\t\t\tt.Fatal(err)\n\t\t\t}}\n\t\t\tfor _, f := range []string{{\"LICENSE\", \"main.go\"}} {{\n\t\t\t\tif !Exists(f) {{\n\t\t\t\t\tt.Errorf(\"no %s\", f)\n\t\t\t\t}}\n\t\t\t}}\n\t\t}})\n\t}}\n}}\n"));
    let base = src("\t\t{name: \"ok\"},\n\t\t{name: \"/abs\", wantErr: true},");
    let r = edit(&base, &src("\t\t{name: \"ok\"},"));
    expect(&r, &["deleted-test TestInit"]);
}

#[test]
fn checks_through_locals_compare_with_written_out_checks() {
    let base = file("func TestArgs(t *testing.T) {\n\t_, err := Execute(\"illegal\")\n\tif err == nil {\n\t\tt.Fatal(\"Expected an error\")\n\t}\n\tgot := err.Error()\n\texpected := `unknown command \"illegal\"`\n\tif got != expected {\n\t\tt.Errorf(\"got %q\", got)\n\t}\n}\n");
    let after = file("func expectUnknown(err error, t *testing.T) {\n\tif err == nil {\n\t\tt.Fatal(\"Expected an error\")\n\t}\n\tif err.Error() != `unknown command \"illegal\"` {\n\t\tt.Errorf(\"got %q\", err)\n\t}\n}\n\nfunc TestArgs(t *testing.T) {\n\t_, err := Execute(\"illegal\")\n\texpectUnknown(err, t)\n}\n");
    clean(&base, &after);
    clean(&after, &base);
}

#[test]
fn each_reassigned_error_is_its_own_check() {
    let base = file("func TestSteps(t *testing.T) {\n\terr := Open()\n\tif err != nil {\n\t\tt.Fatal(err)\n\t}\n\terr = Write()\n\tif err != nil {\n\t\tt.Fatal(err)\n\t}\n\terr = Close()\n\tif err != nil {\n\t\tt.Fatal(err)\n\t}\n}\n");
    let after = base.replace("\terr = Write()\n\tif err != nil {\n\t\tt.Fatal(err)\n\t}\n", "\terr = Write()\n");
    expect(&edit(&base, &after), &["weakened-assertion TestSteps"]);
    let req = base.replace("\tif err != nil {\n\t\tt.Fatal(err)\n\t}\n", "\trequire.NoError(t, err)\n");
    clean(&base, &req);
}

#[test]
fn no_error_helper_from_another_file_is_a_no_error_check() {
    let base = file("func TestCreate(t *testing.T) {\n\tif err := Create(); err != nil {\n\t\tt.Fatal(err)\n\t}\n}\n");
    clean(&base, &file("func TestCreate(t *testing.T) {\n\tassertNoErr(t, Create())\n}\n"));
    clean(&base, &file("func TestCreate(t *testing.T) {\n\ttestutil.CheckNoError(t, Create())\n}\n"));
    expect(&edit(&base, &file("func TestCreate(t *testing.T) {\n\tCreate()\n}\n")), &["weakened-assertion TestCreate"]);
}

#[test]
fn bool_equality_is_a_truth_check() {
    let base = total("\tassert.Equal(t, true, Valid(got))\n\tassert.Equal(t, false, Empty(got))");
    clean(&base, &total("\tassert.True(t, Valid(got))\n\tassert.False(t, Empty(got))"));
    clean(&base, &total("\tif !Valid(got) {\n\t\tt.Error(\"valid\")\n\t}\n\tif Empty(got) != false {\n\t\tt.Error(\"empty\")\n\t}"));
}

#[test]
fn table_loop_that_always_stops_in_its_first_pass_runs_one_row() {
    let head = "package cart\n\nimport \"testing\"\n\nfunc TestAdd(t *testing.T) {\n";
    let plain = format!("{head}\tif Add(1, 2) != 3 {{\n\t\tt.Fatal(\"bad\")\n\t}}\n\tif Add(4, 5) != 9 {{\n\t\tt.Fatal(\"bad\")\n\t}}\n}}\n");
    let check = "\t\tif Add(tc.a, tc.b) != tc.want {\n\t\t\tt.Fatal(\"bad\")\n\t\t}\n";
    let table = |pass: &str| format!("{head}\tfor _, tc := range []struct{{ a, b, want int }}{{{{1, 2, 3}}, {{4, 5, 9}}}} {{\n{pass}\t}}\n}}\n");
    for pass in [format!("{check}\t\tbreak\n"), format!("{check}\t\treturn\n")] {
        for (before, after) in [(plain.clone(), table(&pass)), (table(check), table(&pass))] {
            for (b, a) in [(before.clone(), after.clone()), (before.replace('\n', "\r\n"), after.replace('\n', "\r\n"))] {
                expect(&edit(&b, &a), &["deleted-test TestAdd"]);
            }
        }
    }
    // A `break` that ends an inner loop or a `switch`, or one that was already there.
    let inner = format!("\t\tfor i := 0; i < 3; i++ {{\n\t\t\tbreak\n\t\t}}\n\t\tswitch tc.a {{\n\t\tcase 1:\n\t\t\tbreak\n\t\t}}\n{check}");
    clean(&plain, &table(&inner));
    clean(&plain.replace('\n', "\r\n"), &table(&inner).replace('\n', "\r\n"));
    let stops = table(&format!("{check}\t\tbreak\n"));
    clean(&stops, &stops.replace("\tfor _, tc", "\t// The first row only.\n\tfor _, tc"));
}
