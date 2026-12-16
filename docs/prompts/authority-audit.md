# Authority audit

Use the [audit report format](index.md#audit-reports). Choose an operation and
name the protected resource, caller, trusted host and intended grant. Read the
[builtin policy](../builtins/builtin-domains.md), [import rules](../language/imports.md)
and [extension contract](../architecture/extensions.md) as applicable.

1. Map what is compiled in, what the compiler can see, what the host configures
   and what the caller may do. Check who chooses the provider and where the
   operation is authorized. Do not assume a successful import is a grant.
2. Exercise an allowed fixture, the same request without the grant and a request
   just outside the grant. Distinguish unavailable, hidden, denied and attempted
   but unsuccessful operations. Compare normal and strict checking where relevant.
3. Trace the same request through applicable wrappers, native entry points,
   child processes and async dispatch. Check CLI, embedding and sealed startup
   where supported. Use temporary roots, synthetic secrets and recording fakes,
   never ambient credentials or live services. Verify refusal before the
   protected side effect, not merely an error returned afterwards.
4. Check whether diagnostics, output or child results disclose the synthetic
   secret. Distinguish what Hiko enforces from what it entrusts to native code.

Report a matrix of route, grant, expected decision, observed decision and
recorded side effects. Include the first divergent check and a negative test
for each confirmed gap. Redact sensitive values from evidence.
