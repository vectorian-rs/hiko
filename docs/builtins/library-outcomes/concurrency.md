# concurrency outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Std.Fiber

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`FiberInternal.reverse_into`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L8) (function) | `'a list -> 'a list -> 'a list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`FiberInternal.spawn_all`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L13) (function) | `(unit -> 'a) list -> ('a pid) list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinFiber.spawn` |
| [`FiberInternal.cancel_all`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L25) (function) | `('a pid) list -> unit` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinFiber.cancel` |
| [`FiberInternal.remove_first`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L35) (function) | `'a pid -> ('a pid) list -> ('a pid) list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`FiberInternal.reap_all`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L40) (function) | `('a pid) list -> unit` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinFiber.await_result` |
| [`Fiber.t`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L54) (type) | `type 'a t = 'a pid` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Fiber.error`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L56) (type) | `type error = BuiltinFiber.error` | `module-owned error; Child of Fiber.child_error \| InvalidCount of int \| EmptyInput` | [fiber-error](rules-effects.md#fiber-error) / [C](checks.md#c) | `BuiltinFiber.error` |
| [`Fiber.render_error`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L58) (function) | `BuiltinFiber.error -> string` | `Fiber.error -> string` | [fiber-error](rules-effects.md#fiber-error) / [C](checks.md#c) | `BuiltinFiber.AlreadyJoined`, `BuiltinFiber.Cancelled`, `BuiltinFiber.FuelExhausted`, `BuiltinFiber.HeapObjectLimitExceeded`, `BuiltinFiber.RuntimeError`, `BuiltinInt.to_string` |
| [`Fiber.spawn`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L66) (function) | `(unit -> 'a) -> 'a pid` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinFiber.spawn` |
| [`Fiber.join`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L68) (function) | `'a pid -> ('a, BuiltinFiber.error) Result.result` | `'a pid -> ('a, Fiber.error) Result.result` | [fiber](rules-effects.md#fiber) / [C](checks.md#c) | `BuiltinFiber.Err`, `BuiltinFiber.Ok`, `BuiltinFiber.await_result` |
| [`Fiber.join_or_fail`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L73) (function) | `'a pid -> 'a` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinSystemPanic.panic` |
| [`Fiber.cancel`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L78) (function) | `'a pid -> unit` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinFiber.cancel` |
| [`Fiber.join_all`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L83) (function) | `('a pid) list -> ('a list, BuiltinFiber.error) Result.result` | `('a pid) list -> ('a list, Fiber.error) Result.result` | [fiber](rules-effects.md#fiber) / [C](checks.md#c) | `BuiltinFiber.Err`, `BuiltinFiber.Ok`, `BuiltinFiber.await_all` |
| [`Fiber.both`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L89) (function) | `(unit -> 'a) * (unit -> 'b) -> ('a * 'b, BuiltinFiber.error) Result.result` | `(unit -> 'a) * (unit -> 'b) -> ('a * 'b, Fiber.error) Result.result` | [fiber](rules-effects.md#fiber) / [C](checks.md#c) | `BuiltinFiber.spawn`, `BuiltinSystemPanic.panic` |
| [`Fiber.all`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L101) (function) | `(unit -> 'a) list -> ('a list, BuiltinFiber.error) Result.result` | `(unit -> 'a) list -> ('a list, Fiber.error) Result.result` | [fiber](rules-effects.md#fiber) / [C](checks.md#c) | `BuiltinSystemPanic.panic` |
| [`Fiber.first`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L114) (function) | `(unit -> 'a) * (unit -> 'a) -> ('a, BuiltinFiber.error) Result.result` | `(unit -> 'a) * (unit -> 'a) -> ('a, Fiber.error) Result.result` | [fiber](rules-effects.md#fiber) / [C](checks.md#c) | `BuiltinFiber.await_result`, `BuiltinFiber.cancel`, `BuiltinFiber.spawn`, `BuiltinFiber.wait_any` |
| [`Fiber.any`](../../../libraries/Std-v0.1.0/modules/Fiber.hml#L126) (function) | `(unit -> 'a) list -> ('a, BuiltinFiber.error) Result.result` | `(unit -> 'a) list -> ('a, Fiber.error) Result.result` | [fiber](rules-effects.md#fiber) / [C](checks.md#c) | `BuiltinFiber.RuntimeError`, `BuiltinFiber.wait_any` |
