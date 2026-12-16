//! Transport and bounded response decoding. The caller settles any unread
//! request bytes before selecting the response limit.
use crate::io::{HttpResponseFormat, ReadFailure, ReadLimit, read_counted};
use hiko_builtin_meta::ClientError;
use hiko_common::{ClientResponse, HttpError, HttpTimeouts, Uri};

pub enum Body {
    Bytes(Vec<u8>),
    Text(String),
    Json(serde_json::Value),
}

pub struct Response {
    pub parts: hiko_common::ResponseParts,
    pub body: Body,
}

pub fn dispatch(
    method: &str,
    url: &Uri,
    req_headers: &[(String, String)],
    unread: &mut &[u8],
    timeouts: HttpTimeouts,
) -> Result<ClientResponse, HttpError> {
    let request_headers = req_headers
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect::<Vec<_>>();
    hiko_common::dispatch_counted(method, url.clone(), &request_headers, unread, timeouts)
}

pub fn finish(
    builtin: &str,
    format: HttpResponseFormat,
    limit: ReadLimit,
    response: ClientResponse,
) -> Result<(Result<Response, ClientError>, u64), ReadFailure> {
    let (parts, body) = response.into_parts();
    let (result, io_bytes) = read_counted(body.into_reader(), limit, builtin)?;
    let outcome = match result {
        Ok(bytes) => decode_response(format, bytes),
        Err(error) => transport(builtin, error.into()).map(Err),
    };
    let outcome = outcome.map_err(|message| ReadFailure { message, io_bytes })?;
    Ok((outcome.map(|body| Response { parts, body }), io_bytes))
}

pub fn transport(
    builtin: &str,
    error: hiko_common::HttpError,
) -> Result<hiko_builtin_meta::ClientError, String> {
    use hiko_builtin_meta::TransportCause as T;
    use hiko_common::{HttpError as E, ProtocolError as P};
    use std::io::ErrorKind as K;
    let cause = match &error {
        E::HostNotFound | E::ConnectionFailed => T::Connect,
        E::Tls(_) | E::Rustls(_) => T::Tls,
        E::Protocol(
            P::BadHeader(_) | P::TooManyHostHeaders | P::BadHostHeader | P::BadAuthorizationHeader,
        ) => return Ok(hiko_builtin_meta::ClientError::InvalidHeader),
        E::Protocol(
            // Request lengths were validated before dispatch.
            P::BadContentLengthHeader
            | P::TooManyContentLengthHeaders
            | P::ChunkLenNotAscii
            | P::ChunkLenNotANumber
            | P::ChunkExpectedCrLf
            | P::HttpParseFail(_)
            | P::UnsupportedVersion
            | P::HeadersWith100,
        ) => T::Protocol,
        E::Io(e) => match e.kind() {
            K::ConnectionRefused | K::HostUnreachable | K::NetworkUnreachable => T::Connect,
            K::ConnectionAborted
            | K::ConnectionReset
            | K::BrokenPipe
            | K::UnexpectedEof
            | K::NotConnected => T::OtherTransport,
            _ => return Err(format!("{builtin}: http: {error}")),
        },
        _ => return Err(format!("{builtin}: http: {error}")),
    };
    Ok(hiko_builtin_meta::ClientError::Transport(cause))
}

fn decode_response(
    format: HttpResponseFormat,
    bytes: Vec<u8>,
) -> Result<Result<Body, hiko_builtin_meta::ClientError>, String> {
    use hiko_builtin_meta::ClientError as Error;
    match format {
        HttpResponseFormat::Bytes => Ok(Ok(Body::Bytes(bytes))),
        HttpResponseFormat::Text | HttpResponseFormat::Json => {
            let text = match String::from_utf8(bytes) {
                Ok(s) => s,
                Err(e) => return Ok(Err(Error::InvalidUtf8(e.utf8_error().valid_up_to() as i64))),
            };
            if matches!(format, HttpResponseFormat::Text) {
                return Ok(Ok(Body::Text(text)));
            }
            match crate::json::decode(&text)? {
                Ok(value) => Ok(Ok(Body::Json(value))),
                Err(position) => Ok(Err(Error::JsonDecode(position))),
            }
        }
        HttpResponseFormat::Msgpack => {
            // rmp-serde's default (1024) can exhaust a worker stack before
            // reporting DepthLimitExceeded. Bound recursion at decode time.
            let mut decoder = rmp_serde::Deserializer::from_read_ref(&bytes);
            decoder.set_max_depth(128);
            match serde::Deserialize::deserialize(&mut decoder) {
                Ok(value) => Ok(Ok(Body::Json(value))),
                Err(rmp_serde::decode::Error::DepthLimitExceeded) => {
                    Err("http_msgpack: depth limit exceeded".into())
                }
                Err(_) => Ok(Err(Error::MessagePackDecode)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn http_transport_requires_operational_provenance() {
        use hiko_builtin_meta::{ClientError as C, TransportCause as T};
        use hiko_common::{HttpError as E, ProtocolError as P};
        use std::io::ErrorKind as K;
        for (error, expected) in [
            (E::HostNotFound, C::Transport(T::Connect)),
            (E::Tls("private"), C::Transport(T::Tls)),
            (E::Protocol(P::ChunkExpectedCrLf), C::Transport(T::Protocol)),
            (
                E::Protocol(P::BadContentLengthHeader),
                C::Transport(T::Protocol),
            ),
            (E::Protocol(P::BadHostHeader), C::InvalidHeader),
            (
                E::Io(K::ConnectionReset.into()),
                C::Transport(T::OtherTransport),
            ),
        ] {
            assert_eq!(transport("http", error), Ok(expected));
        }
        for error in [
            E::Io(K::TimedOut.into()),
            E::Io(K::OutOfMemory.into()),
            E::Io(K::Other.into()),
            E::BodyExceedsLimit(1),
            E::Protocol(P::HttpParseTooManyHeaders),
            E::Protocol(P::OutputOverflow),
        ] {
            assert!(transport("http", error).is_err());
        }
    }
}
