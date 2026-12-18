import { constants } from "node:fs";
import { lstat, mkdir, open, rename, rm, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { hash, type Snapshot } from "./git";

// Fixed slots cap storage. Collisions evict, never select another entry. This
// cache contains identifiers and review notes, not source or review verdicts.
const maxBytes = 512 * 1024;
export async function cache(directory = join(homedir(), ".hiko-review-map")) {
  await mkdir(directory, { mode: 0o700, recursive: true });
  const stat = await lstat(directory);
  if (!stat.isDirectory() || stat.uid !== process.getuid?.() || stat.mode & 0o077) {
    throw Error(`Use a private cache directory owned by you: ${directory}`);
  }
  const files = ["../review-map.ts", "git.ts", "index.ts", "packet.ts", "patterns.ts", "semantic.ts", "cache.ts", "bun.lock"];
  const version = hash(JSON.stringify([Bun.version, ...await Promise.all(files.map(file => Bun.file(join(import.meta.dir, file)).text()))]));
  const slot = (key: string) => join(directory, key.slice(0, 3));
  const stats = { hits: 0, misses: 0 };
  async function get<T>(key: string): Promise<T | undefined> {
    try {
      const file = await open(slot(key), constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
      try {
        const info = await file.stat();
        if (!info.isFile() || info.size > maxBytes) return;
        const record = JSON.parse(await file.readFile("utf8"));
        if (record.key === key && record.check === hash(record.body)) return JSON.parse(record.body);
      } finally { await file.close(); }
    } catch { /* Missing, stale or corrupt entries are misses. */ }
  }
  async function put(key: string, value: unknown) {
    const body = JSON.stringify(value);
    const bytes = JSON.stringify({ key, body, check: hash(body) });
    if (Buffer.byteLength(bytes) > maxBytes) return;
    const temp = join(directory, crypto.randomUUID());
    try {
      await writeFile(temp, bytes, { flag: "wx", mode: 0o600 });
      await rename(temp, slot(key));
    } finally { await rm(temp, { force: true }); }
  }
  return { version, stats, get, put };
}
export type Cache = Awaited<ReturnType<typeof cache>>;

// Syntax edges are incomplete. Reuse parsing per blob, rebuild relationships
// every time and conservatively invalidate review notes on ANY tree change.
export async function leads(store: Cache, trees: Snapshot[], options: object, finding?: string) {
  const key = hash(JSON.stringify([store.version, options, trees.map(tree => [...tree.files])]));
  const previous = await store.get<string[]>(key);
  const notes = previous ?? [];
  if (finding) {
    if (Buffer.byteLength(finding) > 2048) throw Error("Limit each --finding to 2048 bytes");
    if (!notes.includes(finding)) notes.push(finding);
    if (notes.length > 32) throw Error("Limit reached: 32 findings per packet");
    await store.put(key, notes);
  }
  return { ...store.stats, reusedNotes: !!previous, leadsOnly: notes };
}
