# tree-sitter-hiko

Tree-sitter grammar for the Hiko language.

## Layout

- `grammar.js`: Tree-sitter grammar DSL
- `queries/highlights.scm`: syntax highlight captures
- `test/corpus/`: corpus-driven parser tests
- `tree-sitter.json`: grammar metadata used by the Tree-sitter CLI
- `src/scanner.c`: nested comments, numeric tokens and restricted names
- `src/parser.c`: generated parser
- `src/node-types.json`: generated node metadata
- `src/lib.rs`: Rust bindings exposing `LANGUAGE`
- `build.rs`: compiles the generated parser for Rust consumers

## Current coverage

- `import` with optional exposure lists
- `val`, `val rec`, and `fun`
- `datatype` and `type`
- `signature` and `structure`
- `effect`, `perform`, `handle`, and `resume`
- the `|>` pipeline operator in expressions
- closed records, record patterns and `.label` projection
- `$"..."` string templates with named holes
- integer ranges and checked cases with variable or wildcard fallback
- word, exponent float and `#"a"` character literals in expressions and patterns
- nested `(* ... *)` comments

The editor checks syntax, not overflow or range ordering. `hiko-docgen` uses
the same parser and queries for highlighted HTML.

## Development

Use the locked CLI in this directory. Regenerate after editing the grammar:

```sh
bun install --frozen-lockfile
npm run generate
npm test
```

Run `bun scripts/test-syntax.ts` from the repository root to check generated
files, the corpus, Rust parser tests and all tracked `.hml` files before and
after formatting. This requires a Git checkout and writes no formatted files.
