import { describe, expect, test } from "vitest";
import { parseQuery } from "../src/search/query";

describe("parseQuery", () => {
  test("splits plain terms and lowercases them", () => {
    expect(parseQuery("Red  Shoes")).toEqual({
      terms: ["red", "shoes"],
      filters: {},
      exclude: [],
    });
  });

  // filters are key:value pairs; the key is case-insensitive
  test("reads key:value filters", () => {
    expect(parseQuery("shoes size:42 brand:Acme").filters).toEqual({
      size: "42",
      brand: "Acme",
    });
  });

  test("keeps colons inside a filter value", () => {
    expect(parseQuery("url:https://example.com").filters).toEqual({
      url: "https://example.com",
    });
  });

  test("collects excluded terms", () => {
    expect(parseQuery("shoes -Leather -suede").exclude).toEqual([
      "leather",
      "suede",
    ]);
  });

  test("treats a lone dash as a term", () => {
    expect(parseQuery("a - b").terms).toEqual(["a", "-", "b"]);
  });

  test("returns an empty query for blank input", () => {
    expect(parseQuery("   ")).toEqual({
      terms: [],
      filters: {},
      exclude: [],
    });
  });
});
