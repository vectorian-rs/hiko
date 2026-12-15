mod client;
pub(crate) use client::prepare;

use super::*;

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    client::entries()
}
