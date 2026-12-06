// Usage: bun scripts/call-paths.ts [--check]
// Renders the call-path table in docs/architecture/call-paths.md from the
// corpus in tests/calls: each <name>.hml with its checked <name>.calls
// (`hiko disasm --calls`) and <name>.allocs (`hiko probe`). The hiko-cli test
// call_paths checks those files against the compiler; --check fails when the
// doc is stale. Needs no build.
import { readdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { ExitError, main, root } from "./common.ts";

export const docPath = join(root, "docs/architecture/call-paths.md");
const corpusDir = join(root, "tests/calls");
const START = "<!-- call-paths:start -->";
const END = "<!-- call-paths:end -->";

const fields = (line: string) =>
  Object.fromEntries(line.split(" ").slice(1).map((field) => field.split("=", 2)));

export async function renderTable() {
  const names = (await readdir(corpusDir)).filter((f) => f.endsWith(".hml")).sort();
  const rows = ["| Pattern | Call sites | Static builds | Allocations per element |", "|---|---|---|---|"];
  for (const file of names) {
    const name = file.slice(0, -".hml".length);
    const source = await readFile(join(corpusDir, file), "utf8");
    const title = /^\(\*\s*(.*?)\s*\*\)/.exec(source)?.[1];
    if (!title) throw new ExitError(`tests/calls/${file} must start with a (* description *) comment`);
    const calls = (await readFile(join(corpusDir, `${name}.calls`), "utf8")).trim().split("\n");
    // Source calls of the pattern: not main, setup or the probe entry, and not
    // the span-less (at=-) forwarding call from a wrapper to its flat entry.
    const steps = calls.filter((l) => l.startsWith("call ")).map(fields)
      .filter((c) => !["<main>", "probe", "setup"].includes(c.fn) && c.at !== "-")
      .map((c) => `\`${c.fn}\` calls ${c.path === "closure" ? "a closure" : `\`${c.target}\` (${c.path})`}` +
        (c.tuple_arg === "yes" ? " with a tuple" : ""));
    const builds = calls.filter((l) => l.startsWith("build ")).map((l) => l.split(" "))
      .filter(([, fn]) => !["fn=<main>", "fn=setup"].includes(fn))
      .map(([, fn, ...ops]) => `\`${fn.slice(3)}\`: ${ops.join(", ")}`);
    const growth = (await readFile(join(corpusDir, `${name}.allocs`), "utf8")).trim().split("\n")
      .filter((l) => l.startsWith("growth ")).at(-1);
    const perElement = growth ? fields(growth)["allocs/elem"] : undefined;
    if (perElement === undefined) throw new ExitError(`tests/calls/${name}.allocs has no growth line`);
    rows.push(`| [${title}](../../tests/calls/${file}) | ${steps.join("<br>") || "none"} | ` +
      `${builds.join("<br>") || "none"} | ${perElement} |`);
  }
  return rows.join("\n") + "\n";
}

export async function renderDoc(doc: string) {
  const start = doc.indexOf(START);
  const end = doc.indexOf(END);
  if (start < 0 || end < start) throw new ExitError(`${docPath} needs ${START} and ${END} markers`);
  return `${doc.slice(0, start + START.length)}\n${await renderTable()}${doc.slice(end)}`;
}

if (import.meta.main) await main(async () => {
  const doc = await readFile(docPath, "utf8");
  const rendered = await renderDoc(doc);
  if (process.argv.includes("--check")) {
    if (rendered !== doc) throw new ExitError("docs/architecture/call-paths.md is stale; run bun scripts/call-paths.ts");
    return;
  }
  await writeFile(docPath, rendered);
});
