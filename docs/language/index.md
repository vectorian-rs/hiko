# Language

Use the topic pages for current rules. The [language definition](definition.md)
is a draft. For syntax changes, compare the [grammar snapshot](hiko.ebnf) with
the relevant rule. The parser and tests show what the implementation accepts.

| Question | Page |
| --- | --- |
| Why distinguish a failed lookup from a missing value? | [Design comparisons: types, pipes and errors](../rnd/influences.md#what-should-a-type-say-about-a-lookup) (research) |
| What does a module expose? How does ascription work? | [Modules](modules.md) |
| How does `import` find and verify a local or locked package? | [Imports, cache and BLAKE3 checks](imports.md) |
| Where can comments go? What does formatting preserve? | [Formatting](formatting.md) |
| Which errors can I handle? | [Errors and Result](error-handling.md), including [standard streams](error-handling.md#standard-streams) and [filesystem outcomes](error-handling.md#filesystem-outcomes) |
| What happens to a child process? | [Fiber joins](error-handling.md#fiber-joins) and [cancellation](error-handling.md#fiber-cancellation) |
| How do arithmetic, widths, conversions and ranges work? | [Numeric rules](numerics.md) |
| Which integer ranges were approved for each phase? | [Range design](../rnd/integer-ranges.md) |
| How do I replace local effects? | [Migration to functions and results](effects.md) |
| What changes when I port Standard ML? | [Porting example and differences](sml-deltas.md) |
