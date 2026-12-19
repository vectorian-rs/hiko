import { expect, test } from "bun:test";
import { audit, checkTrace, witnesses } from "./verify-ranges.ts";

// Exercise evidence checks without making specialist tools a prerequisite for Bun tests.
test("Lean needs every named report exactly once, including axiom-free results", async () => {
  const inventory = await Bun.file("verification/hiko-ranges/Audit.lean").text();
  const reports = Array.from(inventory.matchAll(/^#print axioms (Ranges\.\w+)$/gm),
    m => `'${m[1]}' does not depend on any axioms`).join("\n");
  audit(reports);
  expect(() => audit(reports.split("\n").slice(1).join("\n"))).toThrow("Missing Lean reports");
  expect(() => audit(reports + "\n" + reports)).toThrow("Unexpected Lean");
  expect(() => audit(reports.replace("does not depend on any axioms", "depends on axioms: [sorryAx]")))
    .toThrow("sorryAx");
});

test("a failed checker must show the expected invariant and erroneous acceptance", () => {
  const trace = `Invariant 0 (NarrowingMatchesMembership) violated!
Counterexample trace (1 states):
  lo = -2
  hi = -2
  x = -1
  accepted = true`;
  checkTrace(trace);
  for (const bad of ["invalid config", trace.replace("Membership", "Other"),
    trace.replace("true", "false"), trace.replace("-1", "-2")]) {
    expect(() => checkTrace(bad)).toThrow("NarrowingMatchesMembership");
  }
});

test("an ignored or similarly named Rust test is not a witness", () => {
  for (const output of ["running 0 tests", "test x ... ignored", "test prefix_x ... ok"]) {
    expect(() => witnesses(output, ["x"])).toThrow("Missing Rust witnesses: x");
  }
});
