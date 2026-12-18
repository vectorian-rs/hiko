import { cache, leads } from "./review-map/cache";
import { parseArgs } from "node:util";
import { assign, packet, select } from "./review-map/packet";
import { candidates, location } from "./review-map/patterns";
import { semantic } from "./review-map/semantic";
import { main, root } from "./common";
import { changes, commit, snapshot } from "./review-map/git";
import { group, index, modules, moves, type Index } from "./review-map/index";

function overview(map: Index) {
  const { tree, items, crates } = map;
  return { rev: tree.rev, files: tree.files.size, crates, symbols: items.length,
    functions: items.filter(item => item.body).length, omissions: tree.omissions };
}

await main(async () => {
  const list = { type: "string", multiple: true, default: [] as string[] } as const;
  const flag = { type: "boolean" } as const;
  const { positionals, values } = parseArgs({ args: process.argv.slice(2), allowPositionals: true, options: {
    inventory: flag, symbols: flag, duplicates: flag, expand: flag, semantic: flag,
    packet: list, source: list, own: list, cache: flag,
    lens: { type: "string" }, features: { type: "string" }, finding: { type: "string" },
  } });
  const [from, to] = positionals;
  if (positionals.length !== 2 || (values.semantic && !values.packet.length)) {
    throw Error("Usage: bun scripts/review-map.ts BASE HEAD [--inventory] [--symbols] [--duplicates] [--packet NAME [--semantic]] [--source PATH] [--expand]");
  }
  if (values.finding && !(values.cache && values.lens && values.packet.length)) {
    throw Error("--finding requires --cache --lens NAME --packet SYMBOL");
  }
  const store = values.cache ? await cache() : undefined;
  const a = await commit(from, root), b = await commit(to, root);
  const base = await index(await snapshot(a, root), a === b && values.duplicates, store);
  const head = a === b ? base : await index(await snapshot(b, root), values.duplicates, store);
  const diff = await changes(base.tree, head.tree, root);
  const moved = moves(base, head);
  const coverage = assign(diff, values.own);
  const target = values.semantic && select(head, values.packet[0]);
  if (values.semantic && !target) throw Error("--semantic requires a symbol present at HEAD");
  const context = values.packet.length || values.source.length
    ? await packet(base, head, values.packet, values.source, !!values.expand, root) : undefined;
  const resolution = target ? await semantic(head, target, root) : undefined;
  const { finding, ...options } = values;
  const report = {
    cache: store ? await leads(store, [base.tree, head.tree], { options, resolution }, finding) : undefined,
    coverage, context, semantic: resolution,
    structuralCandidates: values.duplicates ? candidates(head.items) : undefined,
    schema: 1, base: overview(base), head: overview(head), paths: diff.files.length,
    units: diff.files.reduce((sum, file) => sum + file.units.length, 0),
    review: "unverified", attributes: diff.attributes, moveCandidates: moved.length,
    identicalItems: moved.filter(move => move.identicalItem).length,
    inventory: values.inventory ? { files: diff.files, candidates: moved, tree: modules(head) } : undefined,
    symbols: values.symbols ? [...group(head.items, item => item.path)].map(([path, items]) => ({
      path, items: items.map(item => ({ ...location(item), kind: item.kind, syntaxHints: item.hints })),
    })) : undefined,
  };
  const json = JSON.stringify(report, null, 2);
  if (Buffer.byteLength(json) > 32 * 1024 * 1024) throw Error("Report exceeds 32 MiB; narrow the request");
  console.log(json);
});
