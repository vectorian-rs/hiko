#[cfg(feature = "hash")]
mod hash;
#[cfg(feature = "http")]
mod http;
mod timeouts;

#[cfg(feature = "hash")]
pub use hash::{blake3_hex, provider_source_hash};
#[cfg(feature = "http")]
pub type ClientResponse = ureq::http::Response<ureq::Body>;
#[cfg(feature = "http")]
pub use http::{dispatch_counted, dispatch_ureq, http_get_text_limited, request_host, uri_host};
pub use timeouts::HttpTimeouts;
#[cfg(feature = "http")]
pub use ureq::{
    Error as HttpError,
    http::{HeaderName, HeaderValue, Uri, response::Parts as ResponseParts},
};
#[cfg(feature = "http")]
pub use ureq_proto::Error as ProtocolError;
