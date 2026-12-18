import { expect, test } from "bun:test";
import { chmod, mkdtemp, rm, symlink } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { changes, commit, git, snapshot } from "./git";
import { index, moves } from "./index";

test("two immutable trees: syntax edges, ambiguous copies, policy, opaque paths and file-only changes", async () => {
  const cwd = await mkdtemp(join(tmpdir(), "review map-"));
  const write = (path: string, value: string) => Bun.write(join(cwd, path), value);
  async function save() {
    await git(["add", "-A"], cwd);
    await git(["-c", "user.name=test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"], cwd);
    return index(await snapshot(await commit("HEAD", cwd), cwd));
  }
  try {
    await git(["init", "-q"], cwd);
    await write("Cargo.toml", '[package]\nname="demo"\n[dependencies]\nother="1"');
    const path = "old name\tand\nnewline.rs";
    await write(path, "pub fn moved() { helper() }\nfn copied() {}\nfn same() {}\n");
    await write("src/lib.rs", "mod inner; enum E { A } fn helper() {} fn caller() { helper() }\n");
    await write("unchanged.c", "opaque");
    await write("mode", "same");
    const base = await save();
    await rm(join(cwd, path));
    await write("new name.rs", "fn moved() { helper() }\nfn copied() {}\nfn same() {}\n");
    await write("src/inner.rs", "fn copied() {} fn broken( ");
    await write(".gitattributes", "*.c linguist-generated=true\n");
    await write("generated.c", "generated\n");
    await write("opaque", "x\0y");
    await symlink("src/lib.rs", join(cwd, "link.rs"));
    await chmod(join(cwd, "mode"), 0o755);
    const head = await save();
    expect(head.crates[0].dependencies).toEqual(["other"]);
    expect(head.byName.get("A")![0].scope).toBe("E");
    expect(head.byName.get("caller")![0].hints).toContain("helper");
    expect(head.reverse.get("helper")!.map(item => item.name)).toContain("caller");
    expect(head.tree.omissions.join()).toContain("inner.rs");
    expect(head.tree.sources.has("link.rs")).toBeFalse();
    expect(moves(base, head).map(m => [m.to.name, m.identicalItem])).toEqual([["moved", false], ["same", true]]);
    const diff = await changes(base.tree, head.tree, cwd);
    expect(diff.attributes).toEqual([{ path: "unchanged.c", before: false, after: true }]);
    expect(diff.files.find(file => file.path === path)?.kind).toBe("deleted");
    expect(diff.files.find(file => file.path === "generated.c")?.units[0].owner).toBe("verify-generated");
    expect(diff.files.filter(f => !f.units[0].header).map(f => f.path)).toEqual(["mode", "opaque"]);
    expect(diff.files.flatMap(file => file.units)).toHaveLength(8);
    expect(await changes(base.tree, head.tree, cwd)).toEqual(diff);
  } finally { await rm(cwd, { force: true, recursive: true }); }
});
