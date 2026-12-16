# Hiko language audit

Use the [audit report format](index.md#audit-reports). For a language feature, use the
rule review below. For a design claim, start at [Whitepaper review](#whitepaper-review)
and run only the probes relevant to that claim.

## Language rule review

Start at the [draft definition](../language/definition.md) and follow the
relevant topic docs. Say when a rule is unspecified rather than inventing a
requirement or inferring one from Standard ML.

1. Write down what should parse, what type should be inferred and what an
   accepted program should do. For a syntax change, check the compiler parser,
   tree-sitter and a formatter round trip. Separate deliberate differences
   from discrepancies that change meaning.
2. Pair a minimal valid program with one that changes a single assumption.
   For example, try both an exported constructor and one hidden by a signature.
   Test generalization, type identity, pattern bindings or numeric boundaries
   where relevant. Check the rejection stage, diagnostic and source span.
3. Run accepted examples against an expected result derived from the rule.
   Compare supported VM backends. Agreement alone is not an oracle. Trace a
   mismatch back to inference, lowering, verification or execution. Distinguish
   a runtime type error from a documented operational failure or policy denial.
4. Identify a regression fixture for each counterexample. Include source,
   expected and observed behavior, configuration and reproducible commands.
   Passing examples are evidence for those cases, not a soundness proof.

## Whitepaper review

For the `design-reviewer` role, start with the [whitepaper](../project/whitepaper.md).
Quote each material claim in scope. Classify it as implemented, intended,
experimental, contradicted or unverified against the maintained docs, code and
checks. Look especially for confusion between local effects and scheduling,
types and authority, or isolation of Hiko processes and native host code.
Use the [performance audit](performance-audit.md) for cost claims.

Report whether the paper accurately conveys design intent. Give the smallest
wording correction or missing evidence per disputed claim. Do not treat the
paper as a specification or force a deployment verdict from incomplete data.
