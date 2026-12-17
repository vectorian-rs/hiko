// Usage: bun scripts/lint.ts
// RUST_TOOLCHAIN overrides the pinned toolchain. Explicit +toolchain avoids
// mise cargo-fmt recursion.
import { main, root, run, toolchain } from "./common.ts";

export function lintCommands(manifest: string[] = [], selected = process.env.RUST_TOOLCHAIN || toolchain) {
  const cargo = ["cargo", `+${selected}`];
  return [
    [...cargo, "fmt", ...manifest, "--all", "--", "--check"],
    ...[[], ["--all-features"], ["--no-default-features"]].map(features =>
      [...cargo, "clippy", ...manifest, "--workspace", "--all-targets", ...features, "--", "-D", "warnings"]),
  ];
}

if (import.meta.main) await main(async () => {
  for (const args of lintCommands()) await run(args);
  if (await Bun.file(root + "/extensions/Cargo.toml").exists()) {
    for (const args of lintCommands(["--manifest-path", "extensions/Cargo.toml"])) await run(args);
  }
});
