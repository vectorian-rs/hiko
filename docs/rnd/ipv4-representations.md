# IPv4 in Hiko: constructor, module or packed value?

**Experiment on `7440ed8`, not a networking API proposal.** [Integer ranges](integer-ranges.md)
would constrain the inputs. They would not choose the syntax, in-memory representation or wire
encoding of an address.

## What the syntax means

This already runs in Hiko:

```sml
type Octet = Int
datatype Ipv4 = Ipv4 of Octet * Octet * Octet * Octet
type Endpoint = {address : Ipv4, port : Int}
val server : Endpoint = {address = Ipv4 (192, 168, 1, 10), port = 443}
```

`address =` initializes a [record field](../language/definition.md#closed-records).
`Ipv4` is a user-defined constructor applied to a four-tuple, not a special IP literal. The
constructor distinguishes an address from `Rgba` with the same payload. The alias `Octet = Int`
does **not** prevent `Ipv4 (192, 168, 1, 256)`. Both versions passed `hiko-cli run --strict
--policy core` on this revision. Today, hide construction and validate inputs for a public API.
Under the range proposal, replacing the alias with `type Octet = Int range 0 .. 255` would reject
256 at the literal. Parsed integers would still need validation.

### Related idioms

| Language | Example | Meaning |
|---|---|---|
| [Standard ML](https://www.cs.cornell.edu/courses/cs312/2008sp/lectures/lec04.html) | `datatype ipv4 = Ipv4 of int * int * int * int` then `Ipv4 (192, 168, 1, 10)` | One constructor with a product argument. The [Basis](https://smlfamily.github.io/Basis/net-host-db.html) also offers `NetHostDB.fromString "192.168.1.10"` returning an option. |
| [OCaml](https://dev.realworldocaml.org/variants.html) | `type ipv4 = Ipv4 of int * int * int * int` then `Ipv4 (192, 168, 1, 10)` | A four-argument constructor, distinct from `Ipv4 of (int * int * int * int)` taking one tuple. Similar spelling does not imply the same layout. |
| [F#](https://learn.microsoft.com/en-us/dotnet/fsharp/language-reference/discriminated-unions) | `type Ipv4 = Ipv4 of byte * byte * byte * byte` then `Ipv4 (192uy, 168uy, 1uy, 10uy)` | A discriminated union case with four byte fields. |
| [Erlang/OTP](https://www.erlang.org/doc/apps/kernel/inet.html) | `{192,168,1,10}` | The `inet` IPv4 tuple. `<<192,168,1,10>>` is a different value: a [binary](https://www.erlang.org/doc/system/bit_syntax.html) of four bytes. |

A library can also expose `Ipv4.make 192 168 1 10` and hide its type behind an
[opaque signature](../language/modules.md#ascription-semantics). This resembles OCaml's
[Ipaddr.V4.make](https://mirage.github.io/ocaml-ipaddr/ipaddr/Ipaddr/V4/index.html), but that
function uses the low bytes of its arguments. Do **not** silently truncate invalid input in Hiko.
Prefer a checked constructor for raw Ints, or a total constructor for already validated octets.
Expose component accessors if clients need them. Hiding the representation gives up direct
constructor patterns but permits changing the implementation without rewriting client patterns.

## A membership probe on current Hiko

Count matches in `192.168.1.0/24` among `192.168.(i mod 4).(i mod 256)` for `i = n` down to 1.
The stream loop constructs and tests each address. The scan loop traverses a list built during
setup, so the [probe](../architecture/call-paths.md#tools) subtracts construction. The packed
version encodes four **known-valid** components as a nonnegative Int, most significant first.
Dividing by 256 discards the low octet; `12625921` is `192 * 65536 + 168 * 256 + 1`.
This is arithmetic on an Int, not a promise of four bytes of VM storage.

The table transcribes `growth` output. Both intervals, 256..512 and 512..1024, gave the same
numbers. Work is VM instructions plus GC charges; allocations count GC objects, not bytes.

| Representation | Stream work/elem | Stream allocs/elem | Scan work/elem | Scan allocs/elem |
|---|---:|---:|---:|---:|
| Four-tuple | 53.75 | 1.00 | 39.75 | 0.00 |
| `Ipv4` of four-tuple | 67.75 | 2.00 | 49.75 | 0.00 |
| Record with field projections | 40.75 | 1.00 | 26.75 | 0.00 |
| Opaque module, packed Int | 41.75 | 0.00 | 19.75 | 0.00 |

The packed version used the least work in the scan, but the record used slightly less work in
the stream. All scans allocated zero objects per element. These are **whole loops**, including
the choice of projections, matching and arithmetic, not an isolated cost for a constructor.
They do not measure elapsed time, validation, parsing, packet I/O, arbitrary prefixes or IPv6.
No range implementation was involved. Before choosing a default for a real workload, benchmark
release builds with the same validation, mixed prefixes, address reuse and field extraction;
report throughput and memory alongside work and allocations. An IPv6 address cannot fit in one Int.

## Reproduce

From the repository root, save one representation followed by one loop in `ip.hml`. For the
opaque version only, qualify `make` and `hit` in the loop as `Ipv4.make` and `Ipv4.hit`.
Repeat for each pair.

```sh
cargo +1.99.1 build --locked -p hiko-cli --features heap-metrics
target/debug/hiko-cli probe --config hiko.toml --policy benchmark --sizes 256,512,1024 ip.hml
```

For a separate correctness check with Std installed, prepend `import Std.Testing` and append
`val _ = Testing.equal (probe (setup 1024)) 256 "matches"`. Run `target/debug/hiko-cli run
--strict --policy core ip.hml`. Keep assertions out of the measured files. All eight combinations
returned 0, 1, 1, 1, 64, 128 and 256 matches for sizes 0, 1, 2, 4, 256, 512 and 1024 respectively.

### Representations

```sml
fun make a b c d = (a, b, c, d)
fun hit (a, b, c, _) = a = 192 andalso b = 168 andalso c = 1
```

```sml
datatype Ipv4 = Ipv4 of Int * Int * Int * Int
fun make a b c d = Ipv4 (a, b, c, d)
fun hit (Ipv4 (a, b, c, _)) = a = 192 andalso b = 168 andalso c = 1
```

```sml
type Addr = {a : Int, b : Int, c : Int, d : Int}
fun make a b c d = {a = a, b = b, c = c, d = d}
fun hit (ip : Addr) = ip.a = 192 andalso ip.b = 168 andalso ip.c = 1
```

```sml
signature IPV4 = sig
  type T
  val make : Int -> Int -> Int -> Int -> T
  val hit : T -> Bool
end
structure Ipv4 :> IPV4 = struct
  type T = Int
  fun make a b c d = ((a * 256 + b) * 256 + c) * 256 + d
  fun hit ip = ip / 256 = 12625921
end
```

### Stream loop

```sml
fun addr i = make 192 168 (i mod 4) (i mod 256)
fun loop i acc =
  if i = 0 then acc
  else loop (i - 1) (if hit (addr i) then acc + 1 else acc)
fun setup n = n
fun probe n = loop n 0
```

### Scan loop

```sml
fun addr i = make 192 168 (i mod 4) (i mod 256)
fun build i xs = if i = 0 then xs else build (i - 1) (addr i :: xs)
fun count xs acc =
  case xs of
      [] => acc
    | ip :: rest => count rest (if hit ip then acc + 1 else acc)
fun setup n = build n []
fun probe xs = count xs 0
```
