//! S1 producer. Nothing is written until every execution has been checked.
use hiko_vm::vm::bench::{self, Counters, LocalTuple, Reading};
use serde::{Deserialize, Deserializer, Serialize, de::Error};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    process,
};

const MIB: u64 = 1 << 20;
const MAX: u64 = (1 << 53) - 1;

fn digest(bytes: &[u8]) -> String {
    format!("blake3:{}", hiko_common::blake3_hex(bytes))
}

fn read(path: &Path, label: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("INPUT: {label}: {e}"))?;
    if bytes.len() as u64 > max {
        return Err(format!("INPUT_LIMIT: {label} exceeds {max} bytes"));
    }
    Ok(bytes)
}

// serde also accepts positional arrays for structs. Require objects on the wire.
fn object<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, String> {
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err("INVALID_JSON: expected object".into());
    }
    // Serde's full message can contain arbitrary decoded keys and values.
    serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "INVALID_JSON: {:?} at line {} column {}",
            e.classify(),
            e.line(),
            e.column()
        )
    })
}

// Preserve -0 without admitting -0.0, exponents or rounded floats.
#[derive(Clone, Copy, Serialize)]
struct Natural(u64);
impl<'de> Deserialize<'de> for Natural {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        i128::deserialize(d)?
            .try_into()
            .ok()
            .filter(|n| *n <= MAX)
            .map(Self)
            .ok_or_else(|| D::Error::custom("expected safe nonnegative integer"))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    experiment: String,
    #[serde(deserialize_with = "sizes")]
    sizes: Vec<Natural>,
    warmups: Natural,
    repeats: Natural,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Build {
    revision: String,
    binary_hash: String,
    rustc: String,
    target: String,
    profile: String,
    vm: String,
    features_hash: String,
    flags_hash: String,
    lock_hash: String,
}
fn build<'de, D: Deserializer<'de>>(d: D) -> Result<Build, D::Error> {
    struct Object;
    impl<'de> serde::de::Visitor<'de> for Object {
        type Value = Build;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("build object")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Build, A::Error> {
            Build::deserialize(serde::de::value::MapAccessDeserializer::new(map))
        }
    }
    d.deserialize_map(Object)
}

fn sizes<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Natural>, D::Error> {
    struct Sizes;
    impl<'de> serde::de::Visitor<'de> for Sizes {
        type Value = Vec<Natural>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("1..32 sizes")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut values = Vec::new();
            while let Some(n) = seq.next_element()? {
                if values.len() == 32 {
                    return Err(A::Error::custom("at most 32 sizes"));
                }
                values.push(n);
            }
            Ok(values)
        }
    }
    d.deserialize_seq(Sizes)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Slot {
    mode: String,
    attempt: u64,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pair: Option<u64>,
    side: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    order: Option<String>,
    nonce: String,
    runner_hash: String,
    host_id: String,
    #[serde(deserialize_with = "build")]
    build: Build,
}

fn reserve(sizes: u64, per_size: u64) -> Result<(), String> {
    match sizes.checked_mul(per_size) {
        Some(1..=4096) => Ok(()),
        _ => Err("START_LIMIT: at most 4096 VM starts".into()),
    }
}

fn id(s: &str) -> bool {
    (1..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Plan {
    fn schedule(&self, slot: &Slot) -> (u64, u64) {
        if slot.mode == "time" {
            (self.warmups.0, self.repeats.0)
        } else {
            (0, 1)
        }
    }

    fn validate(&self) -> Result<(), String> {
        if !id(&self.experiment)
            || !(1..=32).contains(&self.sizes.len())
            || self.sizes.iter().any(|n| n.0 > bench::MAX_SIZE)
            || !self.sizes.is_sorted_by(|a, b| a.0 < b.0)
            || self.warmups.0 > 10
            || !(1..=101).contains(&self.repeats.0)
        {
            return Err(
                "INVALID_PLAN: check experiment, ordered sizes, warmups and repeats".into(),
            );
        }
        Ok(())
    }
}

impl Slot {
    fn validate(&self) -> Result<(), String> {
        let b = &self.build;
        let hashes = [
            &self.runner_hash,
            &b.binary_hash,
            &b.features_hash,
            &b.flags_hash,
            &b.lock_hash,
        ];
        if ![&self.nonce, &self.host_id, &b.rustc, &b.target]
            .into_iter()
            .all(|s| id(s))
            || !hex(&b.revision, 40)
            || !hashes
                .iter()
                .all(|s| s.strip_prefix("blake3:").is_some_and(|h| hex(h, 64)))
        {
            return Err("INVALID_IDENTITY: check identifiers, revision and blake3 hashes".into());
        }
        if !(1..=MAX).contains(&self.attempt)
            || !matches!(self.side.as_str(), "A" | "B")
            || !matches!(
                (self.mode.as_str(), self.pair, self.order.as_deref()),
                ("time", Some(1..=MAX), Some("AB" | "BA")) | ("counters", None, None)
            )
        {
            return Err("INVALID_SLOT: check mode, attempt, side, pair and order".into());
        }
        let engine = if bench::REGISTER {
            "register-enabled"
        } else {
            "stack"
        };
        if bench::OPCODES
            || cfg!(feature = "opcode-stats")
            || bench::REGISTER != cfg!(feature = "register-vm")
            || b.vm != engine
            || bench::METRICS != cfg!(feature = "heap-metrics")
            || bench::METRICS != (self.mode == "counters")
        {
            return Err("FEATURE_MISMATCH: use matching CLI and VM engine, heap-metrics only for counters, no opcode-stats".into());
        }
        if cfg!(debug_assertions) || b.profile != "release" {
            return Err("PROFILE_MISMATCH: build with --release".into());
        }
        let exe = std::env::current_exe().map_err(|e| format!("BINARY: {e}"))?;
        if digest(&read(&exe, "executable", 256 * MIB)?) != b.binary_hash {
            return Err("BINARY_MISMATCH: supply the running executable hash".into());
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct Row {
    size: u64,
    expected: u64,
    preflight: u64,
    warmup_observed: Vec<u64>,
    observed: Vec<u64>,
    elapsed: Option<Vec<u64>>,
    counters: Option<Counters>,
}

fn row(
    size: u64,
    warmups: u64,
    repeats: u64,
    time: bool,
    mut execute: impl FnMut(bool) -> Result<(i64, Reading), String>,
) -> Result<Row, String> {
    let mut checked = |stage: &str, index: u64, measure| {
        let (answer, reading) =
            execute(measure).map_err(|e| format!("EXECUTION: size {size} {stage} {index}: {e}"))?;
        if answer != size as i64 {
            return Err(format!(
                "ORACLE_MISMATCH: size {size} {stage} {index}: got {answer}"
            ));
        }
        Ok((answer as u64, reading))
    };
    let preflight = checked("preflight", 0, false)?.0;
    let mut r = Row {
        size,
        expected: size,
        preflight,
        warmup_observed: vec![],
        observed: vec![],
        elapsed: time.then(Vec::new),
        counters: None,
    };
    for i in 0..warmups {
        r.warmup_observed.push(checked("warmup", i, false)?.0);
    }
    for i in 0..repeats {
        let (answer, reading) = checked("sample", i, true)?;
        r.observed.push(answer);
        match (&mut r.elapsed, reading) {
            (Some(ns), Reading::Elapsed(n @ 1..=MAX)) => ns.push(n),
            (None, Reading::Counts(c))
                if [c.vm, c.host, c.allocations, c.lifetime_peak_bytes as u64]
                    .into_iter()
                    .all(|n| n <= MAX)
                    && c.entry_bytes <= c.phase_peak_bytes
                    && c.phase_peak_bytes <= c.lifetime_peak_bytes =>
            {
                r.counters = Some(c)
            }
            _ => {
                return Err(
                    "INVALID_READING: missing, incompatible or out-of-range measurement".into(),
                );
            }
        }
    }
    Ok(r)
}

struct Hashes {
    plan: String,
    policy: String,
    fixture: String,
    inputs: String,
    oracle: String,
}

fn document(plan: &Plan, slot: &Slot, hashes: Hashes, rows: Vec<Row>) -> Value {
    let (warmups, repeats) = plan.schedule(slot);
    json!({
        "schema":"hiko.bench", "version":1, "complete":true,
        "mode":slot.mode, "experiment":plan.experiment, "attempt":slot.attempt,
        "pair":slot.pair, "side":slot.side, "order":slot.order, "nonce":slot.nonce,
        "plan_hash":hashes.plan, "runner_hash":slot.runner_hash,
        "host_id":slot.host_id, "build":slot.build,
        "policy":{"name":"bench-pure", "hash":hashes.policy},
        "workload":{
            "id":"local_tuple", "domain":"Int", "fixture_hash":hashes.fixture,
            "inputs_hash":hashes.inputs, "oracle_hash":hashes.oracle,
            "seed":0, "sizes":plan.sizes
        },
        "protocol":{"warmups":warmups, "repeats":repeats, "iterations":1, "gc":"fresh-rooted-gc-v1"},
        "units":{
            "elapsed":"ns/batch", "vm":"fuel/batch", "host":"charged_units/batch",
            "allocations":"gc_objects/batch", "peak":"estimated_retained_bytes"
        },
        "rows":rows
    })
}

fn write_document(bytes: &[u8]) -> std::io::Result<()> {
    // Stdout masks EBADF. A File on a duplicate reports write failures without
    // taking ownership of the process's stdout.
    #[cfg(unix)]
    let mut out = {
        use std::os::fd::AsFd;
        File::from(std::io::stdout().as_fd().try_clone_to_owned()?)
    };
    #[cfg(windows)]
    let mut out = {
        use std::os::windows::io::AsHandle;
        File::from(std::io::stdout().as_handle().try_clone_to_owned()?)
    };
    #[cfg(not(any(unix, windows)))]
    let mut out = std::io::stdout().lock();
    out.write_all(bytes)?;
    out.flush()
}

fn run(args: &[String]) -> Result<(), (i32, String)> {
    let config = |s| (2, s);
    let failure = |s| (1, s);
    let [plan, slot, path] = args else {
        return Err(config(
            "USAGE: hiko bench <plan.json> <slot.json> <local_tuple.hml>".into(),
        ));
    };
    let bytes = read(plan.as_ref(), "plan", MIB).map_err(config)?;
    let plan: Plan = object(&bytes).map_err(config)?;
    plan.validate().map_err(config)?;
    let slot: Slot = object(&read(slot.as_ref(), "slot", MIB).map_err(config)?).map_err(config)?;
    slot.validate().map_err(config)?;
    if read(path.as_ref(), "fixture", MIB).map_err(config)? != bench::FIXTURE.as_bytes() {
        return Err(config(
            "FIXTURE_MISMATCH: use tests/calls/local_tuple.hml from this build".into(),
        ));
    }
    let time = slot.mode == "time";
    let (warmups, repeats) = plan.schedule(&slot);
    reserve(plan.sizes.len() as u64, 1 + warmups + repeats).map_err(config)?;
    let mut rows = Vec::new();
    for &Natural(size) in &plan.sizes {
        let program = LocalTuple::compile(size).map_err(|e| failure(format!("COMPILE: {e}")))?;
        rows.push(
            row(size, warmups, repeats, time, |measure| {
                program.execute(measure)
            })
            .map_err(failure)?,
        );
    }
    let inputs = digest(json!(plan.sizes).to_string().as_bytes());
    let result = document(
        &plan,
        &slot,
        Hashes {
            plan: digest(&bytes),
            policy: digest(bench::POLICY.as_bytes()),
            fixture: digest(bench::FIXTURE.as_bytes()),
            oracle: inputs.clone(),
            inputs,
        },
        rows,
    );
    let mut output = result.to_string();
    output.push('\n');
    if output.len() as u64 > MIB {
        return Err(failure("OUTPUT_LIMIT: document exceeds 1 MiB".into()));
    }
    write_document(output.as_bytes()).map_err(|e| failure(format!("OUTPUT: {e}")))
}

#[cfg(test)]
mod tests;

pub(super) fn command(args: &[String]) {
    if let Err((exit, message)) = run(args) {
        eprintln!("{message}");
        process::exit(exit);
    }
}
