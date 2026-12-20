# Public API audit

Use the [audit report format](index.md#audit-reports). Pin a merged revision and
any candidate separately. Inventory shipped facades, not every internal alias.
Check signatures, selectors, constructors and generated references against real
consumers. Distinguish opaque identities, transparent aliases and built-ins.

1. Compare sibling operations for names, argument order, tuple vs curried calls,
   pipeline use and composition. Try a success and one plausible wrong spelling
   or type. Record diagnostics. Do not equate different conventions with bugs.
2. Trace absence, invalid input and operational errors through Option and Result.
   Check numeric boundaries, overflow and whether the caller can preserve causes.
   Note collection gaps only after trying the existing combinators.
3. For each proposed break, inventory importers, annotations, examples, generated
   docs and pins. Distinguish source migration from representation changes. List
   the smallest correction and a negative compatibility test. Don't change APIs.
