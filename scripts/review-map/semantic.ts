import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { git } from "./git";
import type { Index, Item } from "./index";

// Only run on explicit request. Supply a local project model rather than letting
// the server discover Cargo projects and run project-defined build commands.
export async function semantic(map: Index, item: Item, cwd: string) {
  const { tree } = map;
  if ((await git(["rev-parse", "HEAD"], cwd)).toString().trim() !== tree.rev ||
      (await git(["-c", "core.fsmonitor=false", "status", "--porcelain", "-z"], cwd)).length ||
      [...tree.files.values()].some(entry => entry.mode === "120000")) {
    throw Error("--semantic requires a trusted clean checkout of HEAD matching the target without symlinks");
  }
  const binary = Bun.which("rust-analyzer");
  if (!binary) throw Error("rust-analyzer unavailable; install it or omit --semantic");
  const crates = map.crates.flatMap(crate => {
    const path = crate.path.replace(/Cargo.toml$/, "src/lib.rs");
    if (!crate.name || !tree.sources.has(path)) return [];
    return [{ ...crate, path }];
  });
  const project = { crates: crates.map(crate => ({
    display_name: crate.name, root_module: join(cwd, crate.path), edition: "2024",
    deps: crate.dependencies.flatMap(name => {
      const target = crates.findIndex(c => c.name === name);
      return target < 0 ? [] : [{ crate: target, name: name.replaceAll("-", "_") }];
    }), cfg: [], env: {}, is_workspace_member: true,
  })) };
  const config = {
    linkedProjects: [project], checkOnSave: false, diagnostics: { enable: false },
    cargo: { buildScripts: { enable: false }, noDeps: true }, procMacro: { enable: false },
    files: { watcher: "client" },
  };
  const server = Bun.spawn([binary], { cwd, env: { ...process.env, CARGO_NET_OFFLINE: "true" },
    stdin: "pipe", stdout: "pipe", stderr: "ignore" });
  const timer = setTimeout(() => server.kill(9), 30_000);
  function send(message: object) {
    const body = JSON.stringify({ jsonrpc: "2.0", ...message });
    server.stdin.write(`Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`);
    server.stdin.flush();
  }
  async function* messages() {
    let buffer = Buffer.alloc(0), bytes = 0;
    for await (const chunk of server.stdout) {
      bytes += chunk.length;
      if (bytes > 8 * 1024 * 1024) throw Error("rust-analyzer exceeded 8 MiB; narrow the query");
      buffer = Buffer.concat([buffer, chunk]);
      while (true) {
        const end = buffer.indexOf("\r\n\r\n");
        if (end < 0) break;
        const size = Number(/Content-Length: (\d+)/i.exec(buffer.toString("ascii", 0, end))?.[1]);
        if (!Number.isSafeInteger(size)) throw Error("Invalid LSP frame");
        if (buffer.length < end + 4 + size) break;
        const message = JSON.parse(buffer.toString("utf8", end + 4, end + 4 + size));
        buffer = buffer.subarray(end + 4 + size);
        if (message.method && message.id !== undefined) {
          send({ id: message.id, result: message.method === "workspace/configuration" ? [config] : null });
        } else yield message;
      }
    }
    throw Error("rust-analyzer stopped or timed out; check rust-analyzer --version or omit --semantic");
  }
  const stream = messages();
  let id = 0;
  async function request(method: string, params: object) {
    send({ id: ++id, method, params });
    while (true) {
      const { value } = await stream.next();
      if (value.id !== id) continue;
      if (value.error) throw Error(`${method}: ${value.error.message}`);
      return value.result;
    }
  }
  try {
    const init = await request("initialize", { processId: process.pid, rootUri: pathToFileURL(cwd).href,
      capabilities: { window: { workDoneProgress: true } }, initializationOptions: config });
    send({ method: "initialized", params: {} });
    const uri = pathToFileURL(join(cwd, item.path)).href;
    const text = tree.sources.get(item.path)!;
    send({ method: "textDocument/didOpen", params: { textDocument: { uri, languageId: "rust", version: 1, text } } });
    let indexed = false;
    while (true) {
      const { value } = await stream.next();
      if (value.method !== "$/progress" || value.params.token !== "rustAnalyzer/cachePriming") continue;
      if (value.params.value.kind === "report") indexed = true;
      if (value.params.value.kind === "end" && indexed) break;
    }
    const at = { textDocument: { uri }, position: { line: item.lineName - 1, character: item.column } };
    const references = await request("textDocument/references", { ...at, context: { includeDeclaration: false } });
    const hover = await request("textDocument/hover", at);
    const implementations = await request("textDocument/implementation", at);
    const typeAt = item.parameter ?? at.position;
    const types = await request("textDocument/typeDefinition", { ...at, position: typeAt });
    if (!hover || !references) throw Error("Unresolved Rust symbol; check the library project model and feature flags");
    return { server: init.serverInfo, scope: "local libraries only, no cfg features or macros",
      references, hover, typeAt, implementations: implementations ?? "unresolved", types: types ?? "unresolved" };
  } finally {
    clearTimeout(timer);
    server.kill();
  }
}
