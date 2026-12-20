import { afterAll, beforeEach, expect, test } from "bun:test";
import { copyFileSync, mkdirSync, mkdtempSync, symlinkSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

// Only the tests need Bun, b3sum and xmllint. Reproduce the offline setup
// without writing to the caller's cache or running a registry.
const dir = import.meta.dir;
const root = resolve(dir, "../..");
const cli = resolve(process.env.CARGO_TARGET_DIR ?? join(root, "target"), "release/hiko-cli");
const cwd = mkdtempSync(join(tmpdir(), "s1-"));
afterAll(() => rmSync(cwd, { recursive: true, force: true }));
const input = (key: string) => join(cwd, "results", key + ".json");
const policy = readFileSync(join(dir, "replay.policy.toml"), "utf8");
const fixture = (key: string) => JSON.parse(readFileSync(join(dir, "fixtures", key + ".json"), "utf8"));
const keys = ["expected", "A-time", "B-time", "A-counters", "B-counters"];
const max = Number.MAX_SAFE_INTEGER;
const limit = 1024 * 1024;
mkdirSync(join(cwd, "results"));
mkdirSync(join(cwd, ".hiko-cache"));
for (const name of ["hiko.toml", "hiko.lock.toml"]) copyFileSync(join(root, name), join(cwd, name));
for (const name of ["report.hml", "report.toml"]) copyFileSync(join(dir, name), join(cwd, name));
function digest(input: Buffer) {
  const p = Bun.spawnSync(["b3sum", "--no-names"], { stdin: input });
  expect(p.exitCode).toBe(0);
  return p.stdout.toString().trim();
}
for (const name of ["Filesystem", "Int", "Json", "JsonReader", "List", "Option", "Ordering", "Result", "Stdio", "String", "System"]) {
  const path = "Std-v0.1.0/modules/" + name + ".hml";
  const url = digest(Buffer.from("http://127.0.0.1:8000/" + path));
  const source = readFileSync(join(root, "libraries", path));
  writeFileSync(join(cwd, ".hiko-cache", url + "-" + digest(source) + ".hml"), source);
}
function setPolicy(text: string) { writeFileSync(join(cwd, "replay.policy.toml"), text); }
function save(key: string, value: unknown) { writeFileSync(input(key), JSON.stringify(value)); }
beforeEach(() => {
  setPolicy(policy);
  for (const key of keys) save(key, fixture("full/" + key));
});
const command = [cli, "run", "--config", "report.toml", "--policy", "replay", "report.hml"];
function run(format = "json") {
  writeFileSync(join(cwd, "results/format"), format);
  const p = Bun.spawnSync(command, { cwd, timeout: 120_000 });
  return { status: p.exitCode, out: p.stdout.toString(), err: p.stderr.toString() };
}
function report(format = "json") {
  const { status, out, err } = run(format);
  expect(status, err).toBe(0);
  expect(out.endsWith("\n")).toBe(true);
  expect(out).not.toContain("\r");
  return out;
}
function reject(format = "json") {
  const { status, out, err } = run(format);
  expect(status).toBeGreaterThan(0);
  expect(out).toBe("");
  expect(err).toMatch(/S1 replay:|error/);
  expect(err.length).toBeLessThan(2048);
  return err;
}
function xml(svg: string, xpath: string) {
  const p = Bun.spawnSync(["xmllint", "--nonet", "--xpath", xpath, "-"], { stdin: Buffer.from(svg) });
  expect(p.exitCode, p.stderr.toString()).toBe(0);
  return p.stdout.toString().trimEnd();
}
function twice(format: string) {
  const out = report(format);
  expect(report(format)).toBe(out);
  return out;
}

test("four S1 goldens, reordered fields, escaped names and -0", () => {
  const json = twice("json");
  expect(JSON.parse(json)).toMatchObject({ schema: "hiko.comparison", version: 1, descriptive_only: true, rows: [{
    size: 10, median2: { A: "240", B: "192", delta: "-48", ratio: ["4", "5"] },
    p95: { A: "130", B: "104", delta: "-26", ratio: ["4", "5"] },
    allocations: { A: "1", B: "1", delta: "0", ratio: ["1", "1"] },
  }] });
  for (const key of keys) {
    const reversed = JSON.stringify(fixture("full/" + key), (_, v) => v && typeof v === "object" && !Array.isArray(v)
      ? Object.fromEntries(Object.entries(v).reverse()) : v);
    writeFileSync(input(key), reversed.replace('"seed":0', '"s\\u0065ed":-0'));
  }
  expect(report()).toBe(json);
  expect(twice("md")).toContain("| 10 | Median ns/batch | 120 | 96 | -24 | 4/5 |");
  expect(xml(twice("svg"), "count(//*[local-name()='circle' and @cx='430'])")).toBe("6");
});

test("hostile label is data in JSON, rendered GFM and standalone XML", () => {
  const label = "</text><script>&\"'|`[click](https://bad)\\*";
  save("expected", { ...fixture("full/expected"), label });
  expect(JSON.parse(report()).label).toBe(label);
  const html = Bun.markdown.html(report("md"));
  expect(html).toContain("&lt;/text&gt;&lt;script&gt;");
  expect(html).not.toMatch(/<script|<a |<code/);
  expect(html.match(/<td/g)?.length).toBe(18);
  const svg = report("svg");
  expect(xml(svg, "string(//*[local-name()='text'][1])")).toBe(label);
  expect(xml(svg, "count(//*[not(local-name()='svg' or local-name()='text' or local-name()='circle' or local-name()='path')])")).toBe("0");
});

test("matching the manifest cannot excuse contradictory build identities", () => {
  const plan = fixture("full/expected");
  for (const side of ["A", "B"]) {
    const key = side + "-counters";
    const doc = fixture("full/" + key);
    doc.build.features_hash = plan.time_features_hash;
    save(key, doc);
  }
  save("expected", { ...plan, counter_features_hash: plan.time_features_hash });
  reject();
  for (const side of ["A", "B"]) save(side + "-counters", fixture("full/" + side + "-counters"));
  const doc = fixture("full/A-counters");
  doc.build.binary_hash = plan.A.counters.binary_hash = plan.A.time.binary_hash;
  save("expected", plan);
  save("A-counters", doc);
  reject();
});

test("explicit time-only, not missing evidence", () => {
  const plan = fixture("full/expected");
  plan.counter_features_hash = plan.A.counters = plan.B.counters = null;
  for (const key of ["A-counters", "B-counters"]) rmSync(input(key));
  reject();
  save("expected", plan);
  expect(JSON.parse(report()).rows[0].allocations).toBeNull();
  expect(report("md")).toContain("GC objects/batch | n/a");
  expect(report("svg")).toContain("GC objects/batch: n/a");
});

// Independent bigint oracle, no doubled arithmetic in JS Number.
function oracle(xs: number[]) {
  const sorted = xs.map(BigInt).sort((a,b) => a < b ? -1 : a > b ? 1 : 0);
  const middle = Math.floor(xs.length / 2);
  return [sorted[middle] + sorted[xs.length % 2 ? middle : middle - 1], sorted[Math.ceil(xs.length * 0.95) - 1]];
}
function samples(a: number[], b: number[]) {
  for (const key of ["expected", "A-time", "B-time"]) {
    const doc = fixture("full/" + key);
    doc.protocol.repeats = a.length;
    if (doc.rows) Object.assign(doc.rows[0], { elapsed: key === "A-time" ? a : b, observed: Array(a.length).fill(10) });
    save(key, doc);
  }
  const row = JSON.parse(report()).rows[0];
  for (const [i, metric] of [row.median2, row.p95].entries()) {
    const x = oracle(a)[i], y = oracle(b)[i];
    expect([metric.A, metric.B, metric.delta]).toEqual([x,y,y-x].map(String));
    expect(BigInt(metric.ratio[0])*x).toBe(BigInt(metric.ratio[1])*y);
  }
}
test("ranks, ties, extrema and signed half", () => {
  for (const n of [1,19,20,21,101]) {
    samples(Array.from({ length:n }, (_,i) => n-i), Array.from({ length:n }, (_,i) => max-i));
  }
  samples([max,max], [1,1]);
  samples([10,11], [10,10]);
  expect(report("md")).toContain("10.5 | 10 | -0.5 | 20/21");
});
test("zero is observed and ratios from zero are unavailable", () => {
  for (const key of ["A-counters", "B-counters"]) {
    const doc = fixture("full/" + key);
    doc.rows[0].counters.allocations = 0;
    save(key, doc);
  }
  expect(JSON.parse(report()).rows[0].allocations).toEqual({ A:"0", B:"0", delta:"0", ratio:null });
  expect(xml(report("svg"), "count(//*[local-name()='circle' and @cy='592'])")).toBe("2");
});
const invalid: [string, string, (doc: any) => void][] = [
  ["debug profile", "B-time", d => d.build.profile = "debug"],
  ["incomplete", "B-time", d => d.complete = false],
  ["short sample", "A-time", d => d.rows[0].elapsed.pop()],
  ["wrong last observation", "A-time", d => d.rows[0] = fixture("wrong")],
  ["missing seed", "B-time", d => delete d.workload.seed],
  ["unknown field", "A-time", d => d.workload.extra = 0],
  ["zero elapsed", "A-time", d => d.rows[0].elapsed[0] = 0],
  ["unit", "B-time", d => d.units.elapsed = "ms/batch"],
  ["unexpected counters", "A-time", d => d.rows[0].counters = 0],
  ["wrong warmup", "B-time", d => d.rows[0].warmup_observed[1] = 11],
  ["wrong preflight", "B-counters", d => d.rows[0].preflight = 11],
  ["invented oracle", "A-time", d => d.rows[0].expected = 0],
  ["missing zero", "B-counters", d => delete d.rows[0].counters.host],
  ["missing row", "B-counters", d => d.rows.pop()],
  ["extra row", "A-time", d => d.rows.push(d.rows[0])],
  ["peak order", "B-counters", d => d.rows[0].counters.entry_bytes = 88],
  ["non-null pair", "B-counters", d => d.pair = 1],
  ["counter timing", "B-counters", d => d.rows[0].elapsed = [5]],
  ["unsafe integer", "B-counters", d => d.rows[0].counters.vm = max + 1],
  ["negative", "B-counters", d => d.rows[0].counters.vm = -1],
  ["foreign host", "A-counters", d => d.host_id = "host2"],
  ["changed feature set", "B-time", d => d.build.features_hash = d.runner_hash],
  ["revision", "B-time", d => d.build.revision = "a".repeat(40)],
  ["stale nonce", "B-time", d => d.nonce = "stale"],
  ["reused nonce", "expected", d => d.B.time.nonce = d.A.time.nonce],
  ["wrong policy", "A-time", d => d.policy.hash = d.plan_hash],
  ["workload", "B-time", d => d.workload.domain = "String"],
  ["unknown version", "expected", d => d.version = 2],
  ["missing plan slot", "expected", d => delete d.B.counters],
  ["bad hash", "expected", d => d.plan_hash = "blake3:" + "A".repeat(64)],
  ["label control", "expected", d => d.label = "a\nb"],
  ["non-ASCII", "expected", d => d.label = "é"],
  ["long label", "expected", d => d.label = "x".repeat(81)],
  ["empty sizes", "expected", d => d.workload.sizes = []],
  ["duplicate size", "expected", d => d.workload.sizes = [10,10]],
  ["decreasing", "expected", d => d.workload.sizes = [10,1]],
  ["33 sizes", "expected", d => d.workload.sizes = Array.from({length:33}, (_,i) => i)],
  ["102 repeats", "expected", d => d.protocol.repeats = 102],
  ["11 warmups", "expected", d => d.protocol.warmups = 11],
  ["iterations", "expected", d => d.protocol.iterations = 2],
];
for (const [why,key,mutate] of invalid) test("reject " + why, () => {
  const doc = fixture("full/" + key);
  mutate(doc);
  save(key, doc);
  reject();
});
test("lexical and transport failures in the last slot", () => {
  const path = input("B-counters");
  const s = readFileSync(path, "utf8");
  for (const bad of [s.slice(0,-1), s + " {}", s.replace('{', '{"version":1,'),
    s.replace('"profile"', '"pro\\u0066ile":"release","profile"'),
    s.replace('"host":0', '"host":1.0'), s.replace('"host":0', '"host":0e0'),
    Buffer.concat([Buffer.from(s), Buffer.from([255])]), s.padEnd(limit + 1)]) {
    writeFileSync(path,bad);
    reject("svg");
  }
  rmSync(path);
  expect(reject("md")).toContain("B-counters.json");
});
test("selector, manifest and denied capabilities", () => {
  reject("anything");
  const path = input("expected");
  const s = readFileSync(path, "utf8");
  writeFileSync(path, s.replace('{','{"version":1,'));
  expect(reject()).toContain("duplicate");
  writeFileSync(path, s.padEnd(limit + 1));
  reject();
  writeFileSync(path, s);
  for (const grant of ["json_reader", "filesystem.read_text", "json.to_string", "stdio.println"]) {
    const setting = grant === "json_reader" ? "json_reader=true" : "[capabilities." + grant + "]\nenabled=true";
    expect(policy).toContain(setting);
    setPolicy(policy.replace(setting,setting.replace("true","false")));
    reject();
  }
});
test("broken output pipe is not a successful report", () => {
  writeFileSync(join(cwd, "results/format"), "json");
  const p = Bun.spawnSync(["bash", "-o", "pipefail", "-c", '"$@" | :', "test", ...command], { cwd, timeout: 120_000 });
  expect(p.exitCode).toBe(2);
  expect(p.stderr.toString()).toContain("stdout write failed");
});
test("a slot cannot target a file outside the read root", () => {
  const path = input("A-time");
  copyFileSync(path, join(cwd, "outside"));
  rmSync(path);
  symlinkSync("../outside", path);
  try { reject(); } finally { rmSync(path); }
});
test("output larger than remaining I/O budget fails closed", () => {
  const bytes = keys.reduce((n,k) => n + readFileSync(input(k)).length, 4);
  setPolicy(policy.replace("max_io_bytes=16777216", "max_io_bytes=" + (bytes + 32)));
  expect(reject()).toMatch(/budget|limit/i);
});

function expand(n: number) {
  const sizes = Array.from({length:n}, (_,i) => i === n-1 ? max : i);
  for (const key of keys) {
    const doc = fixture("full/" + key);
    doc.workload.sizes = sizes;
    doc.build.vm = "register-enabled";
    if (key === "expected") doc.label = "~".repeat(80);
    const timing = doc.mode !== "counters";
    if (timing) Object.assign(doc.protocol, {repeats:101,warmups:10});
    if (doc.rows) doc.rows = sizes.map(size => ({ size, expected:size, preflight:size,
      warmup_observed:Array(doc.protocol.warmups).fill(size), observed:Array(doc.protocol.repeats).fill(size),
      elapsed: timing ? Array.from({length:101}, (_,i) => max - (doc.side === "A" ? i : 100-i)) : null,
      counters: timing ? null : {...doc.rows[0].counters, allocations:size},
    }));
    writeFileSync(input(key), JSON.stringify(doc).padEnd(limit));
  }
}
for (const n of [8,16,32]) test("full replay at " + n + " sizes", () => {
  expand(n);
  const start = performance.now();
  const json = twice("json"), md = twice("md"), svg = twice("svg");
  console.log({ sizes:n, sixRunsMs:Math.round(performance.now()-start), bytes:[json,md,svg].map(s => Buffer.byteLength(s)) });
  const rows = JSON.parse(json).rows;
  expect(rows.length).toBe(n);
  expect(rows.at(-1).median2.A).toBe(String(2n*(BigInt(max)-50n)));
  expect(rows.at(-1).allocations.B).toBe(String(max));
  expect(rows[0].p95.B).toBe(String(max-5));
  expect(Bun.markdown.html(md).match(/<td/g)?.length).toBe(n*18);
  expect(xml(svg, "count(//*[local-name()='circle'])")).toBe(String(6*n));
}, 730_000);
