//! Count partial transfers independently of their success or failure.
use std::io::Read;
/// How to decode the HTTP response body.
#[derive(Debug, Clone)]
pub enum HttpResponseFormat {
    Text,
    Json,
    Msgpack,
    Bytes,
}

impl HttpResponseFormat {
    /// Name of the full-request builtin that uses this format, for error
    /// messages.
    pub fn builtin_name(&self) -> &'static str {
        match self {
            Self::Text => "http",
            Self::Json => "http_json",
            Self::Msgpack => "http_msgpack",
            Self::Bytes => "http_bytes",
        }
    }
}

use hiko_builtin_meta::FilesystemError;

/// Caller-selected streaming bound and diagnostic label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadLimit {
    pub max_bytes: u64,
    pub limit_name: &'static str,
}

impl ReadLimit {
    /// The smaller of a per-operation limit and the remaining cumulative
    /// `max_io_bytes` supplied by the caller. A tie keeps the per-operation label.
    pub fn new(per_op_bytes: u64, per_op_name: &'static str, remaining_io: Option<u64>) -> Self {
        match remaining_io {
            Some(remaining) if remaining < per_op_bytes => Self {
                max_bytes: remaining,
                limit_name: "max_io_bytes",
            },
            _ => Self {
                max_bytes: per_op_bytes,
                limit_name: per_op_name,
            },
        }
    }

    pub fn exceeded_message(&self, context: &str) -> String {
        format!(
            "{context}: result exceeds {} ({} bytes)",
            self.limit_name, self.max_bytes
        )
    }
}

/// Write the entire UTF-8 payload once, reporting the emitted prefix on error.
pub fn stream_output(
    mut writer: impl std::io::Write,
    text: &str,
) -> Result<(), (usize, std::io::Error)> {
    let mut written = 0;
    while written < text.len() {
        let count = writer
            .write(&text.as_bytes()[written..])
            .map_err(|e| (written, e))?;
        if count > text.len() - written {
            return Err((written, std::io::Error::other("impossible write count")));
        }
        if count == 0 {
            return Err((written, std::io::ErrorKind::WriteZero.into()));
        }
        written += count;
    }
    writer.flush().map_err(|e| (written, e))
}

#[derive(Debug)]
pub struct ReadFailure {
    pub message: String,
    pub io_bytes: u64,
}

impl From<String> for ReadFailure {
    fn from(message: String) -> Self {
        Self {
            message,
            io_bytes: 0,
        }
    }
}

/// Read until EOF, stopping one byte past the limit so an oversized source is
/// never buffered in full.
pub fn read_counted<R: Read>(
    reader: R,
    limit: ReadLimit,
    context: &str,
) -> Result<(std::io::Result<Vec<u8>>, u64), ReadFailure> {
    let (result, count) = read_bounded(reader, limit);
    if count > limit.max_bytes {
        return Err(ReadFailure {
            message: limit.exceeded_message(context),
            io_bytes: count,
        });
    }
    Ok((result, count))
}

// Retain the measured prefix even when the last byte proves overflow.
fn read_bounded(reader: impl Read, limit: ReadLimit) -> (std::io::Result<Vec<u8>>, u64) {
    let mut buf = Vec::new();
    let result = reader
        .take(limit.max_bytes.saturating_add(1))
        .read_to_end(&mut buf);
    let count = buf.len() as u64;
    (result.map(|_| buf), count)
}

/// A text read: the outer `Err` stops the script, the inner result is what
/// the script sees. The count is the bytes read, which the caller charges
/// before the script sees the outcome, `Err` included.
pub type TextRead = Result<(Result<String, FilesystemError>, u64), ReadFailure>;

/// Read a UTF-8 file outside any sandbox policy.
pub fn read_text_file(path: &str, max_bytes: ReadLimit) -> TextRead {
    match std::fs::File::open(path) {
        Ok(file) => read_text_from(file, max_bytes),
        Err(err) => Ok((Err(classify_ambient("read_file", err)?), 0)),
    }
}

/// Only a known OS operation outside path mediation establishes provenance
/// for permission failures. Never infer a sandbox decision from Display.
pub fn classify_ambient(builtin: &str, err: std::io::Error) -> Result<FilesystemError, String> {
    hiko_builtin_meta::FilesystemIoKind::operational(err.kind())
        .map(FilesystemError::Io)
        .ok_or_else(|| format!("{builtin}: {err}"))
}

pub fn read_text_from(file: impl Read, max_bytes: ReadLimit) -> TextRead {
    let (result, io_bytes) = read_counted(file, max_bytes, "read_file")?;
    let bytes = match result {
        Ok(data) => data,
        Err(err) => {
            return Ok((
                Err(classify_ambient("read_file", err)
                    .map_err(|message| ReadFailure { message, io_bytes })?),
                io_bytes,
            ));
        }
    };
    let text = String::from_utf8(bytes).map_err(|err| {
        // The offset is below the read limit, so it fits.
        FilesystemError::InvalidUtf8(
            i64::try_from(err.utf8_error().valid_up_to()).unwrap_or(i64::MAX),
        )
    });
    Ok((text, io_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    const LIMIT_3: ReadLimit = ReadLimit {
        max_bytes: 3,
        limit_name: "max_file_read_bytes",
    };

    #[test]
    fn read_to_bytes_limited_rejects_over_limit() {
        let err = read_counted(std::io::Cursor::new(b"abcd"), LIMIT_3, "test").unwrap_err();
        assert_eq!(
            err.message,
            "test: result exceeds max_file_read_bytes (3 bytes)"
        );
        assert_eq!(err.io_bytes, 4);
    }

    #[cfg(unix)]
    #[test]
    fn read_to_bytes_limited_stops_reading_unbounded_source() {
        let zero = std::fs::File::open("/dev/zero").unwrap();
        let err = read_counted(zero, LIMIT_3, "test").unwrap_err();
        assert!(err.message.contains("max_file_read_bytes"), "{err:?}");
        assert_eq!(err.io_bytes, 4);
    }

    #[test]
    fn read_to_string_limited_allows_exact_limit() {
        assert_eq!(
            read_text_from(&b"abc"[..], LIMIT_3).unwrap(),
            (Ok("abc".into()), 3)
        );
        assert_eq!(
            read_text_from(&b"ab\xff"[..], LIMIT_3).unwrap(),
            (Err(FilesystemError::InvalidUtf8(2)), 3)
        );
    }
}
