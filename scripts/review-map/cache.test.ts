import { expect, test } from "bun:test";
import { mkdtemp, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { cache, leads } from "./cache";
import { hash, type Snapshot } from "./git";
import { index } from "./index";

function tree(files: Record<string, string>): Snapshot {
  const sources = new Map(Object.entries(files));
  return { rev: "fixture", sources, omissions: [], files: new Map([...sources].map(([path, text]) =>
    [path, { mode: "100644", oid: hash(text), generated: false }])) };
}

test("reuse parsed blobs only; review notes depend on the complete input and lens", async () => {
  const dir = await mkdtemp(join(tmpdir(), "review-cache-"));
  try {
    const store = await cache(dir);
    const files = { "lib.rs": "fn run() { call(); }", "dep.rs": "fn call() {}", "test.rs": "fn check() { run(); }",
      "contract.md": "test", "AGENTS.md": "instructions", ".gitattributes": "# policy" };
    const original = tree(files);
    const options = { lens: "reuse", features: "default" };
    const cold = await index(original, false, store);
    const warm = await index(original, false, store);
    // A fixed-size store may evict on slot collisions.
    expect(store.stats.hits).toBeGreaterThan(0);
    expect(warm.items).toEqual(cold.items);
    await leads(store, [original], options, "check ordering");
    expect((await leads(store, [original], options)).leadsOnly).toEqual(["check ordering"]);
    for (const change of [{ lens: "efficiency" }, { features: "all" }]) {
      expect((await leads(store, [original], { ...options, ...change })).reusedNotes).toBeFalse();
    }
    expect((await leads({ ...store, version: "schema2" }, [original], options)).reusedNotes).toBeFalse();
    const { "dep.rs": dep, ...without } = files;
    const cases = [without, { ...without, "new.rs": dep }, ...Object.entries(files).map(([path, value]) =>
      ({ ...files, [path]: value + " " }))];
    for (const next of cases) {
      const changed = tree(next);
      expect((await leads(store, [changed], options)).reusedNotes).toBeFalse();
      expect((await index(changed, false, store)).items).toEqual((await index(changed)).items);
    }
    for (const key of await readdir(dir)) await Bun.write(join(dir, key), "corrupt");
    expect((await leads(store, [original], options)).leadsOnly).toEqual([]);
    expect((await index(original, false, store)).items).toEqual(cold.items);
  } finally { await rm(dir, { force: true, recursive: true }); }
});
