import type { Cache } from "./cache";
import { posix } from "node:path";
import { Language, Parser, type Node } from "web-tree-sitter";
import { signals, location, type Signal } from "./patterns";
import { hash, type Snapshot } from "./git";

const kinds = ["function_item", "function_signature_item", "enum_item", "enum_variant", "struct_item",
  "union_item", "type_item", "trait_item", "mod_item", "const_item", "static_item", "macro_definition"];
export type Item = {
  path: string; name: string; kind: string; line: number; end: number; column: number;
  start: number; stop: number; lineName: number; test: boolean; scope: string;
  parameter?: { line: number; character: number };
  signals: Signal[]; digest: string; body?: string; hints: string[]; calls: string[];
};

export function group<T>(items: T[], key: (item: T) => string | undefined) {
  const groups = new Map<string, T[]>();
  for (const item of items) {
    const k = key(item);
    if (!k) continue;
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k)!.push(item);
  }
  return groups;
}

// Keep ambiguous references as names. Never select one of several definitions by accident.
function symbol(path: string, source: string, node: Node, structural: boolean): Item | undefined {
  const name = node.childForFieldName("name");
  if (!name) return;
  let first = node;
  while (first.previousNamedSibling?.type === "attribute_item") first = first.previousNamedSibling;
  const scopes = [];
  for (let parent = node.parent; parent; parent = parent.parent) {
    const outer = parent.childForFieldName(parent.type === "impl_item" ? "type" : "name");
    if (outer) scopes.unshift(outer.text);
  }
  const body = node.childForFieldName("body");
  const param = node.childForFieldName("parameters")?.firstNamedChild?.childForFieldName("pattern")?.startPosition;
  const identifiers = node.descendantsOfType(["identifier", "field_identifier", "type_identifier"]);
  const hints = new Set(identifiers.flatMap(ref => ref && ref.id !== name.id ? [ref.text] : []));
  const calls = new Set<string>();
  const callNodes = node.descendantsOfType("call_expression") as Node[];
  for (const call of callNodes) {
    const fn = call.childForFieldName("function");
    const target = fn?.childForFieldName("field") ?? fn?.childForFieldName("name") ?? fn;
    if (target && ["identifier", "field_identifier"].includes(target.type)) calls.add(target.text);
  }
  const attrs = source.slice(first.startIndex, node.startIndex);
  return {
    parameter: param && { line: param.row, character: param.column },
    path, name: name.text, scope: scopes.join("::"), kind: node.type,
    line: first.startPosition.row + 1, lineName: name.startPosition.row + 1,
    column: name.startPosition.column, end: node.endPosition.row + 1,
    start: first.startIndex, stop: node.endIndex,
    test: /#\[(?:\w+::)?test\b/.test(attrs) || /(^|\/)tests[./]/.test(path),
    signals: structural ? signals(node, body, callNodes) : [],
    digest: hash(source.slice(first.startIndex, node.endIndex)),
    body: body && node.type === "function_item" ? hash(body.text) : undefined,
    hints: [...hints], calls: [...calls],
  };
}

function manifests(tree: Snapshot) {
  const crates = [];
  for (const [path, content] of tree.sources) {
    if (posix.basename(path) !== "Cargo.toml") continue;
    try {
      const spec = Bun.TOML.parse(content) as any;
      const dependencies = [spec, ...Object.values(spec.target ?? {})].flatMap(section =>
        ["dependencies", "build-dependencies", "dev-dependencies"].flatMap(key =>
          Object.entries(section[key] ?? {}).map(([name, value]: [string, any]) => value.package ?? name)));
      crates.push({ path, name: spec.package?.name, members: spec.workspace?.members,
        dependencies: [...new Set<string>(dependencies)].sort() });
    } catch { tree.omissions.push(`${path}: invalid Cargo manifest`); }
  }
  return crates;
}

export async function index(tree: Snapshot, structural = false, store?: Cache) {
  await Parser.init();
  const parser = new Parser();
  const items: Item[] = [];
  try {
    parser.setLanguage(await Language.load(require.resolve("tree-sitter-rust/tree-sitter-rust.wasm")));
    for (const [path, source] of tree.sources) {
      if (!path.endsWith(".rs")) continue;
      if (source.length > 2_000_000) { tree.omissions.push(`${path}: Rust input exceeds 2M characters`); continue; }
      const key = store && hash(JSON.stringify([store.version, path, tree.files.get(path)!.oid, structural]));
      if (store && key) {
        const cached = await store.get<Item[]>(key);
        if (cached) {
          items.push(...cached);
          store.stats.hits++;
          continue;
        }
        store.stats.misses++;
      }
      const start = items.length;
      const syntax = parser.parse(source);
      if (!syntax) throw Error(`Unable to parse ${path}`);
      try {
        if (syntax.rootNode.hasError) tree.omissions.push(`${path}: incomplete Rust parse; inspect source`);
        for (const node of syntax.rootNode.descendantsOfType(kinds)) {
          const item = node && symbol(path, source, node, structural);
          if (item) items.push(item);
        }
        if (store && key && !syntax.rootNode.hasError) await store.put(key, items.slice(start));
      } finally { syntax.delete(); }
    }
  } finally { parser.delete(); }
  const byName = group(items, item => item.name);
  const reverse = new Map<string, Item[]>();
  for (const item of items) {
    item.hints = item.hints.filter(name => byName.has(name));
    for (const hint of item.hints) {
      if (!reverse.has(hint)) reverse.set(hint, []);
      reverse.get(hint)!.push(item);
    }
  }
  return { tree, crates: manifests(tree), items, byName, reverse };
}
export type Index = Awaited<ReturnType<typeof index>>;

// Paths describe the hierarchy even for files without a declaration. Module
// links are syntax hints, not a reconstruction of cfg or #[path] resolution.
export function modules(map: Index) {
  const roots = map.crates.filter(crate => crate.name).map(crate => crate.path.slice(0, -"Cargo.toml".length))
    .sort((a, b) => b.length - a.length);
  const items = group(map.items, item => item.path);
  return [...map.tree.files].map(([path, entry]) => {
    const dir = roots.find(prefix => path.startsWith(prefix));
    const symbols = items.get(path) ?? [];
    return { path, ...entry, manifest: dir === undefined ? undefined : dir + "Cargo.toml",
      symbols: symbols.length, modules: symbols.filter(i => i.kind === "mod_item").map(i => i.name) };
  });
}

export function moves(base: Index, head: Index) {
  const key = (item: Item) => item.body && `${item.name}:${item.body}`;
  const old = group(base.items, key), current = group(head.items, key);
  return [...current].flatMap(([k, after]) => {
    const before = old.get(k);
    if (before?.length !== 1 || after.length !== 1) return [];
    const a = before[0], b = after[0];
    if (a.path === b.path && a.scope === b.scope) return [];
    return [{ from: location(a), to: location(b), identicalItem: a.digest === b.digest }];
  });
}
