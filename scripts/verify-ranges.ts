// Opt-in only. Use installed toolchains and cached Cargo dependencies.
import { main, requireTools, root, toolchain } from "./common.ts";

const lean = root + "/verification/hiko-ranges";
const theorems = ["same_members", "contains_iff", "contains_refl", "contains_trans",
  "top_contains", "widen_value", "narrow_success", "narrow_value"];
const allowed = new Set(["propext", "Classical.choice", "Quot.sound"]);

export function audit(report: string) {
  const pending = new Set(theorems);
  for (const line of report.trim().split("\n").filter(Boolean)) {
    const match = /^'Ranges\.(\w+)' (?:does not depend on any axioms|depends on axioms: \[(.+)\])$/.exec(line);
    if (!match || !pending.delete(match[1]) || match[2]?.split(", ").some(a => !allowed.has(a))) {
      throw new Error("Unexpected Lean axiom report: " + line);
    }
  }
  if (pending.size) throw new Error(`Missing Lean reports: ${[...pending].join(", ")}`);
}

async function check(args: string[], cwd = root, expected = 0) {
  requireTools([args[0]], "verify-ranges");
  const child = Bun.spawn(args, { cwd, stdout: "pipe", stderr: "inherit",
    env: { ...process.env, CARGO_NET_OFFLINE: "true", RUSTUP_AUTO_INSTALL: "0" } });
  const output = await new Response(child.stdout).text();
  const code = await child.exited;
  if (child.signalCode) throw new Error(`${args[0]} terminated by ${child.signalCode}`);
  if (expected !== code) {
    console.error(output.trimEnd());
    if (expected === 1 && code === 0) throw new Error("Upper-bound mutation survived");
    throw new Error(`${args.join(" ")} exited ${code}, expected ${expected}`);
  }
  return output;
}

async function prove() {
  requireTools(["lean", "lake"], "verify-ranges");
  await check(["lake", "build"], lean);
  const report = await check(["lake", "env", "lean", "Audit.lean"], lean);
  console.log(report.trimEnd());
  audit(report);
}

export function checkTrace(output: string) {
  if (!output.includes("Invariant 0 (NarrowingMatchesMembership) violated!") ||
      !output.includes("Counterexample trace (1 states)") ||
      !/lo\s+= -2\s+hi\s+= -2\s+x\s+= -1\s+accepted = true\b/.test(output)) {
    throw new Error("Expected NarrowingMatchesMembership: [-2,-2] accepted -1");
  }
}

async function model(name: "IntegerRanges" | "NumericWidthSemantics", broken = false) {
  const states = name === "IntegerRanges" ? 70 : 2;
  const cfg = `specs/tla/${broken ? "broken/" : ""}${name}.cfg`;
  // A checker can finish successfully with an omitted or duplicated invariant.
  const invariants = name === "IntegerRanges"
    ? ["NarrowingMatchesMembership", "ContainmentMatchesInclusion", "WideningPreservesMembers"]
    : ["SafetyInvariant"];
  const expected = ["INIT Init", "NEXT Next", ...invariants.map(i => "INVARIANT " + i)];
  if (name === "IntegerRanges") expected.unshift("CONSTANT CheckUpper = " + (broken ? "FALSE" : "TRUE"));
  const actual = (await Bun.file(cfg).text()).split("\n").map(line => line.trim()).filter(Boolean);
  if (actual.join("\n") !== expected.join("\n")) throw new Error(`Invalid configuration: ${cfg}`);
  const output = await check(["tla", `specs/tla/${name}.tla`, "--config", cfg, "--allow-deadlock"],
    root, broken ? 1 : 0);
  console.log(output.trimEnd());
  if (broken) return checkTrace(output);
  if (!output.includes("Model checking complete. No errors found.") ||
      !output.includes(`Reachable states: ${states}\n`) ||
      !output.includes(`Invariants: ${invariants.length}\n`)) {
    throw new Error(`Incomplete model check: ${cfg}`);
  }
}

export function witnesses(output: string, names: string[]) {
  const passed = new Set(Array.from(output.matchAll(/^test (\S+) \.\.\. ok$/gm), m => m[1]));
  const missing = names.filter(name => !passed.has(name));
  if (missing.length) throw new Error("Missing Rust witnesses: " + missing.join(", "));
  console.log(names.join("\n"));
}

async function rust(args: string[], names: string[]) {
  const output = await check(["cargo", `+${toolchain}`, "test", "--locked", ...args]);
  witnesses(output, names);
}

if (import.meta.main) await main(async () => {
  const checks: [string, () => Promise<void>][] = [
    ["Lean proofs and axiom audit", prove],
    ["IntegerRanges", () => model("IntegerRanges")],
    ["IntegerRanges negative control", () => model("IntegerRanges", true)],
    ["NumericWidthSemantics", () => model("NumericWidthSemantics")],
    ["Rust ranges", () => rust(["-p", "hiko-types", "-p", "hiko-compile", "-p", "hiko-vm", "range"], [
      "infer::tests::ranges::signed_literals_and_constructor_errors_point_to_the_leaf",
      "infer::tests::ranges::widening_is_directional_and_only_at_known_scalar_sites",
      "infer::tests::ranges::structural_equality_survives_exact_unification",
      "infer::tests::ranges::checked_case_narrows_one_binder_and_preserves_input",
      "infer::tests::ranges::operators_use_int_without_narrowing_the_result",
      "compiler::tests::range_literals_exclude_folded_arithmetic_in_entry_and_imports",
      "compiler::tests::compile_range_pattern_checks_both_bounds_on_one_scrutinee",
      "range_case_evaluates_once_and_preserves_values",
    ])],
    ["Rust domains", () => rust(["-p", "hiko-vm", "natural_positive"], [
      "natural_positive_arithmetic_and_fiber_transfer", "natural_positive_arithmetic_stops_on_overflow",
      "natural_positive_sync_and_async_declarations_cannot_be_configured",
      "natural_positive_overrides_cannot_publish_invalid_results",
      "shape_check::tests::natural_positive_shapes_check_both_representations",
      "builtins::integer_domain::tests::natural_positive_raw_arguments_require_in_range_ints",
    ])],
    ["Rust register parity", () => rust(["-p", "hiko-vm", "--features", "register-vm", "--lib",
      "checked_ranges_translate_and_agree"], ["vm::register::tests::checked_ranges_translate_and_agree"])],
  ];
  const failures = [];
  for (const [name, run] of checks) {
    try {
      await run();
      console.log(`PASS ${name}`);
    } catch (error) {
      failures.push(`${name}: ${error}`);
    }
  }
  if (failures.length) throw new Error(failures.join("\n"));
});
