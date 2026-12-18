import { expect, test } from "bun:test";
import { index } from "./index";
import { candidates } from "./patterns";
import { packet, select } from "./packet";
import { semantic } from "./semantic";

function fixture(source: string) {
  return index({ rev: "not-HEAD", files: new Map(), omissions: [], sources: new Map([["sample.rs", source]]) }, true);
}

test("eight candidate families, with distinct same-name methods and unrelated work as controls", async () => {
  const map = await fixture(`
    struct A { x: i32, y: i32 } struct B { y: i32, x: i32 }
    struct Other { x: i32, z: i32 }
    impl A { fn read(&self) -> i32 { self.x } }
    impl B { fn read(&self) -> i32 { self.y } }
    fn original(x: i32) { if x < 0 { return; } use_value(x); }
    fn copy(x: i32) { if x < 0 { return; } use_value(x); }
    fn renamed(n: i32) { if n < 0 { return; } use_value(n); }
    fn one(p: Pat) { match p { Pat::A(t) => one(t), Pat::B => {} } }
    fn two(q: Pat) { match q { Pat::A(t) => two(t), Pat::B => log() } }
    fn forward(x: i32) { sink(x) }
    fn work() { compute(); compute(); }
    fn collect(v: Vec<i32>) { let tmp = v.to_vec().into_iter(); }
    fn control(x: i32) { if x > 0 { return; } compute(); different(); }
    fn branch(v: Vec<i32>) { if flag { compute(); } else { compute(); } v.iter(); }
    fn single(q: Pat) { match q { Pat::A(t) => single(t), _ => {} } }
  `);
  expect(map.tree.omissions).toEqual([]);
  const { matches } = candidates(map.items);
  expect(new Set(matches.map(m => m.family))).toEqual(new Set([
    "exact body", "same structure after local renaming", "recursive walk over Pat", "repeated guard",
    "same state fields", "forwarding helper", "adjacent repeated call", "conversion or collection chain",
  ]));
  const names = matches.flatMap(m => m.spans.map(s => s.name));
  for (const name of ["control", "single", "branch", "Other", "read"]) expect(names).not.toContain(name);
  expect(() => select(map, "read")).toThrow("Ambiguous");
  expect(matches.find(m => m.family === "recursive walk over Pat")!.spans.map(s => s.name)).toEqual(["one", "two"]);
  expect(matches.find(m => m.family === "same structure after local renaming")!.spans.map(s => s.name)).toContain("renamed");
});

test("packets show unchanged callers, contracts, deleted items and explicit omissions", async () => {
  const a = await fixture("fn test_it() { apply(); } fn apply() { old(); } fn gone() {}");
  const b = await fixture(`fn test_it() { apply(); } fn apply() { new(); } fn big() { /*${"x".repeat(8000)}*/ }`);
  b.tree.files.set("policy.md", { mode: "100644", oid: "fixture", generated: false });
  b.tree.sources.set("policy.md", "contract");
  const result = await packet(a, b, ["apply", "gone", "big"], ["policy.md"], false, ".");
  expect(result.implementations[0]).toMatchObject({ before: { source: "fn apply() { old(); }" }, after: { source: "fn apply() { new(); }" } });
  expect(result.implementations[1]).toMatchObject({ before: { sameAsAfter: true }, after: { name: "test_it" } });
  expect(result.implementations[2].after).toBeNull();
  expect(result.implementations[3].after).toHaveProperty("omitted");
  expect(result.sources[0]).toMatchObject({ source: "contract" });
  await expect(semantic(b, b.items[0], process.cwd())).rejects.toThrow("trusted clean checkout");
});
