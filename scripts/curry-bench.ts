// Usage: bun scripts/curry-bench.ts
// Per-call cost of curried versus tupled calls (docs/measurements/2026-12-curried-calls.md).
// RUNS defaults to 10; HIKO_BIN skips the release build. Requires hyperfine.
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { command, hikoBinary, main, metadata, requireTools, run, runs } from "./common.ts";

const CALLS = 10_000_000;
const BODY = "case o of Option.None => d | Option.Some x => x";

// Each variant runs the same body CALLS times; only the call shape differs.
const VARIANTS: [name: string, shape: string, defs: string, call: string][] = [
  ["base", "no call (body inlined)", "", "case Option.Some i of Option.None => 0 | Option.Some x => x"],
  ["one", "g x: one argument", `fun g o = let val d = 0 in ${BODY} end`, "g (Option.Some i)"],
  ["part", "h x, h = g 0 built once", `fun g d o = ${BODY}\nval h = g 0`, "h (Option.Some i)"],
  ["tup2", "g (d, x): tupled", `fun g (d, o) = ${BODY}`, "g (0, Option.Some i)"],
  ["cur2", "g d x: curried", `fun g d o = ${BODY}`, "g 0 (Option.Some i)"],
  ["tup3", "g (a, d, x): tupled", `fun g (a, d, o) = ${BODY}`, "g (0, 0, Option.Some i)"],
  ["cur3", "g a d x: curried", `fun g a d o = ${BODY}`, "g 0 0 (Option.Some i)"],
];

function program(defs: string, call: string) {
  return `import Std.Option
import Std.Int
import Std.Stdio
${defs}
fun loop (i, acc) = if i = 0 then acc else loop (i - 1, acc + (${call}))
val _ = Stdio.println (Int.to_string (loop (${CALLS}, 0)))
`;
}

export async function curryBench() {
  requireTools(["hyperfine"], "curry-bench.ts");
  const binary = await hikoBinary();
  // Inside the project, so named imports find hiko.toml.
  const dir = "target/curry-bench";
  await mkdir(dir, { recursive: true });
  for (const [name, , defs, call] of VARIANTS) await writeFile(join(dir, `${name}.hml`), program(defs, call));

  const results = join(dir, "results.json");
  await run(["hyperfine", "-N", "--warmup", "1", "--runs", String(runs()), "--export-json", results,
    ...VARIANTS.map(([name]) => command([binary, "run", "--config", "hiko.toml", "--policy", "benchmark",
      join(dir, `${name}.hml`)]))], 2);

  const medians = (JSON.parse(await readFile(results, "utf8")).results as { median: number }[])
    .map((result) => result.median);
  const perCall = (i: number) => ((medians[i] - medians[0]) / CALLS) * 1e9;
  console.log(`${await metadata()}- binary: ${binary}\n- calls per variant: ${CALLS}\n`);
  console.log("| Variant | Call shape | Median (s) | ns per call over base |\n|---|---|---|---|");
  VARIANTS.forEach(([name, shape], i) =>
    console.log(`| ${name} | ${shape} | ${medians[i].toFixed(3)} | ${i ? perCall(i).toFixed(0) : "—"} |`));
}

if (import.meta.main) await main(() => curryBench());
