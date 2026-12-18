import { main, root } from "./common";
import { changes, commit, snapshot } from "./review-map/git";
import { group, index, location, moves, type Index } from "./review-map/index";

function overview(map: Index) {
  const { tree, items, crates } = map;
  return { rev: tree.rev, files: tree.files.size, crates, symbols: items.length,
    functions: items.filter(item => item.body).length, omissions: tree.omissions };
}

await main(async () => {
  const [from, to, ...args] = process.argv.slice(2);
  if (!from || !to || args.some(arg => !["--inventory", "--symbols"].includes(arg))) {
    throw Error("Usage: bun scripts/review-map.ts BASE HEAD [--inventory] [--symbols]");
  }
  const a = await commit(from, root), b = await commit(to, root);
  const base = await index(await snapshot(a, root));
  const head = a === b ? base : await index(await snapshot(b, root));
  const diff = await changes(base.tree, head.tree, root);
  const candidates = moves(base, head);
  const report = {
    schema: 1, base: overview(base), head: overview(head), paths: diff.files.length,
    units: diff.files.reduce((sum, file) => sum + file.units.length, 0),
    review: "unverified", attributes: diff.attributes, moveCandidates: candidates.length,
    identicalItems: candidates.filter(move => move.identicalItem).length,
    inventory: args.includes("--inventory") ? { files: diff.files, candidates } : undefined,
    symbols: args.includes("--symbols") ? [...group(head.items, item => item.path)].map(([path, items]) => ({
      path, items: items.map(item => ({ ...location(item), kind: item.kind, syntaxHints: item.hints })),
    })) : undefined,
  };
  const json = JSON.stringify(report, null, 2);
  if (Buffer.byteLength(json) > 32 * 1024 * 1024) throw Error("Report exceeds 32 MiB; narrow the request");
  console.log(json);
});
