use super::*;

fn hash(c: char) -> String {
    format!("blake3:{}", c.to_string().repeat(64))
}

#[test]
fn frozen_s1_goldens() {
    let plan = Plan {
        experiment: "e1".into(),
        sizes: vec![Natural(10)],
        warmups: Natural(2),
        repeats: Natural(3),
    };
    for (time, golden) in [
        (true, include_str!("../../tests/fixtures/bench-time.json")),
        (
            false,
            include_str!("../../tests/fixtures/bench-counters.json"),
        ),
    ] {
        let a: Value = serde_json::from_str(golden).unwrap();
        for side in ["A", "B"] {
            let mut expected = a.clone();
            if side == "B" {
                expected["side"] = json!(side);
                expected["nonce"] = json!(a["nonce"].as_str().unwrap().replace("-A-", "-B-"));
                expected["build"]["revision"] = json!("d".repeat(40));
                expected["build"]["binary_hash"] = json!(hash(if time { 'e' } else { 'f' }));
                if time {
                    expected["rows"][0]["elapsed"] = json!([96, 88, 104]);
                }
            }
            let mut raw = expected.clone();
            raw.as_object_mut().unwrap().retain(|k, _| {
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
            let slot: Slot = object(raw.to_string().as_bytes()).unwrap();
            let mut elapsed = if side == "A" {
                [120, 110, 130]
            } else {
                [96, 88, 104]
            }
            .into_iter();
            let (w, r) = plan.schedule(&slot);
            let result = row(10, w, r, time, |measure| {
                Ok((
                    10,
                    if !measure {
                        Reading::Untimed
                    } else if time {
                        Reading::Elapsed(elapsed.next().unwrap())
                    } else {
                        Reading::Counts(Counters {
                            vm: 8,
                            host: 0,
                            allocations: 1,
                            entry_bytes: 20,
                            phase_peak_bytes: 87,
                            lifetime_peak_bytes: 96,
                        })
                    },
                ))
            })
            .unwrap();
            let hashes = Hashes {
                plan: hash('1'),
                policy: hash('7'),
                fixture: hash('8'),
                inputs: hash('9'),
                oracle: hash('a'),
            };
            assert_eq!(document(&plan, &slot, hashes, vec![result]), expected);
        }
    }
}

#[test]
fn stop_on_wrong_preflight_warmup_or_last_result() {
    for fault in 0..6 {
        let mut i = 0;
        let err = row(10, 2, 3, true, |measure| {
            let wrong = i == fault;
            i += 1;
            Ok((
                if wrong { 11 } else { 10 },
                if measure {
                    Reading::Elapsed(5)
                } else {
                    Reading::Untimed
                },
            ))
        });
        assert!(err.err().unwrap().starts_with("ORACLE_MISMATCH"));
        assert_eq!(i, fault + 1);
    }
    for ns in [0, MAX + 1] {
        assert!(row(0, 0, 1, true, |_| Ok((0, Reading::Elapsed(ns)))).is_err());
    }
    assert!(row(0, 0, 1, false, |_| Ok((0, Reading::Untimed))).is_err());
}

#[test]
fn reservation_and_plan_bounds() {
    assert!(reserve(32, 112).is_ok());
    assert!(reserve(1, 4096).is_ok());
    assert!(reserve(1, 4097).is_err());
    assert!(reserve(u64::MAX, 2).is_err());
    let check = |sizes: &str, w: u64, r: u64| {
        let s = format!(r#"{{"experiment":"e","sizes":{sizes},"warmups":{w},"repeats":{r}}}"#);
        object::<Plan>(s.as_bytes()).and_then(|p| p.validate())
    };
    assert!(check("[-0,1]", 0, 1).is_ok());
    assert!(check(&format!("{:?}", (0..32).collect::<Vec<_>>()), 10, 101).is_ok());
    assert!(check(&format!("{:?}", (0..33).collect::<Vec<_>>()), 10, 101).is_err());
    for sizes in [
        "[]",
        "[-1]",
        "[1,0]",
        "[1,1]",
        "[0.0]",
        "[-0.0]",
        "[1e0]",
        "[1000001]",
        "[9007199254740992]",
    ] {
        assert!(check(sizes, 0, 1).is_err(), "{sizes}");
    }
    for (w, r) in [(11, 1), (0, 0), (0, 102)] {
        assert!(check("[0]", w, r).is_err());
    }
}
