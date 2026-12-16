//! Count the walk itself, not DOM construction, map ordering, delivery or GC.
use super::*;
use crate::builtins::json_decode::decoder_child::isolated;
use std::cell::Cell;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
struct Counts {
    visits: usize,
    advances: usize,
    bytes: usize,
    frames: usize,
    slots: usize,
    peak_frames: usize,
    peak_slots: usize,
    released: usize,
}

thread_local! { static COUNTS: Cell<Counts> = Cell::default(); }

fn record(f: impl FnOnce(&mut Counts)) {
    let mut counts = COUNTS.get();
    f(&mut counts);
    COUNTS.set(counts);
}

pub(super) fn visit() {
    record(|c| c.visits += 1);
}
pub(super) fn advance() {
    record(|c| c.advances += 1);
}
pub(super) fn copy(text: &str) {
    record(|c| c.bytes += text.len());
}

// Track logical child slots while the frame owns the pending output. Its
// lifetime ends on handoff or early return, not when a returned list dies.
pub(super) struct Buffer(usize);
impl Buffer {
    pub(super) fn open(len: usize) -> Self {
        record(|c| {
            c.frames += 1;
            c.slots += len;
            c.peak_frames = c.peak_frames.max(c.frames);
            c.peak_slots = c.peak_slots.max(c.slots);
        });
        Self(len)
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        record(|c| {
            c.frames -= 1;
            c.slots -= self.0;
            c.released += 1;
        });
    }
}

// Each fixture opens all its containers before any closes. Even on the
// selected failures the last advance reaches a leaf; no key allocation fails.
fn expected(visits: usize, bytes: usize, depth: usize, slots: usize) -> Counts {
    Counts {
        visits,
        advances: visits - 1,
        bytes,
        peak_frames: depth,
        peak_slots: slots,
        released: depth,
        ..Counts::default()
    }
}

fn check(dom: &Json, success: Counts, refusal: (usize, Counts)) {
    #[cfg(feature = "builtin-http")]
    {
        COUNTS.set(Counts::default());
        drop(json_value_to_sendable(dom).unwrap());
        assert_eq!(COUNTS.get(), success, "HTTP");
    }
    #[cfg(feature = "builtin-json")]
    {
        COUNTS.set(Counts::default());
        json_to_hiko(dom, &mut Heap::new()).unwrap();
        assert_eq!(COUNTS.get(), success, "Std.Json");
        let mut heap = Heap::new();
        heap.set_max_objects(refusal.0);
        COUNTS.set(Counts::default());
        let err = json_to_hiko(dom, &mut heap).unwrap_err();
        assert!(err.contains("heap limit exceeded"), "{err}");
        assert_eq!(COUNTS.get(), refusal.1, "Std.Json early exit");
    }
    #[cfg(not(feature = "builtin-json"))]
    let _ = refusal;
}

#[test]
fn depth_and_width_growth() {
    isolated("growth", || {
        // Exact shape formulas at every endpoint check both doubling intervals.
        for d in [16, 32, 64, 127] {
            let mut deep = Json::from(7);
            let mut comb = Json::from(7);
            for _ in 0..d {
                deep = Json::Array(vec![deep]);
                comb = Json::Object(serde_json::Map::from_iter([
                    ("a".into(), Json::from("é")),
                    ("b".into(), comb),
                    ("c".into(), Json::Null),
                ]));
            }
            // Deny the leaf. The comb has already built a key, string,
            // constructor and pair for a, and the pending key for b per level.
            let chain = expected(d + 1, 0, d, d);
            check(&deep, chain, (0, chain));
            check(
                &comb,
                expected(3 * d + 1, 5 * d, d, 3 * d),
                (5 * d, expected(2 * d + 1, 4 * d, d, 3 * d)),
            );
        }
        for n in [256, 512, 1024] {
            let k = n / 2;
            let wide = Json::Array(vec![Json::Null; n]);
            check(
                &wide,
                expected(n + 1, 0, 1, n),
                (k, expected(k + 2, 0, 1, n)),
            );
            let prefix = "x".repeat(128);
            let map = Json::Object(
                (0..n)
                    .map(|i| (format!("{prefix}{i:04}"), Json::from("é")))
                    .collect(),
            );
            // 132 key bytes + 2 UTF-8 bytes per entry. Deny the constructor
            // after copying both strings in the next entry.
            check(
                &map,
                expected(n + 1, 134 * n, 1, n),
                (4 * k + 2, expected(k + 2, 134 * (k + 1), 1, n)),
            );
        }
    });
}
