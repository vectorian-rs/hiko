# Baseline coverage manifest

**Snapshot, not runtime metadata.** Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.
All 39 source files were parsed with the repository grammar; 369 value/constructor names
resolved with the baseline all-feature compiler. The other 46 entries are type/datatype/effect
declarations. Every entry appears once in the [matrix](index.md). Per-export baseline source links,
proposed disposition/signature, rule and case family are recorded there.

## Module coverage

SHA-256 hashes below identify input bytes, not package pins. Existing BLAKE3 pins are unchanged.
All 34 cached library sources used for compiler probes were byte-matched to these repository files;
the five extension modules were embedded from the same clean baseline build.

| Module/source | Entries | Value probes | SHA-256 |
|---|---|---|---|
| [Aws.CloudWatch](../../../extensions/hiko-ext-aws/src/CloudWatch.hml) | 9 | 7 | `2f16ead3431f0203b2a69bfaef45fc05ee729cc63634d60214c12452fe0d6af0` |
| [Aws.Config](../../../extensions/hiko-ext-aws/src/Config.hml) | 2 | 1 | `b84743dda761dc686caaa2da4a62d4e402a38a7b57364c138e9c81907a45d67d` |
| [Aws.S3](../../../extensions/hiko-ext-aws/src/S3.hml) | 4 | 2 | `44deec3bdc4e3b0cee22896ee6f4ec4af742616b8954615d982019a926fc0b6c` |
| [Aws.SQS](../../../extensions/hiko-ext-aws/src/SQS.hml) | 3 | 2 | `56e1610d3bb7b03de8fe0fb9a9941409d720b13cacc5533001bc7afd48be2e0c` |
| [Github.Issue](../../../extensions/hiko-ext-github/src/Issue.hml) | 22 | 16 | `8b6a09d1b258ceff6dce69ffdefa7ca82d729581a0fb6930b281174493a4e741` |
| [Hash.Blake3](../../../libraries/Hash-v0.1.0/modules/Blake3.hml) | 1 | 1 | `775d0c278b13e4d0a4bf332ede0bb7b8306e2d5b4779f71647bfe7462b87cbe7` |
| [Http.Client](../../../libraries/Http-v0.1.0/modules/Client.hml) | 5 | 5 | `1905f5956a83614bb0d8ef6cb8037ad652e55e4fdbf14510c49c6d2842606a5e` |
| [Sre.CloudWatchAlarms](../../../libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml) | 3 | 3 | `17c4af7d62d6defffeb6c769f1a1f35cdd198ec47ee513a883f77b4d5baccbbd` |
| [Sre.Health](../../../libraries/Sre-v0.1.0/modules/Health.hml) | 14 | 12 | `0d92a461a4df92dacda0ec7818ccd470b1ad4bbd7f4307c55c7ab5190b2d56b1` |
| [Sre.Report](../../../libraries/Sre-v0.1.0/modules/Report.hml) | 12 | 12 | `248edfea5d6d90405e443d14d14c231230e02915e20ec0ed2f5f4bda2f25dfe1` |
| [Std.Bytes](../../../libraries/Std-v0.1.0/modules/Bytes.hml) | 6 | 5 | `988a830a2c8c4c37da3bddaeae5e1d9fbfa72116f239dab20437761550277796` |
| [Std.Char](../../../libraries/Std-v0.1.0/modules/Char.hml) | 2 | 2 | `eacfdc6cf7e2bc9fa7868cd2e1522c7c430ae4d26f05fdec3acf483a2d35e142` |
| [Std.Date](../../../libraries/Std-v0.1.0/modules/Date.hml) | 29 | 27 | `c550332f71edb1517b24e02df97e1b26dc334ff175f0714de8a093a30a0b840c` |
| [Std.Either](../../../libraries/Std-v0.1.0/modules/Either.hml) | 9 | 8 | `7d6550db0114f46fc8b51f76cc5f78ffdf356eb249bdf5bdce3e1919c52c41ca` |
| [Std.Env](../../../libraries/Std-v0.1.0/modules/Env.hml) | 1 | 1 | `378a71ee499f64c270b95ac9384734916c17c4e0963aeea26a05289636c48710` |
| [Std.Exec](../../../libraries/Std-v0.1.0/modules/Exec.hml) | 1 | 1 | `bac8af754777fbeb78b5cc28eefcb840665d5fc8f91634437ce8c1a5115ca117` |
| [Std.Fiber](../../../libraries/Std-v0.1.0/modules/Fiber.hml) | 17 | 15 | `d839385d617dcdc9407f2fb2261f324f15a11fa1e6464256e280095b47a59fea` |
| [Std.Filesystem](../../../libraries/Std-v0.1.0/modules/Filesystem.hml) | 24 | 13 | `b2a690c787555c703a4cc41dc1b1a4921b5effb986d8534ae9bdef7e9c7af4e8` |
| [Std.Float](../../../libraries/Std-v0.1.0/modules/Float.hml) | 6 | 6 | `0f3a1843290b638659211b93998800ffc79eac97f842561a91ee0404559a38d2` |
| [Std.Float32](../../../libraries/Std-v0.1.0/modules/Float32.hml) | 8 | 7 | `26567a9002836cd45d71a64540bf99c0d36f9ac2a34c3cddfd50ea7d74a939d1` |
| [Std.Format](../../../libraries/Std-v0.1.0/modules/Format.hml) | 17 | 16 | `55e8d798dd379219ed8c9a51a3adf327bd5426a7f85cddc86dc1ca942b112aff` |
| [Std.Int](../../../libraries/Std-v0.1.0/modules/Int.hml) | 3 | 3 | `51ac52ff3b5021731f1441d1081873fa3e85952e524da95622105df41167c380` |
| [Std.Int32](../../../libraries/Std-v0.1.0/modules/Int32.hml) | 15 | 14 | `f15d448dfc9f20d06f8c68d13dfe027c21418b617dca0e760373a4356c7e7969` |
| [Std.Json](../../../libraries/Std-v0.1.0/modules/Json.hml) | 13 | 12 | `6e9d0591ff485bea66280ed7e271732a930b1af96bd92f82a9e48e3a757dc2c0` |
| [Std.JsonReader](../../../libraries/Std-v0.1.0/modules/JsonReader.hml) | 21 | 20 | `f1c4afd889ac42c6be251c9268f4f98014b454f736461d90f3e1a86633bb63a9` |
| [Std.List](../../../libraries/Std-v0.1.0/modules/List.hml) | 15 | 15 | `863ebd1bb43d3ea239a67db642f645fe97bd14cdca27df15d7d1a24fc493cca7` |
| [Std.Log](../../../libraries/Std-v0.1.0/modules/Log.hml) | 39 | 36 | `04bb491882363aca2b3ecdc1e352bf76a5c105e5c23679cb2c62c87b293a2be5` |
| [Std.Option](../../../libraries/Std-v0.1.0/modules/Option.hml) | 10 | 9 | `a9bc66d9bf2ee9d3bf455ca3d59b8f88748c64d7c28b65df8832e2705272dda3` |
| [Std.Path](../../../libraries/Std-v0.1.0/modules/Path.hml) | 1 | 1 | `d61e9d345d70087a81c17d16f59ec86d8183de586d6bc206952c6ab5a04d3218` |
| [Std.Random](../../../libraries/Std-v0.1.0/modules/Random.hml) | 5 | 4 | `a586e56450f3cca4531080e96703f3f97c0c96e6410fb773a14f4e481111633e` |
| [Std.Regex](../../../libraries/Std-v0.1.0/modules/Regex.hml) | 2 | 2 | `56a77164f0023d4848d2365ac0671316b4736386a72d9576530236683a1fe3ed` |
| [Std.Result](../../../libraries/Std-v0.1.0/modules/Result.hml) | 34 | 33 | `efb3aae20d55a9d91e7b7d03f65a843918a0b99b01d36dd6a99752745dd16164` |
| [Std.Stdio](../../../libraries/Std-v0.1.0/modules/Stdio.hml) | 6 | 6 | `7326281289a11f0fd3b5088cc50239425f1a562324e57d31e4597d97612e7745` |
| [Std.String](../../../libraries/Std-v0.1.0/modules/String.hml) | 11 | 11 | `7e415981791bbc992c744c1846f6af011ddedc37106269dd3948af40b32f3353` |
| [Std.System](../../../libraries/Std-v0.1.0/modules/System.hml) | 2 | 2 | `c11de4c1cb78144acb2b7d8f80d82b729f6903e8df3180722c04f2472d52f3a7` |
| [Std.Testing](../../../libraries/Std-v0.1.0/modules/Testing.hml) | 3 | 3 | `03d4f3b4193377dd5fb3c7b008bcd32119f5582fab31c2d5ba8b9b353aa6aa97` |
| [Std.Time](../../../libraries/Std-v0.1.0/modules/Time.hml) | 20 | 17 | `1f413011f727f942c04304f58c3ad3c54a951cad6b962bad5a3ea12daa402898` |
| [Std.Word](../../../libraries/Std-v0.1.0/modules/Word.hml) | 4 | 4 | `f6e9ce89ce59d1c6c68196285536a91dc4c87a7c25bfea483c22dc924cc2c414` |
| [Std.Word32](../../../libraries/Std-v0.1.0/modules/Word32.hml) | 16 | 15 | `06bcd2724bf2b6ada385c8fd94323864b93814f84bdb11d33eec3e156b333f0d` |

## What this does and does not establish

- Includes multiple structures in one file, constructors, aliases, effect payload declarations and
  opaque signature filtering. Includes FiberInternal and helper APIs absent from generated docs.
  Structure containers/signature specifications define scoping/filtering, not extra value/type/effect
  rows. Pre-#258 ambient signature leaks are not promised source-owned imports; #258's interface
  exports values/constructors/types/effects, not another signature namespace.
- Confirms each listed value is resolvable with the displayed scheme, not just a grep match.
  Syntax supplies alias/effect declarations; their full resolved expansion is not independently
  certified by an incompatible unit annotation on value names.
- Does not enumerate every ambient/transitive/raw host name accepted by pre-#258 main. Those are
  not promised source-owned API and are not a reason to retain leaked authority. Reconcile the
  resolved source-interface export set after #258 merges, including disabled/minimal profiles.
- Does not establish native error-kind coverage, admission safety, proposed behavior, ABI conformance,
  calibrated performance or independent acceptance. The [checks](checks.md) describe those future
  obligations and [boundaries](boundaries.md) identifies remaining Gate 1 adapter work.
- The new errors/path/update/Option fallback declarations are proposed additions listed in the
  [index](index.md#new-declarations-accompanying-the-changed-rows), not present-day baseline omissions.

## Refresh rule

When source changes, reparse the source-owned scopes and re-resolve affected schemes; reconcile
resolved interfaces rather than adding names by search alone. Review every changed outcome, alias,
private helper and native reference. Refresh this manifest and caller/policy/pin implications.
Do not use this planning snapshot as a second registry or silently generate runtime behavior from it.
