// Untimed reproducible VM counters. No clock, load probe, timing or calibration.
import { createHash } from "node:crypto";
import { resolve } from "node:path";

const root = resolve(import.meta.dir, "..");
const args = process.argv.slice(2);
if (args.length && (args.length !== 2 || args[0] !== "--out")) {
  throw new Error("usage: bun scripts/json-reader-evaluation.ts [--out report.json]");
}
const output = resolve(root, args[1] ?? "target/json-reader-evaluation/report.json");
if (await Bun.file(output).exists() || await Bun.file(`${output}.freeze.json`).exists()) throw new Error("refusing to overwrite an existing evaluation report/freeze; choose a fresh --out");
async function run(cmd: string[]) {
  const p = Bun.spawn(cmd, { cwd: root, stdout: "pipe", stderr: "pipe" });
  const [stdout, stderr, code] = await Promise.all([
    new Response(p.stdout).text(), new Response(p.stderr).text(), p.exited,
  ]);
  return { stdout, stderr, code };
}
const sha256 = (data: string) => createHash("sha256").update(data).digest("hex");
async function fileSha256(path: string) {
  const hash = createHash("sha256");
  for await (const chunk of Bun.file(path).stream()) hash.update(chunk);
  return hash.digest("hex");
}
const paths = ["Cargo.lock", "crates/hiko-json/src/core.rs", "crates/hiko-json/src/reader.rs", "crates/hiko-json/src/owned.rs", "crates/hiko-vm/src/vm/json_reader.rs", "crates/hiko-vm/tests/json_reader_evaluation.rs", "tests/fixtures/json-reader/evaluation.json", "scripts/json-reader-evaluation.ts", "docs/measurements/json-reader-evaluation.md"];
const hashes: Record<string, string> = {};
for (const path of paths) hashes[path] = await fileSha256(resolve(root, path));
const fixtures = await Bun.file(resolve(root, "tests/fixtures/json-reader/evaluation.json")).json();
if (fixtures.schema !== 1 || fixtures.cases.length !== 36) throw new Error("unexpected fixture schema/count");
const matrices = [
  ["stack", ["--no-default-features", "--features", "builtin-json,builtin-json-reader"]],
  ["register-enabled", ["--all-features"]],
] as const;
const jobs = matrices.map(([name, features]) => ({ name, build: ["cargo", "+1.99.1", "test", "--locked", "-p", "hiko-vm", ...features, "--test", "json_reader_evaluation", "--no-run", "--message-format=json"] }));
const builds: Record<string, { command: string[]; executable: string | null; sha256: string | null; exitCode: number; probeCommand: string[] }> = {};
const head = await run(["git", "rev-parse", "HEAD"]);
const diff = await run(["git", "diff", "HEAD"]);
const status = await run(["git", "status", "--porcelain"]);
const version = await run(["rustc", "+1.99.1", "-vV"]);
if ([head, diff, status, version].some(r => r.code !== 0)) throw new Error("source/toolchain identification failed");
const freeze = { schema: 1, head: head.stdout.trim(), dirty: status.stdout, trackedDiffSha256: sha256(diff.stdout), sourceSha256: hashes, toolchain: version.stdout.trim(), buildEnvironment: Object.fromEntries(["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"].map(name => [name, process.env[name] ?? null])), jobs, builds, guards: { fuel: 1_000_000_000, host: 1_000_000_000, slice: 1, markerStepBound: 2_000_000, input: 1_048_576, depth: 128, heapGc: "VM defaults; no quota widening" }, expectedRowsPerMatrix: 108, timingAuthorized: false, profile: fixtures.profile };
// Persist the complete protocol/source identity BEFORE invoking a probe.
await Bun.write(`${output}.freeze.json`, JSON.stringify(freeze, null, 2) + "\n");
const results = [];
for (const job of jobs) {
  const build = await run(job.build);
  await Bun.write(`${output}.${job.name}.build.stdout.log`, build.stdout);
  await Bun.write(`${output}.${job.name}.build.stderr.log`, build.stderr);
  const artifacts = build.stdout.split("\n").flatMap(line => {
    try { const item = JSON.parse(line); return item.reason === "compiler-artifact" && item.target?.name === "json_reader_evaluation" && item.executable ? [item.executable as string] : []; }
    catch { return []; }
  });
  const executable = build.code === 0 && artifacts.length === 1 ? artifacts[0] : null;
  const probeCommand = executable ? [executable, "--nocapture", "--test-threads=1"] : [];
  builds[job.name] = { command: job.build, executable, sha256: executable ? await fileSha256(executable) : null, exitCode: build.code, probeCommand };
  // Freeze the actual compiled artifact hash BEFORE executing that artifact.
  await Bun.write(`${output}.freeze.json`, JSON.stringify(freeze, null, 2) + "\n");
  const result = executable ? await run(probeCommand) : { code: build.code || 1, stdout: "", stderr: "build failed or did not produce exactly one evaluation executable" };
  await Bun.write(`${output}.${job.name}.stdout.log`, result.stdout);
  await Bun.write(`${output}.${job.name}.stderr.log`, result.stderr);
  const rows: Record<string, unknown>[] = [];
  const parseFailures: string[] = [];
  for (const line of result.stdout.split("\n")) {
    const start = line.indexOf("JSON_READER_EVALUATION ");
    if (start < 0) continue;
    try { rows.push(JSON.parse(line.slice(start + "JSON_READER_EVALUATION ".length))); }
    catch { parseFailures.push(line); }
  }
  const expected = fixtures.cases.flatMap((c: { name: string; n: number }) => ["text", "adt", "reader"].map(backend => `${c.name}/${c.n}/${backend}`));
  const seen = rows.map(r => `${r.case}/${r.n}/${r.backend}`);
  const missing = expected.filter((key: string) => !seen.includes(key));
  const duplicates = seen.filter((key, index) => seen.indexOf(key) !== index);
  const pass = result.code === 0 && rows.length === 108 && !missing.length && !duplicates.length && !parseFailures.length && rows.every(r => r.validated_result === true && r.timed === false);
  results.push({ name: job.name, code: result.code, pass, missingOrUnrun: missing, duplicates, parseFailures, rows });
  await Bun.write(output, JSON.stringify({ freeze, results, performanceAcceptance: "UNMET: timing/calibration/rollout separately gated", limitations: "Counter deltas are not timings. Heap peaks are lifetime estimates, not phase-local/native allocation peaks or RSS. Native storage control overlaps VM accounting; do not sum." }, null, 2) + "\n");
  console.log(`${job.name}: ${pass ? "PASS" : "FAIL"}, rows=${rows.length}, missing/unrun=${missing.length}`);
}
process.exitCode = results.every(r => r.pass) ? 0 : 1;
