import type { Node } from "web-tree-sitter";
import { hash } from "./git";
import type { Item } from "./index";

export const location = ({ path, line, end, scope, name }: Item) => ({ path, line, end, scope, name });

// A match is a question for a reviewer. In particular, identical text says
// nothing about mutability, side effects, or the cost of a call.
export type Signal = { family: string; key: string; line: number; end: number };
export function signals(node: Node, body: Node | null, calls: Node[]): Signal[] {
  const result: Signal[] = [];
  function add(family: string, key: string, at: Node) {
    result.push({ family, key: hash(key), line: at.startPosition.row + 1, end: at.endPosition.row + 1 });
  }
  if (!body) return result;
  if (node.type === "struct_item") {
    const fields = body.descendantsOfType("field_declaration").map(field => field!.text.trim()).sort();
    if (fields.length >= 2) add("same state fields", fields.join("\n"), node);
  }
  if (node.type !== "function_item") return result;
  add("exact body", body.text, node);
  const locals = new Map<string, number>();
  for (const binding of node.descendantsOfType(["parameter", "let_declaration"])) {
    const name = binding!.childForFieldName("pattern");
    if (name?.type === "identifier") locals.set(name.text, locals.size);
  }
  const normal = (part: Node) => {
    const tokens = [];
    const cursor = part.walk();
    try {
      let visit = true;
      while (visit) {
        if (cursor.gotoFirstChild()) continue;
        const token = cursor.currentNode;
        const local = token.type === "identifier" && locals.get(token.text);
        tokens.push(typeof local === "number" ? `$${local}` : token.text);
        while (!cursor.gotoNextSibling()) {
          if (!cursor.gotoParent()) { visit = false; break; }
        }
      }
    } finally { cursor.delete(); }
    return JSON.stringify(tokens);
  };
  if (locals.size && body.text.length >= 12) add("same structure after local renaming", normal(body), node);
  const name = node.childForFieldName("name")!.text;
  if (calls.some(call => call.childForFieldName("function")?.text === name)) {
    const variants = new Map<string, Set<string>>();
    for (const pattern of body.descendantsOfType("scoped_identifier")) {
      const type = pattern!.childForFieldName("path")?.text;
      if (!type || !/^[A-Z]/.test(type)) continue;
      if (!variants.has(type)) variants.set(type, new Set());
      variants.get(type)!.add(pattern!.text);
    }
    for (const [type, seen] of variants) if (seen.size >= 2) add(`recursive walk over ${type}`, type, node);
  }
  for (const guard of body.descendantsOfType("if_expression") as Node[]) {
    const condition = guard.childForFieldName("condition");
    if (condition && guard.childForFieldName("consequence")?.descendantsOfType("return_expression").length) {
      add("repeated guard", normal(condition), guard);
    }
  }
  const only = body.namedChildCount === 1 && body.firstNamedChild;
  if (only && only.type === "call_expression" && calls.length === 1) {
    const args = only.childForFieldName("arguments")!.namedChildren.map(arg => arg!.text);
    if (args.length === locals.size && args.every(arg => locals.has(arg))) add("forwarding helper", name, only);
  }
  // Only compare adjacent, direct expression statements in one block. Never
  // count separate match arms or short-circuit operands as one path.
  for (const call of calls) {
    const callee = call.childForFieldName("function");
    const receiver = callee?.childForFieldName("value");
    if (receiver?.type === "call_expression" && /\.(?:collect|to_vec|to_owned|into)\b/.test(receiver.text)
        && /\.(?:into_iter|iter|to_vec|to_owned|into)$/.test(callee!.text)) {
      add("conversion or collection chain", call.text, call);
    }
    const statement = call.parent;
    if (statement?.type === "expression_statement" && statement.parent?.type === "block" &&
        statement.previousNamedSibling?.text === statement.text) add("adjacent repeated call", call.text, statement);
  }
  return result;
}

export function candidates(items: Item[]) {
  const groups = new Map<string, ReturnType<typeof location>[]>();
  const singles: { family: string; spans: ReturnType<typeof location>[] }[] = [];
  let omitted = 0;
  for (const item of items) {
    for (const { family, key, line, end } of item.signals) {
      const id = `${family}:${key}`;
      const here = { ...location(item), line, end };
      const single = ["forwarding helper", "conversion or collection chain", "adjacent repeated call"].includes(family);
      if (single) {
        singles.push({ family, spans: [here] });
        continue;
      }
      if (!groups.has(id)) groups.set(id, []);
      const group = groups.get(id)!;
      if (group.length < 20) group.push(here);
      else omitted++;
    }
  }
  const pairs = [...groups].flatMap(([id, spans]) => spans.length < 2 ? [] :
    [{ family: id.slice(0, id.lastIndexOf(":")), spans }]);
  const all = [...pairs, ...singles];
  return { matches: all.slice(0, 1000), omittedSpans: omitted, omittedGroups: Math.max(0, all.length - 1000) };
}
