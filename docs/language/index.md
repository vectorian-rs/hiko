# Language

Use the topic pages for current rules. The [language definition](definition.md)
is a draft. For syntax changes, compare the [grammar snapshot](hiko.ebnf) with
the relevant rule. The parser and tests show what the implementation accepts.

| Question | Page |
| --- | --- |
| What does a module expose? How does ascription work? | [Modules](modules.md) |
| How does `import` find and verify a local or locked package? | [Imports, cache and BLAKE3 checks](imports.md) |
| Where can comments go? What does formatting preserve? | [Formatting](formatting.md) |
| How do I handle errors, join fibers or handle cancellation? | [Errors and Result](error-handling.md) |
| How do arithmetic, widths, conversions and ranges work? | [Numeric rules](numerics.md) |
| Which integer ranges were approved for each phase? | [Range design](../rnd/integer-ranges.md) |
| How do I replace local effects? | [Migration to functions and results](effects.md) |
| What changes when I port Standard ML? | [Porting example and differences](sml-deltas.md) |
