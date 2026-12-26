use std::process::Command;
const CLI: &str = env!("CARGO_BIN_EXE_hiko-cli");

#[test]
fn usage_never_succeeds() {
    let o = Command::new(CLI)
        .args(["bench", "--workers", "2"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty());
}

#[cfg(feature = "cli-hash")]
#[test]
fn scalar_contract_or_explicit_refusal() {
    use hiko_vm::vm::bench;
    use serde_json::{Value, json};
    use std::fs;
    let path = std::env::temp_dir().join(format!("hiko-s1-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let command = || {
        let mut cmd = Command::new(CLI);
        cmd.current_dir(&path)
            .args(["bench", "plan", "slot", "fixture"]);
        cmd
    };
    let run = |plan: &str, slot: &str, source: &str| {
        for (file, bytes) in [("plan", plan), ("slot", slot), ("fixture", source)] {
            fs::write(path.join(file), bytes).unwrap();
        }
        command().output().unwrap()
    };
    let refuse = |o: std::process::Output, reason: &str| {
        assert_eq!(o.status.code(), Some(2), "{o:?}");
        assert!(
            o.stdout.is_empty() && o.stderr.starts_with(reason.as_bytes()),
            "{o:?}"
        );
    };
    let plan = r#"{"experiment":"e1","sizes":[0,10,100,1000],"warmups":2,"repeats":3}"#;
    let metrics = cfg!(feature = "heap-metrics");
    let register = cfg!(feature = "register-vm");
    let mut slot: Value = serde_json::from_str(if metrics {
        include_str!("fixtures/bench-counters.json")
    } else {
        include_str!("fixtures/bench-time.json")
    })
    .unwrap();
    slot.as_object_mut().unwrap().retain(|k, _| {
        matches!(
            k.as_str(),
            "mode"
                | "attempt"
                | "pair"
                | "side"
                | "order"
                | "nonce"
                | "runner_hash"
                | "host_id"
                | "build"
        )
    });
    slot["build"]["vm"] = json!(if register {
        "register-enabled"
    } else {
        "stack"
    });
    slot["build"]["binary_hash"] = json!(format!(
        "blake3:{}",
        hiko_common::blake3_hex(&fs::read(CLI).unwrap())
    ));
    let text = slot.to_string();
    for key in [
        "x".repeat(100_000),
        "hello\nextra diagnostic\tend\x1b".into(),
    ] {
        let o = run(&json!({(key): 0}).to_string(), &text, "");
        assert!(o.stderr.len() < 128);
        let line = o.stderr.strip_suffix(b"\n").unwrap();
        assert!(!line.iter().any(u8::is_ascii_control));
        refuse(o, "INVALID_JSON:");
    }
    for invalid in [
        plan.replace(r#""sizes""#, r#""s\u0069zes":[],"sizes""#),
        plan.replace(r#""sizes""#, r#""extra":true,"sizes""#),
        format!("{plan} {{}}"),
        "[]".into(),
    ] {
        refuse(run(&invalid, &text, ""), "INVALID_JSON");
    }
    refuse(run(&" ".repeat(1048577), &text, ""), "INPUT_LIMIT");
    refuse(
        run(plan, &text.replace(r#""vm""#, r#""vm":"stack","vm""#), ""),
        "INVALID_JSON",
    );
    let mut missing = slot.clone();
    missing.as_object_mut().unwrap().remove("pair");
    refuse(run(plan, &missing.to_string(), ""), "INVALID_JSON");
    let source = include_str!("../../../tests/calls/local_tuple.hml");
    assert_eq!(source, bench::FIXTURE, "S1 client drift");
    let output = run(plan, &text, source);
    if bench::OPCODES || register != bench::REGISTER || metrics != bench::METRICS {
        refuse(output, "FEATURE_MISMATCH");
    } else if cfg!(debug_assertions) {
        refuse(output, "PROFILE_MISMATCH");
    } else {
        assert!(output.status.success(), "{output:?}");
        let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(doc["complete"], true);
        assert_eq!(doc["version"], 1);
        assert_eq!(doc["rows"].as_array().unwrap().len(), 4);
        for (row, n) in doc["rows"]
            .as_array()
            .unwrap()
            .iter()
            .zip([0, 10, 100, 1000])
        {
            for k in ["size", "expected", "preflight"] {
                assert_eq!(row[k], n);
            }
            if metrics {
                assert_eq!(row["warmup_observed"], json!([]));
                assert_eq!(row["observed"], json!([n]));
                assert!(row["elapsed"].is_null());
                let c = &row["counters"];
                assert_eq!(c["host"], 0);
                assert!(c["vm"].as_u64().unwrap() > 0);
                assert!(
                    c["entry_bytes"].as_u64().unwrap() <= c["phase_peak_bytes"].as_u64().unwrap()
                );
                assert!(
                    c["phase_peak_bytes"].as_u64().unwrap()
                        <= c["lifetime_peak_bytes"].as_u64().unwrap()
                );
            } else {
                assert_eq!(row["warmup_observed"], json!([n, n]));
                assert_eq!(row["observed"], json!([n, n, n]));
                assert!(row["counters"].is_null());
                let samples = row["elapsed"].as_array().unwrap();
                assert_eq!(samples.len(), 3);
                assert!(samples.iter().all(|v| v.as_u64().unwrap() > 0));
            }
        }
        let output_failure = |stdout: std::process::Stdio| {
            let o = command().stdout(stdout).output().unwrap();
            assert_eq!(o.status.code(), Some(1), "{o:?}");
            assert!(o.stderr.starts_with(b"OUTPUT:"), "{o:?}");
        };
        let sink = path.join("sink");
        fs::write(&sink, []).unwrap();
        output_failure(fs::File::open(&sink).unwrap().into());
        assert_eq!(fs::metadata(sink).unwrap().len(), 0);
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        output_failure(writer.into());
        refuse(run(plan, &text, "val benchThunk = 0"), "FIXTURE_MISMATCH");
        slot["build"]["binary_hash"] = json!(format!("blake3:{}", "0".repeat(64)));
        refuse(run(plan, &slot.to_string(), source), "BINARY_MISMATCH");
    }
    fs::remove_dir_all(path).unwrap();
}
