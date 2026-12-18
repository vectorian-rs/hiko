import { load, type changes } from "./git";
import type { Index, Item } from "./index";
import { location } from "./patterns";

type Diff = Awaited<ReturnType<typeof changes>>;
export function select(map: Index, query: string) {
  const [name, ...parts] = query.split(":").reverse();
  const suffix = parts.reverse().join(":");
  const matches = (map.byName.get(name) ?? []).filter(i => i.path.endsWith(suffix));
  if (matches.length > 1) throw Error(`Ambiguous ${query}; select path:name or inspect --source: ` +
    matches.slice(0, 10).map(i => `${i.path}:${i.line}`).join(", "));
  return matches[0];
}

// Ownership is a partition of changes, not a restriction on overlapping context.
export function assign(diff: Diff, rules: string[]) {
  const units = new Map(diff.files.flatMap(file => file.units.map(unit => [unit.id, unit] as const)));
  const assigned = new Set<string>();
  for (const rule of rules) {
    const [id, label] = rule.split("=", 2);
    const unit = units.get(id);
    if (!unit || !label?.trim() || assigned.has(id)) throw Error(`Unknown, empty or conflicting --own ${rule}`);
    unit.owner = label;
    assigned.add(id);
  }
  return { assigned: assigned.size, remaining: units.size - assigned.size,
    complete: false }; // The tool cannot attest that a human or reviewer completed a pass.
}

export async function packet(base: Index, head: Index, queries: string[], paths: string[], expand: boolean, cwd: string) {
  const items = new Map<Item, string>();
  const omitted: string[] = [];
  const add = (item: Item, reason: string) => {
    if (!items.has(item)) items.set(item, reason);
  };
  for (const query of queries) {
    const item = select(head, query) ?? select(base, query);
    if (!item) throw Error(`Unknown symbol ${query}; check --symbols or use --source PATH`);
    items.set(item, `selected: ${query}`);
    if (query !== queries[0]) continue; // Only expand the root; additional seeds are explicit context.
    const map = head.items.includes(item) ? head : base;
    const reverse = (map.reverse.get(item.name) ?? []).filter(i => !item.body || i.calls.includes(item.name));
    const direct = item.calls.flatMap(hint => {
      const targets = map.byName.get(hint) ?? [];
      return targets.length === 1 && targets[0].body ? targets : [];
    }).sort((a, b) => Number(b.path === item.path) - Number(a.path === item.path));
    for (const [reason, related] of [["possible caller/test", reverse], ["syntax dependency", direct]] as const) {
      const refs = related.filter(other => other !== item);
      for (const ref of refs.slice(0, 6)) add(ref, reason);
      if (refs.length > 6) omitted.push(`${query}: ${refs.length - 6} more ${reason} hits; see --symbols`);
    }
  }
  function content(value: string, generated = false) {
    if (!expand && (generated || value.length > 8000)) return { omitted: `${value.length} characters; use --expand` };
    return { source: value };
  }
  const implementations = [...items].map(([item, reason]) => {
    const describe = (map: Index) => {
      const matches = (map.byName.get(item.name) ?? []).filter(i => i.path === item.path && i.scope === item.scope);
      const found = matches.includes(item) ? item : matches.length === 1 ? matches[0] : undefined;
      if (!found) return matches.length ? { omitted: "ambiguous; inspect --source" } : null;
      const source = map.tree.sources.get(found.path)!;
      return { ...location(found), test: found.test, digest: found.digest, ...content(source.slice(found.start, found.stop)) };
    };
    const before = describe(base), after = describe(head);
    return { reason, before: before && after && "digest" in before && "digest" in after && before.digest === after.digest
      ? { sameAsAfter: true, line: before.line } : before,
      after, syntaxHints: item.hints };
  });
  const sources = [];
  for (const map of new Set([base, head])) {
    for (const path of paths) {
      const entry = map.tree.files.get(path);
      if (!entry) continue;
      if (!entry.generated || expand) await load(map.tree, [path], cwd);
      const value = map.tree.sources.get(path);
      const body = value === undefined ? { omitted: entry.generated ? "generated; use --expand" : "non-text or link; inspect Git object" }
        : content(value, entry.generated);
      sources.push({ rev: map.tree.rev, path, reason: "explicit contract or source", ...entry, ...body });
    }
  }
  for (const path of paths) if (!sources.some(s => s.path === path)) throw Error(`Untracked path: ${path}`);
  return { implementations, sources, omitted };
}
