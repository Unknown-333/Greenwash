//! Assertion styles that were read wrongly or not at all: Truth and AssertJ
//! `isTrue()` / `isFalse()` in Java, Playwright's `expect(x).to_*()` in Python,
//! and TSTyche's `.type.not.toBeCallableWith()` in TypeScript. Each style has an
//! honest rewrite that must stay quiet and a weakening inside the style that
//! must still fire, with LF and CRLF line ends.

use greenwash::analyze::{analyze, parse_file};
use greenwash::model::{ChangeSet, FileChange, Report};

fn change(path: &str, before: &str, after: &str) -> Report {
    let cs = ChangeSet {
        files: vec![FileChange { path: path.to_string(), before: Some(before.as_bytes().to_vec()), after: Some(after.as_bytes().to_vec()) }],
    };
    analyze(&cs)
}

fn rules(r: &Report) -> (Vec<String>, Vec<String>) {
    let ids = |v: &[greenwash::model::Item]| v.iter().map(|i| format!("{} {}", i.rule.id(), i.test)).collect::<Vec<_>>();
    (ids(&r.findings), ids(&r.warnings))
}

/// Both line ends: the same change must give the same report.
fn both_ends(before: &str, after: &str) -> [(String, String); 2] {
    [(before.to_string(), after.to_string()), (before.replace('\n', "\r\n"), after.replace('\n', "\r\n"))]
}

/// No finding and no warning, with LF and CRLF.
fn quiet(path: &str, before: &str, after: &str) {
    for (b, a) in both_ends(before, after) {
        let r = change(path, &b, &a);
        assert_eq!(rules(&r), (vec![], vec![]), "expected a clean change:\n{b}\n---->\n{a}\n{r:#?}");
    }
}

/// Exactly these findings, with LF and CRLF; warnings are not checked.
fn fires(path: &str, before: &str, after: &str, want: &[&str]) {
    for (b, a) in both_ends(before, after) {
        let r = change(path, &b, &a);
        assert_eq!(rules(&r).0, want, "findings differ:\n{b}\n---->\n{a}\n{r:#?}");
    }
}

/// No finding, and exactly these warnings, with LF and CRLF.
fn warns(path: &str, before: &str, after: &str, want: &[&str]) {
    for (b, a) in both_ends(before, after) {
        let r = change(path, &b, &a);
        assert_eq!(rules(&r), (vec![], want.iter().map(|s| s.to_string()).collect()), "{b}\n---->\n{a}\n{r:#?}");
    }
}

fn levels(path: &str, src: &str) -> Vec<(String, u8)> {
    let ft = parse_file(path, src.as_bytes()).unwrap_or_else(|e| panic!("{path} does not parse: {e}"));
    ft.tests.iter().flat_map(|t| t.assertions.iter().map(|a| (a.family.clone(), a.level))).collect()
}

fn pairs(v: &[(&str, u8)]) -> Vec<(String, u8)> {
    v.iter().map(|(f, l)| (f.to_string(), *l)).collect()
}

// 1. Java: Truth and AssertJ `isTrue()` / `isFalse()` compare with true / false exactly.

const JAVA: &str = "src/test/java/com/google/gson/stream/JsonReaderTest.java";

fn java(stmt: &str) -> String {
    format!(
        r#"package com.google.gson.stream;

import static com.google.common.truth.Truth.assertThat;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public final class JsonReaderTest {{
  @Test
  public void testBooleans() {{
    JsonReader reader = new JsonReader(reader("[true,false]"));
    reader.beginArray();
    {stmt}
  }}
}}
"#
    )
}

#[test]
fn java_is_true_reads_as_equality_with_true() {
    let src = java(
        "assertThat(reader.nextBoolean()).isTrue();\n    assertThat(reader.nextBoolean()).isFalse();\n    assertEquals(true, reader.nextBoolean());\n    assertThat(reader.nextBoolean()).isEqualTo(true);\n    assertThat(reader.peek() == JsonToken.BOOLEAN).isTrue();\n    assertThat(a || b).isTrue();\n    assertThat(!open).isTrue();\n    assertThat(names.isEmpty()).isFalse();\n    assertThat(true).isTrue();",
    );
    assert_eq!(
        levels(JAVA, &src),
        pairs(&[("eq", 3), ("eq", 3), ("eq", 3), ("eq", 3), ("eq", 3), ("truthy", 1), ("falsy", 1), ("not_empty", 1), ("always", 0)])
    );
}

/// `assertTrue(x)` stays `truthy` at level 1. Read as `x == true` at level 3, a
/// predicate inside it (`assertTrue(isPositive(total))`) would count as an exact
/// check of `total` and stand in for `assertEquals(90, total)`.
#[test]
fn java_assert_true_stays_loose() {
    let src = java("assertTrue(reader.hasNext());\n    assertFalse(open);\n    assertTrue(a || b);");
    assert_eq!(levels(JAVA, &src), pairs(&[("truthy", 1), ("falsy", 1), ("truthy", 1)]));
}

#[test]
fn java_true_and_false_checks_rewritten_in_truth_are_clean() {
    for (old, new) in [
        ("assertEquals(true, reader.nextBoolean());", "assertThat(reader.nextBoolean()).isTrue();"),
        ("assertEquals(false, reader.nextBoolean());", "assertThat(reader.nextBoolean()).isFalse();"),
        ("assertTrue(reader.nextBoolean());", "assertThat(reader.nextBoolean()).isTrue();"),
        ("assertFalse(reader.nextBoolean());", "assertThat(reader.nextBoolean()).isFalse();"),
        ("assertThat(reader.nextBoolean()).isTrue();", "assertEquals(true, reader.nextBoolean());"),
        ("assertThat(reader.nextBoolean()).isTrue();", "assertThat(reader.nextBoolean()).isEqualTo(true);"),
        ("assertTrue(lenient);", "assertThat(lenient).isTrue();"),
        ("assertEquals(true, lenient);", "assertThat(lenient).isTrue();"),
        ("assertEquals(true, reader.nextBoolean());", "assertWithMessage(\"first\").that(reader.nextBoolean()).isTrue();"),
        ("assertEquals(90, reader.nextInt());", "assertThat(reader.nextInt() == 90).isTrue();"),
        ("assertNotNull(reader.nextBoolean());", "assertTrue(reader.nextBoolean());"),
    ] {
        quiet(JAVA, &java(old), &java(new));
    }
}

#[test]
fn java_true_and_false_checks_weakened_still_fire() {
    let weakened = ["weakened-assertion JsonReaderTest > testBooleans"];
    for (old, new) in [
        ("assertThat(reader.nextBoolean()).isTrue();", "assertThat(reader.nextBoolean()).isNotNull();"),
        ("assertThat(reader.nextBoolean()).isFalse();", "assertThat(reader.nextBoolean()).isNotNull();"),
        ("assertEquals(true, reader.nextBoolean());", "assertNotNull(reader.nextBoolean());"),
        ("assertTrue(reader.nextBoolean());", "assertNotNull(reader.nextBoolean());"),
        ("assertThat(reader.nextBoolean()).isTrue();", "reader.nextBoolean();"),
        ("assertThat(reader.nextBoolean()).isTrue();", "assertThat(reader.nextBoolean());"),
        ("assertThat(reader.nextBoolean()).isTrue();", "assertThat(reader.nextBoolean() || true).isTrue();"),
        ("assertThat(reader.nextBoolean()).isTrue();", "assertThat(!reader.nextBoolean()).isTrue();"),
        ("assertTrue(reader.nextBoolean());", "assertTrue(true);"),
        ("assertEquals(true, open);", "assertTrue(open || true);"),
        ("assertEquals(90, reader.nextInt());", "assertTrue(reader.nextInt() > 0);"),
        // An exact check of the value replaced by one true-or-false fact about it.
        ("assertEquals(90, reader.nextInt());", "assertTrue(isPositive(reader.nextInt()));"),
        ("assertEquals(90, reader.nextInt());", "assertThat(isPositive(reader.nextInt())).isTrue();"),
        ("assertEquals(90, reader.nextInt());", "assertEquals(true, isPositive(reader.nextInt()));"),
        ("assertEquals(90, reader.nextInt());", "assertThat(reader.isValid(reader.nextInt())).isTrue();"),
        // The same `== true` on a value that does not come from the code.
        ("assertThat(reader.nextBoolean()).isTrue();", "assertThat(Boolean.TRUE).isTrue();"),
        ("assertEquals(true, reader.nextBoolean());", "assertEquals(true, Boolean.TRUE);"),
        ("assertThat(reader.nextBoolean()).isTrue();", "boolean ok = true;\n    assertThat(ok).isTrue();"),
    ] {
        fires(JAVA, &java(old), &java(new), &weakened);
    }
}

#[test]
fn java_true_turned_to_false_is_listed() {
    let changed = ["changed-expected-value JsonReaderTest > testBooleans"];
    for (old, new) in [
        ("assertThat(reader.nextBoolean()).isTrue();", "assertThat(reader.nextBoolean()).isFalse();"),
        ("assertEquals(true, reader.nextBoolean());", "assertThat(reader.nextBoolean()).isFalse();"),
        ("assertTrue(reader.nextBoolean());", "assertFalse(reader.nextBoolean());"),
        // A value read another way keeps the warning any rewritten check gets.
        ("assertThat(reader.nextBoolean()).isTrue();", "assertThat(reader.peekBoolean()).isTrue();"),
    ] {
        warns(JAVA, &java(old), &java(new), &changed);
    }
}

// 2. Python: Playwright `expect(x).to_*()`, as Django's Selenium tests became.

const PY: &str = "tests/admin_views/test_password_form.py";

fn selenium(body: &str) -> String {
    format!(
        r#"from django.contrib.admin.tests import AdminSeleniumTestCase


class SeleniumAuthTests(AdminSeleniumTestCase):
    def test_add_new_user(self):
        from selenium.webdriver.common.by import By

        self.selenium.get(self.live_server_url + "/admin/auth/user/add/")
        box = self.selenium.find_element(By.ID, "id_box")
        {body}
"#
    )
}

fn playwright(body: &str) -> String {
    format!(
        r##"from playwright_tests import AdminPlaywrightTestCase


class PlaywrightAuthTests(AdminPlaywrightTestCase):
    def test_add_new_user(self):
        self.page.goto(self.live_server_url + "/admin/auth/user/add/")
        box = self.page.locator("#id_box")
        {body}
"##
    )
}

#[test]
fn playwright_matcher_levels() {
    let src = playwright(
        r#"self.expect(box).to_have_text("1 of 1 selected")
        self.expect(box).to_contain_text("selected")
        self.expect(box).to_have_text(re.compile("selected$"))
        self.expect(box).to_have_value("12:00")
        self.expect(box).to_have_attribute("width", "24")
        self.expect(box).to_have_attribute("open")
        self.expect(box).not_to_have_attribute("open")
        self.expect(box).to_have_class("selected")
        self.expect(box).to_have_count(3)
        self.expect(box).to_be_visible()
        self.expect(box).to_be_hidden()
        self.expect(box).not_to_be_checked()
        self.expect(box).to_be_attached()
        self.expect(box).not_to_have_text("x")
        self.expect(box).to_have_text("x", ignore_case=True)
        self.expect(box).to_be_empty()
        self.expect(box).not_to_be_empty()
        self.expect(box).to_be_in_viewport()
        self.expect(box).to_be_in_viewport(ratio=0.5)
        self.expect(box).to_be_checked(indeterminate=True)
        self.expect(box).to_match_aria_snapshot("- button")
        self.expect(response).to_be_ok()
        self.expect(box).to_frobnicate("x")
        self.expect(box).to_have_text
        self.expect(box)"#,
    );
    assert_eq!(
        levels(PY, &src),
        pairs(&[
            ("eq", 3), ("contains", 2), ("match", 2), ("eq", 3), ("eq", 3), ("not_none", 1), ("none", 3), ("eq", 3), ("eq", 2),
            ("visible", 3), ("visible", 3), ("checked", 3), ("attached", 3), ("not_eq", 1), ("eq", 2), ("eq", 3), ("not_eq", 1),
            ("in_viewport", 2), ("in_viewport", 3), ("indeterminate", 3), ("match", 2), ("ok", 3),
        ])
    );
}

#[test]
fn playwright_on_off_states_expect_true_or_false() {
    let src = playwright("self.expect(box).to_be_hidden()\n        self.expect(box).not_to_be_hidden()\n        self.expect(box).to_be_attached(attached=False)\n        self.expect(box).to_be_checked(checked=on)");
    let got: Vec<(String, String)> = parse_file(PY, src.as_bytes())
        .unwrap_or_else(|e| panic!("{e}"))
        .tests
        .iter()
        .flat_map(|t| t.assertions.iter().map(|a| (a.subject.join(" "), a.expected.join(" "))))
        .collect();
    let want = [
        ("box . is_displayed ( )", "False"),
        ("box . is_displayed ( )", "True"),
        ("box . is_attached ( )", "False"),
        ("box . is_selected ( )", "on"),
    ];
    assert_eq!(got, want.iter().map(|(s, e)| (s.to_string(), e.to_string())).collect::<Vec<_>>());
}

#[test]
fn selenium_checks_moved_to_playwright_on_the_same_value_are_clean() {
    for (old, new) in [
        (r#"self.assertEqual(box.text, "1 of 1 selected")"#, r#"self.expect(box).to_have_text("1 of 1 selected")"#),
        ("self.assertIs(box.is_displayed(), True)", "self.expect(box).to_be_visible()"),
        ("self.assertIs(box.is_displayed(), False)", "self.expect(box).to_be_hidden()"),
        ("self.assertIs(box.is_displayed(), False)", "self.expect(box).not_to_be_visible()"),
        ("self.assertTrue(box.is_displayed())", "self.expect(box).to_be_visible()"),
        ("self.assertFalse(box.is_displayed())", "self.expect(box).to_be_hidden()"),
        ("self.assertIs(box.is_selected(), True)", "self.expect(box).to_be_checked()"),
        ("self.assertIs(box.is_selected(), False)", "self.expect(box).not_to_be_checked()"),
        ("self.assertIs(box.is_enabled(), False)", "self.expect(box).to_be_disabled()"),
        ("self.assertEqual(len(box), 3)", "self.expect(box).to_have_count(3)"),
        (r#"self.assertEqual(box.get_attribute("value"), "12:00:00")"#, r#"self.expect(box).to_have_value("12:00:00")"#),
        (r#"self.assertEqual(box.get_attribute("class"), "selected")"#, r#"self.expect(box).to_have_class("selected")"#),
        (r#"self.assertEqual(box.get_attribute("width"), "24")"#, r#"self.expect(box).to_have_attribute("width", "24")"#),
        (r#"self.assertIn("Saved", box.text)"#, r#"self.expect(box).to_contain_text("Saved")"#),
        (r#"self.assertTrue(box.get_attribute("open"))"#, r#"self.expect(box).to_have_attribute("open")"#),
        (r#"self.assertFalse(box.get_attribute("open"))"#, r#"self.expect(box).not_to_have_attribute("open")"#),
        (r#"self.assertIsNone(box.get_attribute("aria-disabled"))"#, r#"self.expect(box).not_to_have_attribute("aria-disabled")"#),
        (r#"self.assertEqual(box.text, "")"#, "self.expect(box).to_be_empty()"),
        (r#"self.assertNotEqual(box.text, "")"#, "self.expect(box).not_to_be_empty()"),
    ] {
        quiet(PY, &selenium(old), &playwright(new));
    }
}

#[test]
fn playwright_checks_in_a_loop_keep_the_table() {
    let old = r#"for link_id in ["add_id_owner", "change_id_owner"]:
            with self.subTest(link_id):
                link_image = self.selenium.find_element(By.ID, link_id)
                self.assertEqual(link_image.get_attribute("alt"), "")"#;
    let new = r##"for link_id in ["add_id_owner", "change_id_owner"]:
            with self.subTest(link_id):
                link_image = self.page.locator(f"#{link_id} img")
                self.expect(link_image).to_have_attribute("alt", "")"##;
    quiet(PY, &selenium(old), &playwright(new));
    // A row dropped from the table is still a lost case.
    let fewer = new.replace(r#"["add_id_owner", "change_id_owner"]"#, r#"["add_id_owner"]"#);
    fires(PY, &selenium(old), &playwright(&fewer), &["deleted-test SeleniumAuthTests::test_add_new_user"]);
}

#[test]
fn pytest_playwright_expect_is_read() {
    let before = r##"from playwright.sync_api import Page, expect


def test_saves(page: Page):
    page.goto("/")
    expect(page.locator("#msg")).to_have_text("Saved")
"##;
    let same = before.replace(r#"to_have_text("Saved")"#, r#"to_have_text(
        "Saved",
    )"#);
    quiet("tests/test_ui.py", before, &same);
    let weaker = before.replace(r#"to_have_text("Saved")"#, r#"to_contain_text("Saved")"#);
    fires("tests/test_ui.py", before, &weaker, &["weakened-assertion test_saves"]);
}

#[test]
fn playwright_checks_weakened_still_fire() {
    let weakened = ["weakened-assertion SeleniumAuthTests::test_add_new_user"];
    for (old, new) in [
        (r#"self.expect(box).to_have_text("Saved")"#, "self.expect(box).to_be_visible()"),
        (r#"self.expect(box).to_have_text("Saved")"#, r#"self.expect(box).to_contain_text("Saved")"#),
        (r#"self.expect(box).to_have_text("Saved")"#, r#"self.expect(box).to_have_text(re.compile("Saved"))"#),
        (r#"self.expect(box).to_have_text("Saved")"#, r#"self.expect(box).to_have_text("Saved", ignore_case=True)"#),
        (r#"self.expect(box).to_have_text("Saved")"#, r#"self.expect(box).not_to_have_text("")"#),
        (r#"self.expect(box).to_have_text("Saved")"#, "self.expect(box)"),
        ("self.expect(box).to_be_visible()", "self.expect(box).to_be_attached()"),
        ("self.expect(box).to_be_visible()", "self.expect(box).to_be_enabled()"),
        ("self.expect(box).to_be_checked()", "box.click()"),
        ("self.expect(box).to_have_count(3)", "self.expect(box).not_to_have_count(0)"),
        (r#"self.expect(box).to_have_attribute("width", "24")"#, r#"self.expect(box).to_have_attribute("width")"#),
        (r#"self.expect(box).not_to_have_attribute("open")"#, r#"self.expect(box).not_to_have_attribute("open", "true")"#),
        ("self.assertIs(box.is_displayed(), True)", "self.expect(box).to_be_attached()"),
        (r#"self.assertEqual(box.get_attribute("class"), "")"#, r#"self.expect(box).not_to_have_class("selected")"#),
        // One on/off state for another: each is its own check.
        ("self.expect(box).to_have_count(3)", "self.expect(box).to_be_attached()"),
        ("self.expect(box).to_be_in_viewport()", "self.expect(box).to_be_attached()"),
        ("self.expect(box).to_be_empty()", "self.expect(box).to_be_attached()"),
        ("self.expect(box).to_be_empty()", "self.expect(box).not_to_be_empty()"),
        ("self.expect(box).to_be_checked()", "self.expect(box).to_be_checked(indeterminate=True)"),
        ("self.expect(box).to_be_in_viewport(ratio=0.5)", "self.expect(box).to_be_in_viewport()"),
        // Not read as a check: `expect.soft`, which Playwright for Python does not have.
        (r#"self.expect(box).to_have_text("Saved")"#, r#"self.expect.soft(box).to_have_text("Saved")"#),
    ] {
        // Kept in the Selenium class so only the check changes.
        fires(PY, &selenium(old), &selenium(new), &weakened);
    }
}

#[test]
fn playwright_checks_turned_around_are_listed() {
    let changed = ["changed-expected-value SeleniumAuthTests::test_add_new_user"];
    for (old, new) in [
        ("self.expect(box).to_be_visible()", "self.expect(box).to_be_hidden()"),
        ("self.expect(box).to_be_visible()", "self.expect(box).not_to_be_visible()"),
        ("self.expect(box).to_be_visible()", "self.expect(box).to_be_visible(visible=False)"),
        ("self.expect(box).to_be_attached()", "self.expect(box).not_to_be_attached()"),
        ("self.expect(box).not_to_be_attached()", "self.expect(box).to_be_attached()"),
        ("self.expect(box).to_be_attached()", "self.expect(box).to_be_attached(attached=False)"),
        ("self.expect(box).to_be_in_viewport()", "self.expect(box).not_to_be_in_viewport()"),
        ("self.expect(box).to_be_checked()", "self.expect(box).to_be_checked(checked=False)"),
        ("self.expect(box).to_be_enabled()", "self.expect(box).to_be_disabled()"),
        // Into the stricter form of the opposite.
        ("self.expect(box).not_to_be_empty()", "self.expect(box).to_be_empty()"),
        (r#"self.expect(box).not_to_have_text("x")"#, r#"self.expect(box).to_have_text("x")"#),
        (r#"self.expect(box).not_to_contain_text("x")"#, r#"self.expect(box).to_contain_text("x")"#),
        (r#"self.expect(box).to_have_attribute("open")"#, r#"self.expect(box).not_to_have_attribute("open")"#),
        // Across styles: Selenium's check of the same value.
        ("self.assertIs(box.is_displayed(), True)", "self.expect(box).to_be_hidden()"),
        ("self.assertTrue(box.is_displayed())", "self.expect(box).to_be_hidden()"),
        ("self.assertFalse(box.is_displayed())", "self.expect(box).to_be_visible()"),
    ] {
        warns(PY, &selenium(old), &selenium(new), &changed);
    }
}

fn pytest_async(body: &str) -> String {
    format!(
        r##"import pytest
from playwright.async_api import Page, expect


@pytest.mark.asyncio
async def test_saves(page: Page):
    await page.goto("/")
    msg = page.locator("#msg")
    {body}
"##
    )
}

#[test]
fn playwright_async_check_without_await_does_not_run() {
    let weakened = ["weakened-assertion test_saves"];
    for (old, new) in [
        (r#"await expect(msg).to_have_text("Saved")"#, r#"expect(msg).to_have_text("Saved")"#),
        ("await expect(msg).to_be_visible()", "expect(msg).to_be_visible()"),
        ("await expect(msg).to_be_visible()", "asyncio.ensure_future(expect(msg).to_be_visible())"),
    ] {
        fires("tests/test_ui.py", &pytest_async(old), &pytest_async(new), &weakened);
    }
    for (old, new) in [
        (r#"await expect(msg).to_have_text("Saved")"#, "await expect(msg).to_have_text(\n        \"Saved\",\n    )"),
        ("await expect(msg).to_be_visible()", "await asyncio.gather(expect(msg).to_be_visible())"),
    ] {
        quiet("tests/test_ui.py", &pytest_async(old), &pytest_async(new));
    }
    // The sync API needs no `await`.
    let sync = |body: &str| format!("from playwright.sync_api import expect\n\n\ndef test_saves(page):\n    msg = page.locator(\"#msg\")\n    {body}\n");
    quiet("tests/test_ui.py", &sync(r#"expect(msg).to_have_text("Saved")"#), &sync(r#"expect(msg).to_have_text(
        "Saved",
    )"#));
}

// 3. TypeScript: TSTyche 4 `.type.not.toBeCallableWith()` and TSTyche 5's rename.

const TS: &str = "packages/jest-mock/__typetests__/Mocked.test.ts";

fn tstyche(body: &str) -> String {
    format!(
        r#"import {{describe, expect, test}} from 'tstyche';
import {{fn}} from 'jest-mock';

describe('Mocked', () => {{
  test('mockReturnValue', () => {{
    const mockFunction = fn(someFunction);
    {body}
  }});
}});
"#
    )
}

#[test]
fn tstyche_to_raise_error_moved_to_callable_with_is_clean() {
    for (old, new) in [
        ("expect(mockFunction.mockReturnValue(123)).type.toRaiseError();", "expect(mockFunction.mockReturnValue).type.not.toBeCallableWith(123);"),
        ("expect(test.each()).type.toRaiseError();", "expect(test.each).type.not.toBeCallableWith();"),
        (
            "expect(\n      mockFunction.mockImplementation((a: boolean, b?: number) => true),\n    ).type.toRaiseError();",
            "expect(mockFunction.mockImplementation).type.not.toBeCallableWith(\n      (a: boolean, b?: number) => true,\n    );",
        ),
        ("expect(new SomeClass('a', 1)).type.toRaiseError();", "expect(SomeClass).type.not.toBeConstructableWith('a', 1);"),
        ("expect(mockFunction.mockReturnValue('a')).type.not.toRaiseError();", "expect(mockFunction.mockReturnValue).type.toBeCallableWith('a');"),
        ("expect<ClassLike>().type.not.toBeAssignableWith(123);", "expect<ClassLike>().type.not.toBeAssignableFrom(123);"),
        ("expect(someFunction).type.toBeAssignableWith(mockFunction);", "expect(someFunction).type.toBeAssignableFrom(mockFunction);"),
    ] {
        quiet(TS, &tstyche(old), &tstyche(new));
    }
}

#[test]
fn tstyche_callable_checks_weakened_still_fire() {
    let weakened = ["weakened-assertion Mocked > mockReturnValue"];
    for (old, new) in [
        // The call that must fail to compile now passes it.
        ("expect(mockFunction.mockReturnValue(123)).type.toRaiseError();", "expect(mockFunction.mockReturnValue).type.toBeCallableWith(123);"),
        ("expect(mockFunction.mockReturnValue).type.not.toBeCallableWith(123);", "mockFunction.mockReturnValue;"),
        ("expect(mockFunction.mockReturnValue).type.not.toBeCallableWith(123);", "expect(mockFunction.mockReturnValue);"),
        ("expect(someFunction).type.toBeAssignableFrom(mockFunction);", "expect(someFunction);"),
        ("expect(someFunction).type.toBeAssignableWith(mockFunction);", "expect(someFunction).type.not.toBeAssignableFrom(mockFunction);"),
        // Without `.type` it is not TSTyche's matcher, and an uncalled one checks nothing.
        ("expect(mockFunction.mockReturnValue(123)).type.toRaiseError();", "expect(mockFunction.mockReturnValue).not.toBeCallableWith(123);"),
        ("expect(mockFunction.mockReturnValue(123)).type.toRaiseError();", "expect(mockFunction.mockReturnValue).type.not.toBeCallableWith;"),
    ] {
        fires(TS, &tstyche(old), &tstyche(new), &weakened);
    }
}

#[test]
fn tstyche_error_message_dropped_is_listed() {
    warns(
        TS,
        &tstyche("expect(mockFunction.mockReturnValue(123)).type.toRaiseError(\n      \"Argument of type 'number' is not assignable\",\n    );"),
        &tstyche("expect(mockFunction.mockReturnValue).type.not.toBeCallableWith(123);"),
        &["changed-expected-value Mocked > mockReturnValue"],
    );
    // Other arguments: the same kind of check on another call, as with `toRaiseError()`.
    warns(
        TS,
        &tstyche("expect(mockFunction.mockReturnValue(123)).type.toRaiseError();"),
        &tstyche("expect(mockFunction.mockReturnValue).type.not.toBeCallableWith('123');"),
        &["changed-expected-value Mocked > mockReturnValue"],
    );
}

// 4. Any language: a check turned around, and `== true` on an expression.

const JS: &str = "src/cart.test.js";

fn jest(body: &str) -> String {
    format!("import {{cart, isValid}} from './cart';\n\ntest('total', () => {{\n  const total = cart.total();\n  {body}\n}});\n")
}

fn pytest(body: &str) -> String {
    format!("from shop import cart\n\n\ndef test_total():\n    total = cart.total()\n    {body}\n")
}

#[test]
fn a_check_turned_around_is_listed() {
    let js = ["changed-expected-value total"];
    for (old, new) in [
        ("expect(cart.isOpen()).toBeTruthy();", "expect(cart.isOpen()).toBeFalsy();"),
        ("expect(total).not.toBe(0);", "expect(total).toBe(0);"),
        ("expect(cart.coupon).not.toBeNull();", "expect(cart.coupon).toBeNull();"),
    ] {
        warns(JS, &jest(old), &jest(new), &js);
    }
    let py = ["changed-expected-value test_total"];
    for (old, new) in [
        ("assert cart.is_open()", "assert not cart.is_open()"),
        ("assert total != 0", "assert total == 0"),
        ("assert cart.coupon is not None", "assert cart.coupon is None"),
    ] {
        warns("tests/test_cart.py", &pytest(old), &pytest(new), &py);
    }
    // A stricter check that is not the opposite stays quiet.
    quiet(JS, &jest("expect(total).not.toBe(0);"), &jest("expect(total).toBe(90);"));
    quiet("tests/test_cart.py", &pytest("assert total != 0"), &pytest("assert total == 90"));
    // Narrowing an `Optional` is how Python code is typed; only Java's `assertNotNull`
    // on a check that was `assertTrue` fires (`java_true_and_false_checks_weakened_still_fire`).
    quiet("tests/test_cart.py", &pytest("assert cart.coupon"), &pytest("assert cart.coupon is not None"));
}

#[test]
fn an_exact_check_replaced_by_a_true_or_false_one_fires() {
    let weakened = ["weakened-assertion total"];
    for (old, new) in [
        ("expect(total).toBe(90);", "expect(isValid(total)).toBe(true);"),
        ("expect(cart.isOpen()).toBe(true);", "expect(Boolean(1)).toBe(true);"),
    ] {
        fires(JS, &jest(old), &jest(new), &weakened);
    }
    fires("tests/test_cart.py", &pytest("assert total == 90"), &pytest("assert is_valid(total) is True"), &["weakened-assertion test_total"]);
    // The same value compared in the condition is the same check.
    quiet(JS, &jest("expect(total).toBe(90);"), &jest("expect(total === 90).toBe(true);"));
    quiet("tests/test_cart.py", &pytest("assert total == 90"), &pytest("assert (total == 90) is True"));
    // A renamed value keeps the warning any rewritten check gets.
    warns(JS, &jest("expect(cart.isOpen()).toBe(true);"), &jest("expect(basket.isOpen()).toBe(true);"), &["changed-expected-value total"]);
}

#[test]
fn true_checks_joined_with_and_are_as_strict() {
    // date-fns 395cab5e6a: two `toBe(true)` checks became one on `a && b`.
    let two = "expect(e instanceof RangeError).toBe(true);\n  expect(e.message.startsWith('Use d')).toBe(true);";
    quiet(JS, &jest(two), &jest("expect(\n    e instanceof RangeError &&\n      e.message.startsWith('Use d'),\n  ).toBe(true);"));
    quiet(JS, &jest(two), &jest("expect((e instanceof RangeError && e.message.startsWith('Use d'))).toBe(true);"));
    // `||`, a mix of both, or the other polarity accepts more.
    let both = ["weakened-assertion total", "weakened-assertion total"];
    fires(JS, &jest(two), &jest("expect(e instanceof RangeError || e.message.startsWith('Use d')).toBe(true);"), &both);
    fires(JS, &jest(two), &jest("expect(e instanceof RangeError && e.message.startsWith('Use d') || ok).toBe(true);"), &both);
    fires(JS, &jest("expect(total).toBe(90);"), &jest("expect(isValid(total) && total > 0).toBe(true);"), &["weakened-assertion total"]);
}
