# R · Agent 1 · README

Goal: a first-time reader runs a small Hiko program and can explain why a
well-typed program may still be denied or produce the wrong answer.
Follow the [run rules](index.md#starting-and-stopping-a-run). Change only the
[root README](../../../README.md). Use [design intent](../whitepaper.md) for
motivation and [current semantics](../../language/definition.md) for facts.

1. Lead with the task, prerequisites, a local quick start and expected output.
   Separate installation from cached offline use. Do not start with a live API.
2. Include all [six principles](../engineering-roadmap.md#what-guides-the-work)
   in plain language. For each, point to an example, a test or a clearly labeled
   open question. Show a type error, a terminal policy refusal and the difference
   between a permitted action and the right action.
3. Show how a human or agent can check, repair and run a script. Link the
   [examples](../../../examples/README.md), [architecture](../../architecture/index.md)
   and separate roadmap. Do not advertise a skill, REPL or model win that does
   not exist. Preserve build features, migration warnings and policy caveats.
4. Use only merged paths. If a new showcase file is essential, wait for S to
   merge. Do not edit examples, policies or the roadmap in this run.

Check every local link and anchor. In a clean checkout run every local command
as printed, recording prerequisites, exit, stdout and stderr. Label optional
live integrations and do not invoke them. Check the existing CLI examples:

~~~sh
cargo +1.99.1 test --locked --offline -p hiko-cli --test examples
~~~

Give Agent 3 the exact head and a command/result table, including expected failures.
