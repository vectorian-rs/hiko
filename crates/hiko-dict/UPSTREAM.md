# Ordered tree provenance

The insertion, successor removal and rebalancing algorithms in src/lib.rs
are adapted from [pfds 0.6.0](https://github.com/NeoCogi/pfds), src/map.rs.
See [the original BSD-3-Clause notice](LICENSE.pfds), also required in
binary distributions. The crates.io archive pfds-0.6.0.crate was checked
against the registry SHA-256:

    f182f05a338ab31079fa7ab427511cf915634dcd7c697ca3e04e7f451161b4b5

Hiko uses strict AVL balance, cached subtree counts, replacement on equal
keys, and caller-supplied fallible storage and comparisons instead of Arc.
No upstream HAMT, test RNG or runtime dependency is included.
