# Migrating from local algebraic effects

Hiko no longer supports local algebraic effects. The words effect, perform,
handle, with, return and resume remain reserved. Rewrite the code rather than
using these names as functions.

- Replace a provider with a function argument. Pass a real implementation at
  the entry point and a deterministic function in tests. Bind shared settings
  in a closure when several functions need them.
- For a recoverable failure, return [a Result](error-handling.md). For an
  early exit from a traversal, use recursion or a traversal that supports
  stopping. A callback can no longer abort an arbitrary caller.
- Replace `Filesystem.run (fn () => Filesystem.read_text path)` with
  `Filesystem.read_text path`. Check the same Result as before.
- Replace `Log.emit_info target message` under a stderr handler with
  `Log.info (Log.make (min, target)) message`. Pass an explicit function
  instead if the caller needs to replace the sink. Handle delivery errors.

For example, the caller now supplies the answer directly:

```hiko
fun greet ask_name = "hello " ^ ask_name ()
val message = greet (fn () => "alice")
```

## Non-guarantees

Passing a function does not grant authority. The [runtime](../architecture/runtime.md)
still enforces policy and manages I/O suspension, fiber scheduling and cancellation.
The removed handlers are not part of this protocol. Older research notes describe
historical designs, not current syntax.
