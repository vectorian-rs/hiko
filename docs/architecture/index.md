# Architecture

Choose the boundary affected by the change.

| Question | Page |
| --- | --- |
| Which crate owns a stage of compilation or execution? | [System map](system.md) |
| Who schedules, cancels and reaps processes? | [Runtime](runtime.md) |
| How does execution cross the VM boundary? | [VM](vm.md) |
| When can execution yield? Which limits apply? | [Execution bounds](execution-bounds.md) |
| What can a native provider do? | [Extensions](extensions.md) |
| Who owns a native resource? | [Host handles](host-handles.md) |
| How does Rust represent hot data? | [Memory layout](rust-memory-layout.md) |
| What motivated the process model? | [Structured concurrency](structured-concurrency.md) (historical) |

For call paths, probes and benchmarks, use [Measurements](../measurements/index.md).
