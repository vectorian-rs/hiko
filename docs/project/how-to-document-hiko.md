# How to Document Hiko

Hiko needs two complementary documentation tracks:

1. **Whitepaper**: design rationale, orientation, and motivation.
2. **Definition-style specification**: precise syntax, semantics, and runtime behavior.

Keep the whitepaper narrative-focused. Put formal phrase classes, judgment forms, semantic objects, and derived forms in a separate specification document.

## Recommended specification structure

Use [`../language/definition.md`](../language/definition.md) as the single entry point. Keep it short and accurate first.

Do not point agents at split files until those files actually exist. If the specification grows too large later, split it under `docs/language/` and update the indexes in the same change.

A useful initial outline is:

1. Introduction
2. Syntax of the Core
3. Syntax of Modules
4. Static Semantics of the Core
5. Static Semantics of Modules
6. Dynamic Semantics of the Core
7. Dynamic Semantics of Processes and Runtime
8. Programs
9. Appendices

Appendices should cover:

- derived forms
- full grammar
- initial basis and builtin surface
- current, intended, and omitted features

## Hiko-specific additions

Unlike the SML Definition, Hiko needs a formal VM/runtime seam. Document these runtime concepts explicitly:

- process lifecycle
- `spawn`, `await`, `wait_any`, and cancellation
- capability boundaries
- sendable-value transfer
- runtime states such as `Done`, `Yielded`, `Failed`, `Spawn`, `Await`, `AwaitResult`, `Cancel`, `WaitAny`, `Io`, and `Cancelled`

## Suggested formal judgments

A first specification can introduce judgments like:

```text
Gamma |- e : tau
Gamma |- pat : tau => Gamma'
B |- spec => I
E |- e ⇓ v
P, R, W -> P', R', W'
```

Use these to separate:

- core typing
- pattern typing
- module and signature elaboration
- local dynamic semantics
- runtime transitions over process tables, waiters, tombstones, and I/O registrations

Model asynchronous execution as a labeled transition system at the VM/runtime layer.
