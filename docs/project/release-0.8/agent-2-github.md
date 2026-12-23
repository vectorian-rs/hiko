# G · Agent 2 · GitHub outcomes

Goal: let a script distinguish a failed operation from an update that partly
succeeded. Follow the [run rules](index.md#starting-and-stopping-a-run) and
[#272 A5–A7](https://github.com/vectorian-rs/hiko/issues/272).

1. In [GitHub tests](../../../extensions/hiko-ext-github/tests/policy.rs), compile
   the real [Github.Issue](../../../extensions/hiko-ext-github/src/Issue.hml)
   wrappers. A refusal of a raw builtin alone does not exercise Issue.create.
2. Use injected completions only for permitted operations. Check create, view,
   list_open and update against distinct arguments and exact success payloads.
   Check empty versus nonempty listings, operation-specific error constructors,
   exit status, absent/present signal, invalid UTF-8 and invalid response.
3. For an ordered multi-action update, check the exact completed count and cause
   after partial success. An injected negative count must become zero with
   InvalidResponse. Mutate the expected count in a scratch copy to prove detection.
4. Exercise a public call with a disallowed repo on the unmodified admission
   path. Require a terminal refusal before launch. No real gh process, credentials,
   network, production changes or broadening of grants.

From the repository root with dependencies cached:

~~~sh
cargo +1.99.1 test --manifest-path extensions/Cargo.toml --locked --offline -p hiko-ext-github --test policy
~~~

Post the observed wrapper results separately from denial evidence. Return any
production defect to Pi; otherwise send the exact test PR head to Agent 3.
