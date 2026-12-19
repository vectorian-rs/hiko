// Usage: bun scripts/test-syntax.ts (see docs/project/dev-standard.md)
import { copyFile, mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { capture, main, root, run, toolchain } from "./common.ts";

const grammar = join(root, "crates/tree-sitter-hiko");
const cli = join(grammar, "node_modules/.bin/tree-sitter");
const install = "bun install --cwd crates/tree-sitter-hiko --frozen-lockfile";
const generated = ["parser.c", "grammar.json", "node-types.json",
  "tree_sitter/alloc.h", "tree_sitter/array.h", "tree_sitter/parser.h"];

async function checkCLI() {
  const lock = Bun.JSONC.parse(await readFile(join(grammar, "bun.lock"), "utf8"));
  const expected = lock.packages["tree-sitter-cli"][0].replace("tree-sitter-cli@", "tree-sitter ");
  if (!Bun.which(cli)) throw new Error("missing tree-sitter CLI; run " + install);
  const version = (await capture([cli, "--version"])).trim();
  if (version !== expected && !version.startsWith(expected + " ")) {
    throw new Error(`expected ${expected}, found ${version}; run ${install}`);
  }
}

async function report(args: string[], cwd: string) {
  const child = Bun.spawn(args, { cwd, stdout: "pipe", stderr: "inherit" });
  const output = await new Response(child.stdout).text();
  process.stdout.write(output);
  const status = await child.exited;
  if (status !== 0) throw new Error(`${args.join(" ")} exited with status ${status}`);
  return output;
}

async function treeSitter(command: "generate" | "test", cwd: string) {
  const output = await report([cli, command], cwd);
  // CLI 0.24.7 exits successfully with no output for a missing or empty corpus.
  if (command === "test" && !output.trim()) throw new Error("no corpus tests ran; check test/corpus");
}

async function checkGenerated() {
  const temp = await mkdtemp(join(tmpdir(), "hiko-syntax-"));
  try {
    for (const file of ["grammar.js", "tree-sitter.json", "package.json"]) {
      await copyFile(join(grammar, file), join(temp, file));
    }
    await treeSitter("generate", temp);
    const stale: string[] = [];
    for (const file of generated) {
      const actual = await readFile(join(temp, "src", file));
      if (!actual.equals(await readFile(join(grammar, "src", file)))) stale.push(file);
    }
    if (stale.length) throw new Error("stale " + stale.join(", ") + "; run npm run generate in crates/tree-sitter-hiko");
  } finally {
    await rm(temp, { recursive: true, force: true });
  }
}

await main(async () => {
  const failures: string[] = [];
  async function check(name: string, action: () => Promise<void>) {
    try {
      await action();
      console.log("PASS " + name);
      return true;
    } catch (error) {
      failures.push(name);
      console.error("FAIL " + name + ":", error instanceof Error ? error.message : error);
      return false;
    }
  }
  if (await check("Tree-sitter CLI", checkCLI)) {
    await check("generated parser", checkGenerated);
    await check("corpus", () => treeSitter("test", grammar));
  }
  await check("Rust syntax and editor", () => run([
    "cargo", "+" + toolchain, "test", "--locked", "--no-fail-fast", "-p", "tree-sitter-hiko", "-p", "hiko-syntax",
  ]));
  await check("tracked sources", async () => {
    const output = await report([
      "cargo", "+" + toolchain, "test", "--locked", "-p", "tree-sitter-hiko",
      "--test", "tracked", "--", "--ignored", "--nocapture",
    ], root);
    if (!output.includes("tracked Hiko: checked=")) throw new Error("no tracked source report");
  });
  if (failures.length) throw new Error("Syntax checks failed: " + failures.join(", "));
});
