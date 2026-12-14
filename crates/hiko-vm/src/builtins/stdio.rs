use super::*;
use hiko_builtin_meta::StdioError;

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[
        ("print", output as BuiltinFn),
        ("println", output),
        ("eprint", output),
        ("eprintln", output),
        ("read_line", read_line),
        ("read_stdin", read_stdin),
    ]
}

// The VM owns the sinks and dispatches the actual write.
fn output(_: &[Value], _: &mut Heap) -> Result<Value, String> {
    Ok(Value::Unit)
}

fn read_line(_: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let result = heap.read_input(true)?;
    input_result(heap, result, true)
}

fn read_stdin(_: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let result = heap.read_input(false)?;
    input_result(heap, result, false)
}

pub(crate) fn input_result(
    heap: &mut Heap,
    result: Result<String, StdioError>,
    line: bool,
) -> Result<Value, String> {
    let result = match result {
        Err(error) => Err(error),
        Ok(text) if line && text.is_empty() => Ok(crate::outcome::option(heap, None)?),
        Ok(mut text) => {
            if line && text.ends_with('\n') {
                text.pop();
            }
            let value = heap_alloc(heap, HeapObject::String(text.into()))?;
            Ok(if line {
                crate::outcome::option(heap, Some(value))?
            } else {
                value
            })
        }
    };
    crate::outcome::alloc(heap, result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiko_builtin_meta::StdioIoKind;
    use std::io::{self, Read};

    struct Failure(io::ErrorKind);
    impl Read for Failure {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(self.0.into())
        }
    }

    #[test]
    fn stdin_debits_consumed_prefix_and_quota_beats_decoding() {
        for line in [true, false] {
            let mut heap = Heap::new();
            let mut input =
                io::BufReader::new((&b"abc"[..]).chain(Failure(io::ErrorKind::BrokenPipe)));
            assert_eq!(
                heap.read_from(&mut input, line).unwrap(),
                Err(StdioError::Io(StdioIoKind::Other))
            );
            assert_eq!(heap.io_bytes_used(), 3);
            let bytes = b"xy\xff\n";
            assert_eq!(
                heap.read_from(&mut &bytes[..], line).unwrap(),
                Err(StdioError::InvalidUtf8(2))
            );
            assert_eq!(heap.io_bytes_used(), 7);
            heap.set_max_io_bytes(10);
            assert!(
                heap.read_from(&mut &bytes[..], line)
                    .unwrap_err()
                    .contains("io limit")
            );
            for kind in [io::ErrorKind::OutOfMemory, io::ErrorKind::Other] {
                assert!(
                    heap.read_from(&mut io::BufReader::new(Failure(kind)), line)
                        .is_err()
                );
            }
        }
    }
}
