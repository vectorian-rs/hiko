//! A stack overflow aborts the process. Keep this in its own test binary.
#![cfg(feature = "json")]
use hiko_std_native::json::decode;

#[test]
fn parser_order_and_depth() {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            for (start, end) in [("[", "]"), (r#"{"x":"#, "}")] {
                let nested = |n| format!("{}0{}", start.repeat(n), end.repeat(n));
                assert!(decode(&nested(127)).unwrap().is_ok());
                assert!(decode(&nested(128)).is_err());
                assert!(decode(&format!("[?,{}]", nested(128))).unwrap().is_err());
                assert!(decode(&format!("{}?", start.repeat(128))).is_err());
                let deep = nested(126);
                assert!(decode(&format!("[{deep},")).unwrap().is_err());
                assert_eq!(
                    decode(&format!(r#"{{"x":{deep},"x":7}}"#))
                        .unwrap()
                        .unwrap()["x"],
                    7
                );
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
