import { createHash } from "node:crypto";
import { root } from "../common";

export const hash = (data: string) => createHash("sha256").update(data).digest("hex");
const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const limit = 64 * 1024 * 1024;

// Read Git objects, never check out either tree or invoke a diff driver.
export async function git(args: string[], cwd = root, input = "") {
  const child = Bun.spawn(["git", "--no-replace-objects", "-c", "core.attributesFile=/dev/null", ...args], {
    cwd, stdin: input ? Buffer.from(input) : "ignore", stdout: "pipe", stderr: "pipe",
    env: { ...process.env, GIT_NO_LAZY_FETCH: "1", GIT_TERMINAL_PROMPT: "0", GIT_OPTIONAL_LOCKS: "0" },
  });
  const timer = setTimeout(() => child.kill(9), 30_000);
  async function read(stream: ReadableStream<Uint8Array>) {
    const chunks: Uint8Array[] = [];
    let size = 0;
    for await (const chunk of stream) {
      size += chunk.length;
      if (size > limit) throw Error(`git ${args[0]} exceeded 64 MiB; narrow the comparison`);
      chunks.push(chunk);
    }
    return Buffer.concat(chunks);
  }
  try {
    const [out, err, code] = await Promise.all([read(child.stdout), read(child.stderr), child.exited]);
    if (code) throw Error(`git ${args[0]} failed: ${err.toString().trim() || "check timeout and local objects"}`);
    return out;
  } finally {
    clearTimeout(timer);
    if (child.exitCode === null) child.kill(9);
  }
}

export async function commit(ref: string, cwd: string) {
  return (await git(["rev-parse", "--verify", "--end-of-options", `${ref}^{commit}`], cwd)).toString().trim();
}

export type Entry = { oid: string; mode: string; generated: boolean };
export type Snapshot = { rev: string; files: Map<string, Entry>; sources: Map<string, string>; omissions: string[] };

export async function snapshot(rev: string, cwd: string): Promise<Snapshot> {
  const files = new Map<string, Entry>();
  for (const record of utf8.decode(await git(["ls-tree", "-rz", rev], cwd)).split("\0")) {
    if (!record) continue;
    const tab = record.indexOf("\t");
    const [mode, , oid] = record.slice(0, tab).split(" ");
    files.set(record.slice(tab + 1), { oid, mode, generated: false });
  }
  const paths = [...files.keys()];
  if (paths.length) {
    const attrs = await git(["check-attr", `--source=${rev}`, "--stdin", "-z", "linguist-generated"], cwd, paths.join("\0") + "\0");
    const values = utf8.decode(attrs).split("\0");
    if (values.length !== 3 * paths.length + 1) throw Error("Incomplete attributes; check Git version");
    for (let i = 0; i < paths.length; i++) {
      files.get(values[3 * i])!.generated = ["true", "set"].includes(values[3 * i + 2]);
    }
  }
  const tree = { rev, files, sources: new Map<string, string>(), omissions: [] as string[] };
  await load(tree, paths.filter(p => /(?:\.rs|(?:^|\/)Cargo\.toml)$/.test(p) && !files.get(p)!.generated), cwd);
  return tree;
}

export async function load(tree: Snapshot, paths: string[], cwd: string) {
  const wanted = paths.filter(path => tree.files.get(path)?.mode.startsWith("100") && !tree.sources.has(path));
  if (!wanted.length) return;
  const ids = wanted.map(p => tree.files.get(p)!.oid);
  const data = await git(["cat-file", "--batch"], cwd, ids.join("\n") + "\n");
  let offset = 0;
  for (const [i, path] of wanted.entries()) {
    const end = data.indexOf(10, offset);
    const [id, type, size] = data.toString("ascii", offset, end).split(" ");
    offset = end + 1;
    if (id !== ids[i] || type !== "blob" || data[offset + Number(size)] !== 10) throw Error(`Incomplete blob: ${path}`);
    const bytes = data.subarray(offset, offset + Number(size));
    offset += Number(size) + 1;
    try {
      if (bytes.includes(0)) throw Error("binary");
      tree.sources.set(path, utf8.decode(bytes));
    } catch { tree.omissions.push(`${path}: binary or invalid UTF-8; inspect blob ${id}`); }
  }
}

// Numstat -z supplies paths verbatim in patch order, even with embedded tabs/newlines.
export async function changes(base: Snapshot, head: Snapshot, cwd: string) {
  const bytes = await git(["diff", "--no-color", "--no-ext-diff", "--no-textconv", "--no-renames",
    "--no-relative", "--ignore-submodules=none", "--numstat", "-z", "-U3", base.rev, head.rev, "--"], cwd);
  const split = bytes.indexOf("\0\0");
  if (bytes.length && split < 0) throw Error("Missing Git patch; check diff settings");
  const stats = bytes.length ? utf8.decode(bytes.subarray(0, split)).split("\0") : [];
  const patches = bytes.toString("utf8", split + 2).split(/^diff --git /m).filter(Boolean);
  let cursor = 0;
  const files = stats.map(stat => {
    const [added, deleted, ...rest] = stat.split("\t");
    const path = rest.join("\t"), before = base.files.get(path), after = head.files.get(path);
    const kind = !before ? "added" : !after ? "deleted" : "modified";
    const generated = (after ?? before)!.generated;
    // A type change (e.g. file to symlink) has one stat but two patches.
    const count = before && after && before.mode.slice(0, 3) !== after.mode.slice(0, 3) ? 2 : 1;
    const patch = patches.slice(cursor, cursor + count).join("");
    cursor += count;
    const parts = patch.split(/^@@ /m).slice(1);
    const units = (parts.length ? parts : [patch]).map(part => {
      const header = parts.length ? part.split("\n", 1)[0] : null;
      const id = hash(JSON.stringify([base.rev, head.rev, path, part]));
      return { id, header, owner: generated ? "verify-generated" : path, status: "unreviewed" };
    });
    return { path, kind, before, after, added, deleted, units };
  });
  if (cursor !== patches.length) throw Error("Patch inventory mismatch; inspect git diff --no-renames");
  const attributes = [...base.files].flatMap(([path, old]) => {
    const next = head.files.get(path);
    return next && next.generated !== old.generated ? [{ path, before: old.generated, after: next.generated }] : [];
  });
  return { files, attributes };
}
