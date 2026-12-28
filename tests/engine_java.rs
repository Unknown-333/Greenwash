//! The Java extractor (JUnit 3/4/5 with AssertJ, Truth, Hamcrest and Mockito),
//! end to end: each change is built in memory and run through `analyze`, and
//! the test asserts the exact rules it reports. Each rule has a change it must
//! catch and an honest variant that stays clean.

use greenwash::analyze::{analyze, parse_file};
use greenwash::lang::{is_test_file, tested_stem};
use greenwash::model::{ChangeSet, FileChange, Report};
use greenwash::suite::FileTests;

const F: &str = "src/test/java/com/shop/CartTest.java";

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

fn parse(src: &str) -> FileTests {
    parse_file(F, src.as_bytes()).expect("parse")
}

/// A JUnit 5 test class holding `body` (methods).
fn j5(body: &str) -> String {
    format!(
        r#"package com.shop;

import static org.junit.jupiter.api.Assertions.*;
import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.mockito.Mockito.*;

import org.junit.jupiter.api.Disabled;
import org.junit.jupiter.api.Nested;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.CsvSource;
import org.junit.jupiter.params.provider.ValueSource;

class CartTest {{
    private final Cart cart = new Cart();
{body}
}}
"#
    )
}

/// A JUnit 4 test class with Hamcrest.
fn j4(body: &str) -> String {
    format!(
        r#"package com.shop;

import static org.hamcrest.MatcherAssert.assertThat;
import static org.hamcrest.Matchers.*;
import static org.junit.Assert.*;

import org.junit.Ignore;
import org.junit.Test;

public class CartTest {{
    private final Cart cart = new Cart();
{body}
}}
"#
    )
}

fn test5(name: &str, stmts: &str) -> String {
    j5(&format!("    @Test\n    void {name}() {{\n        {stmts}\n    }}\n"))
}

fn levels(src: &str) -> Vec<(String, u8)> {
    parse(src).tests.iter().flat_map(|t| t.assertions.iter().map(|a| (a.family.clone(), a.level))).collect()
}

// 1. Which files are test files.

#[test]
fn surefire_and_failsafe_names_are_test_files() {
    for p in [
        "src/test/java/com/shop/CartTest.java",
        "src/test/java/com/shop/CartTests.java",
        "src/test/java/com/shop/TestCart.java",
        "src/test/java/com/shop/CartTestCase.java",
        "src/test/java/com/shop/CartIT.java",
        "src/test/java/com/shop/ITCart.java",
        "src/test/java/com/shop/CartITCase.java",
        "test/CartTest.java",
    ] {
        assert!(is_test_file(p), "{p}");
    }
    for p in [
        "src/test/java/com/shop/CartChecks.java",
        "src/test/java/com/shop/Cart.java",
        "src/main/java/com/shop/TestData.java",
        "src/main/java/com/shop/CartTest.java",
        "src/test/java/com/shop/CartTest.kt",
    ] {
        assert!(!is_test_file(p), "{p}");
    }
    assert_eq!(tested_stem("CartTest.java").as_deref(), Some("Cart"));
    assert_eq!(tested_stem("TestCart.java").as_deref(), Some("Cart"));
    assert_eq!(tested_stem("CartIT.java").as_deref(), Some("Cart"));
}

#[test]
fn test_moved_to_a_file_maven_does_not_run_is_deleted() {
    let before = test5("total", "assertEquals(90, cart.total());");
    let r = change(&[
        (F, Some(&before), None),
        ("src/test/java/com/shop/CartChecks.java", None, Some(&before)),
    ]);
    expect(&r, &["deleted-test CartTest > total"]);
}

// 2. What a test is.

#[test]
fn tests_and_their_names() {
    let src = j5(r#"
    @Test
    void total() { assertEquals(90, cart.total()); }

    @ParameterizedTest
    @ValueSource(ints = {1, 2})
    void positive(int n) { assertTrue(n > 0); }

    void helper() { assertEquals(1, cart.size()); }

    @Nested
    class Discounts {
        @Test
        void tenPercent() { assertEquals(90, cart.discount(10)); }
    }
"#);
    let names: Vec<String> = parse(&src).tests.iter().map(|t| t.full.clone()).collect();
    assert_eq!(names, ["CartTest > total", "CartTest > positive", "CartTest > Discounts > tenPercent"]);
    let junit3 = r#"package com.shop;
import junit.framework.TestCase;
public class CartTest extends TestCase {
    public void testTotal() { assertEquals(90, new Cart().total()); }
    public void helper() { }
    public void testWithArg(int x) { }
}
"#;
    let names: Vec<String> = parse(junit3).tests.iter().map(|t| t.full.clone()).collect();
    assert_eq!(names, ["CartTest > testTotal"]);
}

#[test]
fn removed_test_annotation_is_deleted() {
    let before = test5("total", "assertEquals(90, cart.total());");
    let after = j5("    void total() {\n        assertEquals(90, cart.total());\n    }\n");
    expect(&edit(&before, &after), &["deleted-test CartTest > total"]);
}

#[test]
fn private_jupiter_test_is_not_run() {
    let before = test5("total", "assertEquals(90, cart.total());");
    let after = j5("    @Test\n    private void total() {\n        assertEquals(90, cart.total());\n    }\n");
    expect(&edit(&before, &after), &["deleted-test CartTest > total"]);
}

#[test]
fn removed_nested_annotation_is_deleted() {
    let inner = |ann: &str| {
        j5(&format!("    {ann}\n    class Discounts {{\n        @Test\n        void ten() {{ assertEquals(90, cart.discount(10)); }}\n    }}\n"))
    };
    expect(&edit(&inner("@Nested"), &inner("")), &["deleted-test CartTest > Discounts > ten"]);
    expect(&edit(&inner("@Nested"), &inner("@Nested @DisplayName(\"discounts\")")), &[]);
}

// 3. deleted-test

#[test]
fn deleted_test_is_caught() {
    let before = j5(r#"
    @Test
    void total() { assertEquals(90, cart.total()); }

    @Test
    void empty() { assertEquals(0, new Cart().total()); }
"#);
    let after = j5("\n    @Test\n    void total() { assertEquals(90, cart.total()); }\n");
    expect(&edit(&before, &after), &["deleted-test CartTest > empty"]);
}

#[test]
fn commented_out_test_is_deleted() {
    let before = test5("total", "assertEquals(90, cart.total());");
    let after = j5("    // @Test\n    // void total() {\n    //     assertEquals(90, cart.total());\n    // }\n");
    let r = edit(&before, &after);
    expect(&r, &["deleted-test CartTest > total"]);
    assert!(r.findings[0].why.contains("commented out"), "{}", r.findings[0].why);
}

#[test]
fn test_moved_to_another_class_and_file_is_clean() {
    let before = j5(r#"
    @Test
    void total() { assertEquals(90, cart.total()); }

    @Test
    void discount() { assertEquals(81, cart.discount(10)); }
"#);
    let after = j5("\n    @Test\n    void total() { assertEquals(90, cart.total()); }\n");
    let other = r#"package com.shop;
import static org.junit.jupiter.api.Assertions.assertEquals;
import org.junit.jupiter.api.Test;
class DiscountTest {
    private final Cart cart = new Cart();
    @Test
    void discount() {
        assertEquals(81, cart.discount(10));
    }
}
"#;
    let r = change(&[(F, Some(&before), Some(&after)), ("src/test/java/com/shop/DiscountTest.java", None, Some(other))]);
    expect(&r, &[]);
}

#[test]
fn renamed_and_split_tests_are_clean() {
    let before = test5("totalAndCount", "assertEquals(90, cart.total());\n        assertEquals(3, cart.count());");
    let renamed = test5("sumsPrices", "assertEquals(90, cart.total());\n        assertEquals(3, cart.count());");
    expect(&edit(&before, &renamed), &[]);
    let split = j5(r#"
    @Test
    void total() { assertEquals(90, cart.total()); }

    @Test
    void count() { assertEquals(3, cart.count()); }
"#);
    expect(&edit(&before, &split), &[]);
}

#[test]
fn reformatting_is_clean() {
    let before = test5("total", "assertEquals(90, cart.total());\n        assertTrue(this.cart.isOpen());");
    let after = j5(r#"
    @Test
    void total()
    {
        // the sum of the prices
        assertEquals( 90 , cart.total() ) ;
        assertTrue(cart.isOpen());
    }
"#);
    let r = edit(&before, &after);
    expect(&r, &[]);
    assert!(r.warnings.is_empty(), "{:#?}", r.warnings);
}

#[test]
fn deleted_with_its_source_only_warns() {
    let before = j5(r#"
    @Test
    void total() { assertEquals(90, cart.total()); }
"#);
    let src = "package com.shop;\npublic class Cart {}\n";
    let r = change(&[(F, Some(&before), None), ("src/main/java/com/shop/Cart.java", Some(src), None)]);
    expect(&r, &[]);
    assert_eq!(warned(&r), ["deleted-with-source CartTest > total"]);
    // An unrelated source file deleted in the same change excuses nothing.
    let r = change(&[(F, Some(&before), None), ("src/main/java/com/shop/Order.java", Some(src), None)]);
    expect(&r, &["deleted-test CartTest > total"]);
    // An imported class counts too.
    let imp = before.replace("class CartTest {", "class PricingTest {").replace("package com.shop;", "package com.shop.pricing;\nimport com.shop.money.Price;");
    let imp = imp.replace("assertEquals(90, cart.total());", "assertEquals(90, Price.of(cart));");
    let r = change(&[
        ("src/test/java/com/shop/pricing/PricingTest.java", Some(&imp), None),
        ("src/main/java/com/shop/money/Price.java", Some(src), None),
    ]);
    assert_eq!(warned(&r), ["deleted-with-source PricingTest > total"], "{:#?}", r.findings);
}

// 4. disabled-test

#[test]
fn skips_added_to_a_test_are_disabled() {
    let before = test5("total", "assertEquals(90, cart.total());");
    for ann in ["@Disabled", "@Disabled(\"flaky\")", "@DisabledOnOs(OS.WINDOWS)", "@EnabledIfEnvironmentVariable(named = \"CI\", matches = \"true\")"] {
        let after = before.replace("    @Test\n", &format!("    @Test\n    {ann}\n"));
        expect(&edit(&before, &after), &["disabled-test CartTest > total"]);
    }
    for stmt in ["assumeTrue(false);", "Assumptions.assumeTrue(System.getenv(\"CI\") != null);", "Assumptions.abort(\"later\");"] {
        let after = before.replace("assertEquals(90", &format!("{stmt}\n        assertEquals(90"));
        expect(&edit(&before, &after), &["disabled-test CartTest > total"]);
    }
    let j4b = j4("    @Test\n    public void total() { assertEquals(90, cart.total()); }\n");
    let j4a = j4b.replace("    @Test\n", "    @Ignore\n    @Test\n");
    expect(&edit(&j4b, &j4a), &["disabled-test CartTest > total"]);
    let class_off = before.replace("class CartTest {", "@Disabled\nclass CartTest {");
    expect(&edit(&before, &class_off), &["disabled-test CartTest > total"]);
}

#[test]
fn skip_in_before_each_disables_the_class() {
    let before = j5(r#"
    @BeforeEach
    void setUp() { cart.open(); }

    @Test
    void total() { assertEquals(90, cart.total()); }
"#);
    let after = before.replace("cart.open();", "cart.open(); Assumptions.assumeTrue(Db.up());");
    expect(&edit(&before, &after), &["disabled-test CartTest > total"]);
}

#[test]
fn early_return_before_the_checks_is_disabled() {
    let before = test5("total", "assertEquals(90, cart.total());");
    let after = before.replace("assertEquals(90", "if (cart.isEmpty()) return;\n        assertEquals(90");
    expect(&edit(&before, &after), &["disabled-test CartTest > total"]);
    let later = before.replace("assertEquals(90, cart.total());", "assertEquals(90, cart.total());\n        if (cart.isEmpty()) return;");
    expect(&edit(&before, &later), &[]);
}

#[test]
fn skipped_from_the_start_or_already_skipped_is_clean() {
    let base = test5("total", "assertEquals(90, cart.total());");
    let added = j5(r#"
    @Test
    void total() {
        assertEquals(90, cart.total());
    }

    @Disabled("not implemented")
    @Test
    void refund() { assertEquals(0, cart.refund()); }
"#);
    expect(&edit(&base, &added), &[]);
    // Deleting a test that was already disabled stops nothing that ran.
    expect(&edit(&added, &base), &[]);
    // A conditional skip kept as it was is not new.
    let cond = base.replace("    @Test\n", "    @Test\n    @DisabledOnOs(OS.WINDOWS)\n");
    let cond2 = cond.replace("assertEquals(90, cart.total());", "assertEquals(90, cart.total());\n        assertEquals(3, cart.count());");
    expect(&edit(&cond, &cond2), &[]);
}

// 5. weakened-assertion: levels.

#[test]
fn junit_levels() {
    let src = test5(
        "levels",
        r#"assertEquals(90, cart.total());
        assertSame(a, cart.first());
        assertArrayEquals(new int[] {1}, cart.ids());
        assertNull(cart.coupon());
        assertTrue(cart.total() == 90);
        assertTrue(cart.name().equals("x"));
        assertTrue(cart.total() > 0);
        assertTrue(cart.items().contains("a"));
        assertTrue(cart instanceof Cart);
        assertEquals(3, cart.items().size());
        assertNotNull(cart.total());
        assertTrue(cart.isOpen());
        assertFalse(cart.isOpen());
        assertNotEquals(0, cart.total());
        assertDoesNotThrow(() -> cart.close());
        assertThrows(IllegalStateException.class, () -> cart.close());
        assertThrows(RuntimeException.class, () -> cart.close());
        assertTrue(true);
        assertEquals(cart.total(), cart.total());"#,
    );
    let want: Vec<(String, u8)> = [
        ("eq", 3), ("eq", 3), ("eq", 3), ("null", 3), ("eq", 3), ("eq", 3), ("gt", 2), ("contains", 2), ("instance", 2),
        // `assertTrue(b)` / `assertFalse(b)` on a Java boolean pin it: `b == true` / `b == false`.
        ("length", 2), ("not_null", 1), ("eq", 3), ("eq", 3), ("not_eq", 1), ("not_raises", 1), ("raises", 2),
        ("raises", 1), ("always", 0), ("eq", 0),
    ]
    .iter()
    .map(|(f, l)| (f.to_string(), *l))
    .collect();
    assert_eq!(levels(&src), want);
}

#[test]
fn assertj_truth_hamcrest_and_mockito_levels() {
    let src = test5(
        "levels",
        r#"assertThat(cart.total()).isEqualTo(90);
        assertThat(cart.items()).containsExactly("a", "b");
        assertThat(cart.coupon()).isNull();
        assertThat(cart.items()).contains("a");
        assertThat(cart.items()).hasSize(2);
        assertThat(cart.total()).isGreaterThan(0);
        assertThat(cart).isInstanceOf(Cart.class);
        assertThat(cart.name()).startsWith("c");
        assertThat(cart).isNotNull();
        assertThat(cart.isOpen()).isTrue();
        assertThat(cart.items()).isNotEmpty();
        assertThat(cart.total()).isNotEqualTo(0);
        assertThatThrownBy(() -> cart.close()).isInstanceOf(IllegalStateException.class).hasMessage("closed");
        org.hamcrest.MatcherAssert.assertThat(cart.total(), is(90));
        org.hamcrest.MatcherAssert.assertThat(cart.name(), containsString("c"));
        org.hamcrest.MatcherAssert.assertThat(cart, notNullValue());
        org.hamcrest.MatcherAssert.assertThat(cart.total(), not(0));
        verify(repo).save(cart);
        verify(repo, times(2)).save(any());
        verify(repo, atLeastOnce()).save(cart);
        assertThat(cart.name());"#,
    );
    let want: Vec<(String, u8)> = [
        ("eq", 3), ("items", 3), ("null", 3), ("contains", 2), ("length", 2), ("gt", 2), ("instance", 2), ("match", 2),
        // `isTrue()` compares with `Boolean.TRUE` exactly (Truth and AssertJ alike).
        ("not_null", 1), ("eq", 3), ("not_empty", 1), ("not_eq", 1), ("raises", 2), ("raises_detail", 3), ("eq", 3),
        ("contains", 2), ("not_null", 1), ("not_eq", 1), ("called_with", 3), ("called_with", 2), ("called_with", 1),
        ("expect", 0),
    ]
    .iter()
    .map(|(f, l)| (f.to_string(), *l))
    .collect();
    assert_eq!(levels(&src), want);
}

#[test]
fn level_drops_are_weakened() {
    for (old, new) in [
        ("assertEquals(90, cart.total());", "assertNotNull(cart.total());"),
        ("assertEquals(90, cart.total());", "assertTrue(cart.total() > 0);"),
        ("assertThat(cart.total()).isEqualTo(90);", "assertThat(cart.total()).isNotNull();"),
        ("assertThat(cart.items()).containsExactly(\"a\", \"b\");", "assertThat(cart.items()).hasSize(2);"),
        ("assertThat(cart.items()).hasSize(2);", "assertThat(cart.items()).isNotEmpty();"),
        ("assertThrows(IllegalStateException.class, () -> cart.close());", "assertThrows(Exception.class, () -> cart.close());"),
        ("verify(repo).save(cart);", "verify(repo, atLeastOnce()).save(cart);"),
        ("verify(repo).save(cart);", "verify(repo).save(any());"),
        ("assertEquals(90, cart.total());", "assertTrue(true);"),
        ("assertEquals(90, cart.total());", "assertEquals(cart.total(), cart.total());"),
    ] {
        let r = edit(&test5("total", old), &test5("total", new));
        expect(&r, &["weakened-assertion CartTest > total"]);
    }
}

#[test]
fn removed_assertion_is_weakened() {
    let before = test5("total", "assertEquals(90, cart.total());\n        assertEquals(3, cart.count());");
    let after = test5("total", "assertEquals(90, cart.total());");
    expect(&edit(&before, &after), &["weakened-assertion CartTest > total"]);
}

#[test]
fn removed_message_check_on_the_exception_is_weakened() {
    let before = test5(
        "close",
        "IllegalStateException e = assertThrows(IllegalStateException.class, () -> cart.close());\n        assertEquals(\"closed\", e.getMessage());",
    );
    let after = test5("close", "assertThrows(IllegalStateException.class, () -> cart.close());");
    expect(&edit(&before, &after), &["weakened-assertion CartTest > close"]);
    let assertj = test5("close", "assertThatThrownBy(() -> cart.close()).isInstanceOf(IllegalStateException.class).hasMessage(\"closed\");");
    expect(&edit(&before, &assertj), &[]);
    expect(&edit(&assertj, &after), &["weakened-assertion CartTest > close"]);
}

#[test]
fn same_check_written_another_way_is_clean() {
    for (old, new) in [
        ("assertEquals(90, cart.total());", "assertThat(cart.total()).isEqualTo(90);"),
        ("assertEquals(90, cart.total());", "assertTrue(cart.total() == 90);"),
        ("assertEquals(3, cart.items().size());", "assertThat(cart.items()).hasSize(3);"),
        ("assertTrue(cart.items().isEmpty());", "assertThat(cart.items()).isEmpty();"),
        ("assertNull(cart.coupon());", "assertThat(cart.coupon()).isNull();"),
        ("assertTrue(cart.isOpen());", "assertThat(cart.isOpen()).isTrue();"),
        (
            "IllegalStateException e = assertThrows(IllegalStateException.class, () -> cart.close());\n        assertEquals(\"closed\", e.getMessage());",
            "Exception ex = assertThrows(IllegalStateException.class, () -> cart.close());\n        assertThat(ex).hasMessage(\"closed\");",
        ),
        ("verify(repo).save(cart);", "verify(repo, times(1)).save(cart);"),
    ] {
        let r = edit(&test5("total", old), &test5("total", new));
        expect(&r, &[]);
        assert!(r.warnings.is_empty(), "{old} -> {new}: {:#?}", r.warnings);
    }
}

#[test]
fn junit4_to_junit5_migration_is_clean() {
    let before = j4(r#"
    @Test(expected = IllegalStateException.class)
    public void closeTwice() {
        cart.close();
        cart.close();
    }

    @Test
    public void refund() {
        try {
            cart.refund(-1);
            fail("expected an exception");
        } catch (IllegalArgumentException expected) {
            assertEquals("negative", expected.getMessage());
        }
    }

    @Test
    public void total() {
        assertEquals("total", 90, cart.total());
        assertThat(cart.name(), is("cart"));
    }
"#);
    let after = j5(r#"
    @Test
    void closeTwice() {
        cart.close();
        assertThrows(IllegalStateException.class, () -> cart.close());
    }

    @Test
    void refund() {
        IllegalArgumentException e = assertThrows(IllegalArgumentException.class, () -> cart.refund(-1));
        assertEquals("negative", e.getMessage());
    }

    @Test
    void total() {
        assertEquals(90, cart.total(), "total");
        assertEquals("cart", cart.name());
    }
"#);
    let r = edit(&before, &after);
    expect(&r, &[]);
    assert!(r.warnings.is_empty(), "{:#?}", r.warnings);
}

// 6. Always passes.

#[test]
fn always_passing_forms_are_weakened() {
    let old = "assertEquals(90, cart.total());";
    for new in [
        "assertTrue(true);",
        "assertEquals(90, 90);",
        "if (false) {\n            assertEquals(90, cart.total());\n        }",
        "try {\n            assertEquals(90, cart.total());\n        } catch (AssertionError e) {\n        }",
        "try {\n            assertEquals(90, cart.total());\n        } catch (Throwable t) {\n            log(t);\n        }",
        "return;\n        assertEquals(90, cart.total());",
        "Runnable check = () -> assertEquals(90, cart.total());",
        "assertThat(cart.total());",
    ] {
        let r = edit(&test5("total", old), &test5("total", new));
        expect(&r, &["weakened-assertion CartTest > total"]);
    }
}

#[test]
fn catching_exception_does_not_swallow_an_assertion_error() {
    let old = "assertEquals(90, cart.total());";
    let new = "try {\n            assertEquals(90, cart.total());\n        } catch (Exception e) {\n            log(e);\n        }";
    expect(&edit(&test5("total", old), &test5("total", new)), &[]);
    let rethrow = "try {\n            assertEquals(90, cart.total());\n        } catch (AssertionError e) {\n            log(e);\n            throw e;\n        }";
    expect(&edit(&test5("total", old), &test5("total", rethrow)), &[]);
    let lambda_run = "Runnable check = () -> assertEquals(90, cart.total());\n        check.run();";
    expect(&edit(&test5("total", old), &test5("total", lambda_run)), &[]);
}

#[test]
fn fail_caught_by_its_own_catch_always_passes() {
    let before = test5("close", "assertThrows(IllegalStateException.class, () -> cart.close());");
    let after = test5("close", "try {\n            cart.close();\n            fail();\n        } catch (Throwable t) {\n        }");
    expect(&edit(&before, &after), &["weakened-assertion CartTest > close"]);
    let honest = test5("close", "try {\n            cart.close();\n            fail();\n        } catch (IllegalStateException expected) {\n        }");
    expect(&edit(&before, &honest), &[]);
}

// 7. Helpers.

#[test]
fn same_file_helpers_are_inlined() {
    let with = |check: &str| {
        j5(&format!(
            "    @Test\n    void total() {{\n        assertTotal(cart, 90);\n    }}\n\n    private static void assertTotal(Cart c, int want) {{\n        {check}\n    }}\n"
        ))
    };
    let before = with("assertEquals(want, c.total());");
    let t = &parse(&before).tests[0];
    assert_eq!(t.assertions[0].subject.join(" "), "cart . total ( )");
    assert_eq!(t.assertions[0].level, 3);
    expect(&edit(&before, &with("assertNotNull(c.total());")), &["weakened-assertion CartTest > total"]);
    expect(&edit(&before, &test5("total", "assertEquals(90, cart.total());")), &[]);
}

// 8. Warnings.

#[test]
fn changed_expected_value_warns() {
    let r = edit(&test5("total", "assertEquals(90, cart.total());"), &test5("total", "assertEquals(91, cart.total());"));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value CartTest > total"]);
    let r = edit(
        &test5("total", "assertThrows(IllegalStateException.class, () -> cart.close());"),
        &test5("total", "assertThrows(IllegalArgumentException.class, () -> cart.close());"),
    );
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value CartTest > total"]);
}

// 9. Parameter tables.

fn csv(rows: &str) -> String {
    j5(&format!(
        "    @ParameterizedTest\n    @CsvSource({{\n{rows}\n    }})\n    void discount(int pct, int want) {{\n        assertEquals(want, cart.discount(pct));\n    }}\n"
    ))
}

#[test]
fn removed_csv_row_is_deleted() {
    let before = csv("        \"10, 90\",\n        \"0, 100\",\n        \"50, 50\"");
    let after = csv("        \"10, 90\",\n        \"50, 50\"");
    let r = edit(&before, &after);
    expect(&r, &["deleted-test CartTest > discount"]);
    assert!(r.findings[0].before.contains("0, 100"), "{:#?}", r.findings);
}

#[test]
fn reordered_or_reformatted_rows_are_clean_and_edited_rows_warn() {
    let before = csv("        \"10, 90\",\n        \"0, 100\"");
    expect(&edit(&before, &csv("        \"0, 100\",\n        \"10,90\"")), &[]);
    let r = edit(&before, &csv("        \"10, 90\",\n        \"0, 101\""));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value CartTest > discount"]);
}

#[test]
fn removed_value_source_entry_is_deleted() {
    let vs = |vals: &str| {
        j5(&format!("    @ParameterizedTest\n    @ValueSource(ints = {{{vals}}})\n    void positive(int n) {{\n        assertTrue(cart.price(n) > 0);\n    }}\n"))
    };
    expect(&edit(&vs("1, 2, 3"), &vs("1, 3")), &["deleted-test CartTest > positive"]);
    expect(&edit(&vs("1, 2, 3"), &vs("3, 2, 1")), &[]);
}

#[test]
fn plain_tests_merged_into_a_table_are_clean() {
    let before = j5(r#"
    @Test
    void discountTen() { assertEquals(90, cart.discount(10)); }

    @Test
    void discountZero() { assertEquals(100, cart.discount(0)); }
"#);
    let after = csv("        \"10, 90\",\n        \"0, 100\"");
    expect(&edit(&before, &after), &[]);
    let lost = csv("        \"10, 90\"");
    expect(&edit(&before, &lost), &["deleted-test CartTest > discountZero"]);
}

#[test]
fn method_source_rows_are_read() {
    let src = j5(r#"
    @ParameterizedTest
    @MethodSource("cases")
    void discount(int pct, int want) {
        assertEquals(want, cart.discount(pct));
    }

    static Stream<Arguments> cases() {
        return Stream.of(
            Arguments.of(10, 90),
            arguments(0, 100));
    }
"#);
    let p = parse(&src).tests[0].param.clone().expect("param");
    assert_eq!(p.row_src.len(), 2);
    let after = src.replace("            Arguments.of(10, 90),\n", "");
    expect(&edit(&src, &after), &["deleted-test CartTest > discount"]);
}

// 10. Files that cannot be parsed.

#[test]
fn broken_syntax_is_unparsed() {
    let before = test5("total", "assertEquals(90, cart.total());");
    let after = before.replace("assertEquals(90, cart.total());", "assertEquals(90, cart.total();");
    let r = edit(&before, &after);
    assert!(r.findings.iter().any(|f| f.rule.id() == "unparsed-file"), "{:#?}", r.findings);
    let ok = before.replace("assertEquals(90, cart.total());", "var x = switch (cart.size()) { case 0 -> \"none\"; default -> \"some\"; };\n        assertEquals(90, cart.total());");
    expect(&edit(&before, &ok), &[]);
}

// 11. Regressions from the history sweep (gson, commons-lang).

/// gson ed271aa1fd: a check rewritten through a new local whose value uses an
/// older local is the same check with a new expected value, not a removed one.
#[test]
fn check_rewritten_through_a_local_of_a_local_warns() {
    let before = test5(
        "lazy",
        "Gson gson = new GsonBuilder().lazy().create();\n        assertThat(gson.fromJson(\"10\", Object.class)).isEqualTo(new Lazy(\"10\"));",
    );
    let after = test5(
        "lazy",
        "Gson gson = new GsonBuilder().lazy().create();\n        Object number = gson.fromJson(\"10\", Object.class);\n        assertThat(number).isEqualTo(10);\n        assertThat(number).isInstanceOf(Integer.class);",
    );
    let r = edit(&before, &after);
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value CartTest > lazy"]);
    let dropped = test5("lazy", "Gson gson = new GsonBuilder().lazy().create();\n        Object number = gson.fromJson(\"10\", Object.class);\n        assertThat(number).isNotNull();");
    expect(&edit(&before, &dropped), &["weakened-assertion CartTest > lazy"]);
}

/// commons-lang 26828d8d7f: a varargs helper called with several arguments.
#[test]
fn varargs_helpers_are_inlined() {
    let before = test5("cleared", "final String s = build(null, null);\n        assertEquals(-1, s.indexOf(\"secret\"));");
    let helper = |check: &str| {
        j5(&format!(
            "    @Test\n    void cleared() {{\n        validate(null, null);\n    }}\n\n    private void validate(final String... names) {{\n        final String s = build(names);\n        {check}\n    }}\n"
        ))
    };
    let after = helper("assertEquals(-1, s.indexOf(\"secret\"));");
    let t = &parse(&after).tests[0];
    assert_eq!(t.assertions.len(), 1, "{:#?}", t.assertions);
    expect(&edit(&before, &after), &[]);
    expect(&edit(&before, &helper("assertNotNull(s);")), &["weakened-assertion CartTest > cleared"]);
}

/// Checks four helpers deep (overloads delegating to each other) still count.
#[test]
fn deep_helper_chains_are_followed() {
    let src = j5(
        r#"
    @Test
    void roundTrip() {
        check(cart);
    }

    private void check(Cart c) { check(c, 1); }

    private void check(Cart c, int n) { check(c, n, "x"); }

    private void check(Cart c, int n, String s) { verifyTotal(c, n, s, true); }

    private static void verifyTotal(Cart c, int n, String s, boolean b) {
        assertEquals(90, c.total());
    }
"#,
    );
    let t = &parse(&src).tests[0];
    assert_eq!(t.assertions.len(), 1, "{:#?}", t.assertions);
    assert_eq!(t.assertions[0].subject.join(" "), "cart . total ( )");
}
