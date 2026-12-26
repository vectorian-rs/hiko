# Hiko documentation

Hiko lets you run a script without giving it all your permissions. Whether you
wrote it or an AI agent did, you can check its types before it runs, choose
what it can access and limit how much work, heap and I/O it can use.
Tests answer a different question: did the script do what you intended?

## Start with a script

Follow the [local setup](../examples/README.md) through the command that prints `Hello, world!`.
Now try a script that has permission to print but cannot finish its first line.
From the repository root, run:

```sh
target/release/hiko-cli run --policy should-fail-io examples/limits/should_fail_io_stdout.hml
```

Expect `stdout: io limit exceeded` and no text on standard output.
The [script](../examples/limits/should_fail_io_stdout.hml) requests `"abcdef"` with a newline: seven bytes.
The [policy](../policies/should-fail-io.policy.toml) allows `println` but sets a four-byte budget.
The [CLI test](../crates/hiko-cli/tests/examples.rs#L165-L190) checks the reason for the failure.

## Documentation map

| I want to… | Start here | For more detail |
| --- | --- | --- |
| Write a script | [Examples by topic](../examples/README.md#examples-by-topic) | [Types, imports and errors](language/index.md) |
| Decide what a script can do | [Builtins and permissions](builtins/index.md) | [What each operation charges](builtins/accounting-matrix.md) |
| Understand a run | [Compiler and runtime](architecture/index.md) | [What the limits bound](architecture/execution-bounds.md#resource-limits-and-what-they-bound) |
| Check a claim | [What tests and models establish](verification/index.md) | [How to reproduce a measurement](measurements/index.md) |
| Understand the design | [Goals and trade-offs](project/whitepaper.md) | [Merged changes and open research](rnd/index.md) |
| Contribute | [Project and release work](project/index.md) | [Choose an agent role or review](../prompts/index.md) |

## Where Hiko is going

The [engineering roadmap](project/engineering-roadmap.md) explains what we want to improve and how we’ll judge it.
The [0.8 plan](project/release-0.8/index.md) describes the release tasks. [#213](https://github.com/vectorian-rs/hiko/issues/213) tracks their current status.
