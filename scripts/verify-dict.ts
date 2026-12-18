// Opt-in: use the installed Lean and Kani toolchains, never a production build step.
import { main, requireTools, root } from "./common.ts";

const dir = root + "/verification/hiko-dict";

async function check(cwd: string, ...args: string[]) {
  const child = Bun.spawn(args, { cwd, stdout: "pipe", stderr: "inherit" });
  const output = await new Response(child.stdout).text();
  console.log(output.trimEnd());
  if (await child.exited !== 0) throw new Error(args.join(" ") + " failed");
  return output;
}

await main(async () => {
  requireTools(["lake", "cargo", "cargo-kani"], "verify-dict");
  await check(dir, "lake", "build");
  const audit = await check(dir, "lake", "env", "lean", "Audit.lean");
  const allowed = new Set(["propext", "Classical.choice", "Quot.sound"]);
  const pending = new Set([
    "balanced", "grows", "pop_ok", "shrinks", "put_mem", "put_order", "insert_spec",
    "remove_spec", "lookup", "distinct_size", "traversal", "update_valid", "lookup_cost",
    "recurrence", "min_nodes", "height_bound", "intermediate_height", "updates",
  ]);
  for (const line of audit.trim().split("\n")) {
    const match = /^'Dict\.(\w+)' depends on axioms: \[(.*)\]$/.exec(line);
    if (!match || !pending.delete(match[1]) || match[2].split(", ").some(name => !allowed.has(name))) {
      throw new Error("Unexpected Lean axiom report: " + line);
    }
  }
  if (pending.size) throw new Error(`Missing Lean reports: ${[...pending].join(", ")}`);

  // cargo kani can exit successfully with no harnesses. Require the complete suite.
  const result = await check(root, "cargo", "kani", "-p", "hiko-dict", "--output-format", "terse");
  const checked = new Set(Array.from(result.matchAll(/^Checking harness verification::(\w+)/gm), m => m[1]));
  for (const name of ["four_rotations", "replacement_and_miss", "successor", "deletion_tie",
    "failed_double_rotation", "checked_metadata"]) {
    if (!checked.has(name)) throw new Error("Missing Kani harness: " + name);
  }
});
