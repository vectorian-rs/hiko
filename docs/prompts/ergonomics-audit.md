# Scripting ergonomics audit

Use the [audit report format](index.md#audit-reports). Pick concrete tasks from a
user journey. State expected output, policy, fixture and what counts as success
before checking. Start from the documented command with a fresh consumer.

- Cover data conversion, validation, collections, filesystem, HTTP, concurrency,
  pagination, CLI input, reporting and recovery. Use synthetic data, injected
  clients and bounded temporary paths. Never contact live services for a demo.
- Record what actually ran vs only compiled. Keep partial examples visible:
  encoding a row is not parsing a file; arithmetic is not fetching a page.
- Change one input or type. Record diagnostics, required annotations, repeated
  glue, discarded errors and unexpected grants. Try a simpler existing idiom
  before proposing a helper or syntax. Separate subjective friction from bugs.
- Return a task matrix, smallest reproducer and next experiment. Do not infer
  user preference or productivity from source length or successful compilation.
