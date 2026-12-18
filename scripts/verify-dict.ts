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
  const reports = audit.trim().split("\n");
  const audited = new Set<string>();
  for (const line of reports) {
    const match = /^'Dict\.(\w+)' depends on axioms: \[(.*)\]$/.exec(line);
    if (!match || match[2].split(", ").some(name => !allowed.has(name))) {
      throw new Error("Unexpected Lean axiom report: " + line);
    }
    audited.add(match[1]);
  }
  if (audited.size !== 18) throw new Error("Expected 18 distinct Lean axiom reports");

  // cargo kani can exit successfully with no harnesses. Require the complete suite.
  const result = await check(root, "cargo", "kani", "-p", "hiko-dict", "--output-format", "terse");
  if (!result.includes("Complete - 6 successfully verified harnesses, 0 failures, 6 total.")) {
    throw new Error("Expected all six hiko-dict harnesses to pass");
  }
});
