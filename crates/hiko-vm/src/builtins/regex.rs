use super::*;
use std::mem::size_of;

// Host work in opcode-equivalents, from the host_work_calibration example
// (docs/builtins/accounting-matrix.md#calibration). Charge as if compiling
// on every call: the fixed part covers a short pattern (a literal compiles
// in about 700 units, a character class in about 2,800), and longer patterns
// pay per KiB. The text costs little to scan; `regex_replace` also builds
// its output.
const REGEX_HOST_WORK: u64 = 1_500;
const REGEX_PATTERN_PER_KIB_HOST_WORK: u64 = 11_500;
const REGEX_MATCH_PER_KIB_HOST_WORK: u64 = 2;
const REGEX_REPLACE_PER_KIB_HOST_WORK: u64 = 130;

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[
        ("regex_match", regex_match as BuiltinFn),
        ("regex_replace", regex_replace),
    ]
}

fn regex_work(per_kib: u64, text: &str, pattern: &str) -> u64 {
    host_work(REGEX_HOST_WORK, per_kib, text.len()).saturating_add(host_work(
        0,
        REGEX_PATTERN_PER_KIB_HOST_WORK,
        pattern.len(),
    ))
}

pub(super) fn regex_match(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let (s, pattern) = string_pair(args, heap, "regex_match")?;
    charge(
        heap,
        "regex_match",
        regex_work(REGEX_MATCH_PER_KIB_HOST_WORK, &s, &pattern),
    )?;
    let result = heap.regex_cache().matches(&s, &pattern)?;
    crate::outcome::alloc(heap, result.map(Value::Bool))
}

pub(super) fn regex_replace(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let expected = || "regex_replace: expected (String, String, String)".to_string();
    let fields = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::Tuple(t) if t.len() >= 3 => [t[0], t[1], t[2]],
            _ => return Err(expected()),
        },
        _ => return Err(expected()),
    };
    let [s, pattern, replacement] = fields.map(|v| extract_string_arg(&[v], heap, "regex_replace"));
    let (s, pattern, replacement) = (s?, pattern?, replacement?);
    charge(
        heap,
        "regex_replace",
        regex_work(REGEX_REPLACE_PER_KIB_HOST_WORK, &s, &pattern),
    )?;
    use hiko_builtin_meta::RegexError;
    let replaced = match heap.regex_cache().replace(&s, &pattern, &replacement)? {
        Ok(text) => text,
        Err(e) => return crate::outcome::alloc(heap, Err(e)),
    };
    let output_len = replaced.len();
    heap.ensure_can_allocate_bytes(size_of::<HeapObject>().saturating_add(output_len))
        .map_err(|e| format!("regex_replace: {e}"))?;
    let result = heap_alloc(heap, HeapObject::String(replaced.into_owned().into()))?;
    crate::outcome::alloc(heap, Ok::<_, RegexError>(result))
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::*;
    use super::*;

    #[test]
    fn regex_match_basic_true() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "hello world");
        let pat = string_arg(&mut heap, r"hello \w+");
        let arg = tuple2(&mut heap, s, pat);
        let result = success(regex_match(&[arg], &mut heap).unwrap(), &heap);
        assert_bool(result, true);
    }

    #[test]
    fn regex_match_basic_false() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "hello world");
        let pat = string_arg(&mut heap, r"^\d+$");
        let arg = tuple2(&mut heap, s, pat);
        let result = success(regex_match(&[arg], &mut heap).unwrap(), &heap);
        assert_bool(result, false);
    }

    #[test]
    fn regex_match_respects_host_work_limit() {
        let mut heap = Heap::new();
        heap.set_max_host_work(REGEX_HOST_WORK - 1);
        let s = string_arg(&mut heap, "hello world");
        let pat = string_arg(&mut heap, r"hello \w+");
        let arg = tuple2(&mut heap, s, pat);
        let result = regex_match(&[arg], &mut heap);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("host work budget exceeded"));
    }

    #[test]
    fn regex_match_charges_host_work() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "hello world");
        let pat = string_arg(&mut heap, r"hello \w+");
        let arg = tuple2(&mut heap, s, pat);
        regex_match(&[arg], &mut heap).unwrap();
        assert!(heap.host_work_used() >= REGEX_HOST_WORK);
    }

    #[test]
    fn regex_match_partial() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "abc123def");
        let pat = string_arg(&mut heap, r"\d+");
        let arg = tuple2(&mut heap, s, pat);
        let result = success(regex_match(&[arg], &mut heap).unwrap(), &heap);
        assert_bool(result, true);
    }

    #[test]
    fn regex_match_empty_string() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "");
        let pat = string_arg(&mut heap, r"^$");
        let arg = tuple2(&mut heap, s, pat);
        let result = success(regex_match(&[arg], &mut heap).unwrap(), &heap);
        assert_bool(result, true);
    }

    #[test]
    fn regex_match_invalid_pattern() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "hello");
        let pat = string_arg(&mut heap, r"[invalid");
        let arg = tuple2(&mut heap, s, pat);
        failure(regex_match(&[arg], &mut heap).unwrap(), &heap, 0);
    }

    #[test]
    fn nesting_refusals_are_terminal_for_both_operations() {
        let mut heap = Heap::new();
        let text = string_arg(&mut heap, "x");
        let pattern = format!("{}x{}", "(".repeat(300), ")".repeat(300));
        let pat = string_arg(&mut heap, &pattern);
        let pair = tuple2(&mut heap, text, pat);
        let triple = tuple3(&mut heap, text, pat, text);
        assert!(regex_match(&[pair], &mut heap).is_err());
        assert!(regex_replace(&[triple], &mut heap).is_err());
    }

    #[test]
    fn regex_match_type_error() {
        let mut heap = Heap::new();
        let result = regex_match(&[Value::Int(42)], &mut heap);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("expected"));
    }

    #[test]
    fn regex_replace_basic() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "hello 123 world 456");
        let pat = string_arg(&mut heap, r"\d+");
        let rep = string_arg(&mut heap, "NUM");
        let arg = tuple3(&mut heap, s, pat, rep);
        let result = success(regex_replace(&[arg], &mut heap).unwrap(), &heap);
        assert_eq!(heap_string(result, &heap), "hello NUM world NUM");
    }

    #[test]
    fn regex_replace_no_match() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "hello");
        let pat = string_arg(&mut heap, r"\d+");
        let rep = string_arg(&mut heap, "X");
        let arg = tuple3(&mut heap, s, pat, rep);
        let result = success(regex_replace(&[arg], &mut heap).unwrap(), &heap);
        assert_eq!(heap_string(result, &heap), "hello");
    }

    #[test]
    fn regex_replace_with_capture_group() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "foo bar baz");
        let pat = string_arg(&mut heap, r"(\w+)");
        let rep = string_arg(&mut heap, "[$1]");
        let arg = tuple3(&mut heap, s, pat, rep);
        let result = success(regex_replace(&[arg], &mut heap).unwrap(), &heap);
        assert_eq!(heap_string(result, &heap), "[foo] [bar] [baz]");
    }

    #[test]
    fn regex_replace_invalid_pattern() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "test");
        let pat = string_arg(&mut heap, r"(unclosed");
        let rep = string_arg(&mut heap, "X");
        let arg = tuple3(&mut heap, s, pat, rep);
        failure(regex_replace(&[arg], &mut heap).unwrap(), &heap, 0);
    }

    #[test]
    fn regex_replace_empty_pattern() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "abc");
        let pat = string_arg(&mut heap, "");
        let rep = string_arg(&mut heap, "X");
        let arg = tuple3(&mut heap, s, pat, rep);
        let result = success(regex_replace(&[arg], &mut heap).unwrap(), &heap);
        // Empty pattern matches every position: before each char and at end
        assert_eq!(heap_string(result, &heap), "XaXbXcX");
    }

    #[test]
    fn regex_replace_checks_output_against_memory_limit() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "abc");
        let pat = string_arg(&mut heap, "");
        let rep = string_arg(&mut heap, "XXXX");
        let arg = tuple3(&mut heap, s, pat, rep);
        heap.set_max_bytes(heap.live_bytes() + size_of::<HeapObject>() + 18);

        let err = regex_replace(&[arg], &mut heap).unwrap_err();
        assert!(err.contains("regex_replace: memory limit exceeded"));
    }

    #[test]
    fn child_heap_shares_the_regex_cache() {
        let parent = Heap::new();
        let mut child = Heap::new();
        child.share_regex_cache(&parent);
        assert!(std::ptr::eq(parent.regex_cache(), child.regex_cache()));
    }

    /// A cache hit is charged like compiling the pattern.
    #[test]
    fn regex_cache_hit_is_charged_like_a_miss() {
        let mut heap = Heap::new();
        let s = string_arg(&mut heap, "abc");
        let pat = string_arg(&mut heap, "b+");
        let arg = tuple2(&mut heap, s, pat);
        regex_match(&[arg], &mut heap).unwrap();
        let first = heap.host_work_used();
        regex_match(&[arg], &mut heap).unwrap();
        assert_eq!(heap.host_work_used(), 2 * first);
    }
}
