//! Datatypes that Rust builds by constructor tag.
//!
//! Each layout is declared once in Rust. The type checker gives a Std
//! datatype the layout's identity only after checking it against the layout:
//! same module, name, parameters, constructor names, order and payloads.
//! A same-spelled datatype from any other source keeps its own identity, so
//! it cannot stand in for a native result.

use crate::{FilesystemError, OPTION_DATATYPE};

/// What a constructor carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiPayload {
    /// Nothing: a nullary constructor.
    None,
    /// The datatype's type parameter at this position.
    Param(usize),
    /// A primitive type.
    Primitive(AbiPrimitive),
}

/// A primitive payload type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiPrimitive {
    Int,
    String,
    /// A closed record of two integers, in lexical field order.
    IntRecord([&'static str; 2]),
    OptionalInt,
    OffsetEnum(&'static str, &'static DatatypeAbi),
    Enum(&'static DatatypeAbi),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbiConstructor {
    /// The constructor as the type checker names it, such as `Result.Ok`.
    pub name: &'static str,
    pub payload: AbiPayload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatatypeAbi {
    /// The module whose locked package source must declare this datatype.
    /// Its first segment names the package.
    pub module: &'static str,
    /// The name in native signatures, such as `Result.result`.
    pub type_name: &'static str,
    /// The name the Std declaration has, such as `Result.Result`.
    pub source_name: &'static str,
    /// The identity shared by builtin signatures and the checked declaration.
    pub type_key: &'static str,
    pub parameters: usize,
    /// In tag order: a constructor's tag is its position.
    pub constructors: &'static [AbiConstructor],
}

impl DatatypeAbi {
    /// The package that owns the module, such as `Std`.
    pub fn package(&self) -> &'static str {
        self.module
            .split_once('.')
            .map_or(self.module, |(package, _)| package)
    }
}

/// `Std.Result`: natives return `Ok` or `Err` directly.
pub const RESULT_ABI: DatatypeAbi = DatatypeAbi {
    module: "Std.Result",
    type_name: "Result.result",
    source_name: "Result.Result",
    type_key: "$abi:Result.result",
    parameters: 2,
    constructors: &[
        AbiConstructor {
            name: "Result.Ok",
            payload: AbiPayload::Param(0),
        },
        AbiConstructor {
            name: "Result.Err",
            payload: AbiPayload::Param(1),
        },
    ],
};
pub const RESULT_OK_TAG: u16 = 0;
pub const RESULT_ERR_TAG: u16 = 1;

/// A payload value a native error carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbiScalar {
    Int(i64),
    IntRecord([i64; 2]),
    OptionalInt(Option<i64>),
    OffsetEnum { offset: i64, tag: u16 },
    Enum(u16),
}

/// A Rust type usable as a native error payload, with its Hiko type.
pub trait AbiValue {
    const PRIMITIVE: AbiPrimitive;
    fn into_scalar(self) -> AbiScalar;
}

impl AbiValue for i64 {
    const PRIMITIVE: AbiPrimitive = AbiPrimitive::Int;
    fn into_scalar(self) -> AbiScalar {
        AbiScalar::Int(self)
    }
}

/// A native error type declared with `native_error!`.
pub trait NativeError {
    /// The layout the Std declaration is checked against.
    const ABI: DatatypeAbi;
    /// The constructor tag (this case's position in `ABI`) and its payload.
    fn into_parts(self) -> (u16, Option<AbiScalar>);
}

/// Declare a native error type once: the Rust enum and its `NativeError`
/// layout. A case's tag is its position. The owning module declares the
/// same `datatype`, which the type checker validates against the layout;
/// native signatures spell the type with the `as` name.
#[macro_export]
macro_rules! native_error {
    (
        $(#[$meta:meta])*
        pub enum $name:ident for $module:literal $structure:ident . $ty:ident as $type_name:literal {
            $( $(#[$vmeta:meta])* $variant:ident $(($payload:ty))? ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum $name {
            $( $(#[$vmeta])* $variant $(($payload))? ),+
        }

        impl $crate::NativeError for $name {
            const ABI: $crate::DatatypeAbi = $crate::DatatypeAbi {
                module: $module,
                type_name: $type_name,
                source_name: concat!(stringify!($structure), ".", stringify!($ty)),
                type_key: concat!("$abi:", $type_name),
                parameters: 0,
                constructors: &[$(
                    $crate::AbiConstructor {
                        name: concat!(stringify!($structure), ".", stringify!($variant)),
                        payload: $crate::native_error!(@payload $($payload)?),
                    }
                ),+],
            };

            fn into_parts(self) -> (u16, Option<$crate::AbiScalar>) {
                #[allow(non_camel_case_types, dead_code)]
                #[repr(u16)]
                enum Tag { $($variant),+ }
                match self {
                    $( $crate::native_error!(@pattern $variant value $($payload)?) => (
                        Tag::$variant as u16,
                        $crate::native_error!(@value value $($payload)?),
                    ) ),+
                }
            }
        }
    };
    (@payload) => { $crate::AbiPayload::None };
    (@payload $payload:ty) => {
        $crate::AbiPayload::Primitive(<$payload as $crate::AbiValue>::PRIMITIVE)
    };
    (@pattern $variant:ident $value:ident) => { Self::$variant };
    (@pattern $variant:ident $value:ident $payload:ty) => { Self::$variant($value) };
    (@value $value:ident) => { None };
    (@value $value:ident $payload:ty) => { Some($crate::AbiValue::into_scalar($value)) };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidRange {
    pub start: i64,
    pub count: i64,
}

impl AbiValue for InvalidRange {
    const PRIMITIVE: AbiPrimitive = AbiPrimitive::IntRecord(["count", "start"]);
    fn into_scalar(self) -> AbiScalar {
        AbiScalar::IntRecord([self.count, self.start])
    }
}

native_error! {
    pub enum DateError for "Std.Date" Date.Error as "Date.error" {
        InvalidSyntax, TimezoneUnavailable, InvalidOffset, OutOfRange, InvalidFormat, ClockUnavailable,
    }
}

native_error! {
    pub enum EnvError for "Std.Env" Env.Error as "Env.error" {
        InvalidName, InvalidUnicode
    }
}

native_error! {
    pub enum RandomError for "Std.Random" RandomError.Error as "RandomError.error" {
        InvalidCount(i64), InvalidBound(i64), EntropyUnavailable
    }
}

native_error! {
    pub enum BytesError for "Std.Bytes" Bytes.Error as "Bytes.error" {
        InvalidUtf8(i64), InvalidRange(InvalidRange)
    }
}

native_error! {
    pub enum StringError for "Std.String" String.Error as "String.error" {
        InvalidRange(InvalidRange)
    }
}

native_error! {
    pub enum IntError for "Std.Int" Int.Error as "Int.error" {
        InvalidSyntax, OutOfRange, Overflow
    }
}

native_error! {
    pub enum WordError for "Std.Word" Word.Error as "Word.error" {
        InvalidSyntax, OutOfRange
    }
}

native_error! {
    pub enum CharError for "Std.Char" Char.Error as "Char.error" {
        InvalidScalar(i64)
    }
}

native_error! {
    pub enum FloatError for "Std.Float" Float.Error as "Float.error" {
        NonFinite, OutOfRange
    }
}

native_error! {
    pub enum Int32Error for "Std.Int32" Int32Error.Error as "Int32Error.error" {
        OutOfRange, Overflow, DivisionByZero
    }
}

native_error! {
    pub enum Word32Error for "Std.Word32" Word32Error.Error as "Word32Error.error" {
        OutOfRange, Overflow, DivisionByZero
    }
}

impl AbiValue for Option<i64> {
    const PRIMITIVE: AbiPrimitive = AbiPrimitive::OptionalInt;
    fn into_scalar(self) -> AbiScalar {
        AbiScalar::OptionalInt(self)
    }
}

native_error! {
    pub enum RegexError for "Std.Regex" Regex.Error as "Regex.error" {
        InvalidPattern(Option<i64>)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonPosition {
    pub line: i64,
    pub column: i64,
}

impl AbiValue for JsonPosition {
    const PRIMITIVE: AbiPrimitive = AbiPrimitive::IntRecord(["column", "line"]);
    fn into_scalar(self) -> AbiScalar {
        AbiScalar::IntRecord([self.column, self.line])
    }
}

native_error! {
    pub enum JsonError for "Std.Json" Json.Error as "Json.error" {
        InvalidSyntax(JsonPosition), NonFinite, WrongKind, InvalidIndex(i64)
    }
}

native_error! {
    pub enum TransportCause for "Http.Client" Client.TransportCause as "Client.transport_cause" {
        Connect, Tls, Protocol, OtherTransport
    }
}
impl AbiValue for TransportCause {
    const PRIMITIVE: AbiPrimitive = AbiPrimitive::Enum(&Self::ABI);
    fn into_scalar(self) -> AbiScalar {
        AbiScalar::Enum(self.into_parts().0)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderPosition {
    pub value_index: i64,
    pub byte_offset: i64,
}
impl AbiValue for HeaderPosition {
    const PRIMITIVE: AbiPrimitive = AbiPrimitive::IntRecord(["byte_offset", "value_index"]);
    fn into_scalar(self) -> AbiScalar {
        AbiScalar::IntRecord([self.byte_offset, self.value_index])
    }
}
native_error! {
    pub enum ClientError for "Http.Client" Client.Error as "Client.error" {
        InvalidRequest, Transport(TransportCause), InvalidUtf8(i64), InvalidHeader,
        JsonDecode(JsonPosition), MessagePackDecode, HeaderInvalidUtf8(HeaderPosition)
    }
}

const JSON_PATH_ABI: DatatypeAbi = DatatypeAbi {
    module: "Std.Json",
    source_name: "Json.PathPart",
    type_name: "Json.path_part",
    type_key: "$abi:Json.path_part",
    parameters: 0,
    constructors: &[
        AbiConstructor {
            name: "Json.Key",
            payload: AbiPayload::Primitive(AbiPrimitive::String),
        },
        AbiConstructor {
            name: "Json.Index",
            payload: AbiPayload::Primitive(AbiPrimitive::Int),
        },
    ],
};

native_error! {
    pub enum SyntaxReason for "Std.JsonReader" JsonReader.SyntaxReason as "JsonReader.syntax_reason" {
        UnexpectedEnd, UnexpectedToken, InvalidString, InvalidNumber, OtherSyntax
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderSyntax {
    pub offset: i64,
    pub reason: SyntaxReason,
}
impl AbiValue for ReaderSyntax {
    const PRIMITIVE: AbiPrimitive = AbiPrimitive::OffsetEnum("reason", &SyntaxReason::ABI);
    fn into_scalar(self) -> AbiScalar {
        AbiScalar::OffsetEnum {
            offset: self.offset,
            tag: self.reason.into_parts().0,
        }
    }
}

native_error! {
    pub enum JsonReaderError for "Std.JsonReader" JsonReader.Error as "JsonReader.error" {
        Syntax(ReaderSyntax), WrongKind(i64), NumberRange(i64), IntegerTokenRequired(i64),
        NonFinite(i64), Underflow(i64), Consumed(i64), UnconsumedChild(i64), Closed
    }
}

macro_rules! io_kind {
    ($kind:ident, $module:literal, $owner:ident, $name:literal) => {
        native_error! {
            pub enum $kind for $module $owner.IoKind as $name {
                NotFound, PermissionDenied, AlreadyExists, InvalidInput, TimedOut, Interrupted, Other
            }
        }
        impl AbiValue for $kind {
            const PRIMITIVE: AbiPrimitive = AbiPrimitive::Enum(&Self::ABI);
            fn into_scalar(self) -> AbiScalar { AbiScalar::Enum(self.into_parts().0) }
        }
        impl $kind {
            /// Only call at a proven operational boundary. Unknown causes,
            /// memory refusal and policy errors are not recoverable by default.
            pub fn operational(kind: std::io::ErrorKind) -> Option<Self> {
                use std::io::ErrorKind as K;
                Some(match kind {
                    K::NotFound => Self::NotFound,
                    K::PermissionDenied => Self::PermissionDenied,
                    K::AlreadyExists => Self::AlreadyExists,
                    K::InvalidInput => Self::InvalidInput,
                    K::TimedOut => Self::TimedOut,
                    K::Interrupted => Self::Interrupted,
                    K::BrokenPipe | K::WriteZero | K::UnexpectedEof | K::StorageFull |
                    K::ReadOnlyFilesystem | K::NotADirectory | K::IsADirectory |
                    K::DirectoryNotEmpty | K::ConnectionReset | K::ConnectionAborted |
                    K::WouldBlock | K::InvalidData | K::Unsupported => Self::Other,
                    _ => return None,
                })
            }
        }
    };
}
io_kind!(
    FilesystemIoKind,
    "Std.Filesystem",
    Filesystem,
    "Filesystem.io_kind"
);
io_kind!(ExecIoKind, "Std.Exec", Exec, "Exec.io_kind");
native_error! {
    pub enum ExecStream for "Std.Exec" Exec.Stream as "Exec.stream" { Stdout, Stderr }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecOffset {
    pub offset: i64,
    pub stream: ExecStream,
}
impl AbiValue for ExecOffset {
    const PRIMITIVE: AbiPrimitive = AbiPrimitive::OffsetEnum("stream", &ExecStream::ABI);
    fn into_scalar(self) -> AbiScalar {
        AbiScalar::OffsetEnum {
            offset: self.offset,
            tag: self.stream.into_parts().0,
        }
    }
}
native_error! {
    pub enum ExecStatus for "Std.Exec" Exec.Status as "Exec.status" {
        Exited(i64), Signalled(Option<i64>)
    }
}
native_error! {
    pub enum ExecError for "Std.Exec" Exec.Error as "Exec.error" {
        InvalidArguments, Spawn(ExecIoKind), Io(ExecIoKind), InvalidUtf8(ExecOffset)
    }
}
io_kind!(TimeIoKind, "Std.Time", Time, "Time.io_kind");
io_kind!(StdioIoKind, "Std.Stdio", Stdio, "Stdio.io_kind");
native_error! {
    pub enum TimeError for "Std.Time" Time.Error as "Time.error" {
        NegativeDuration, Overflow, ClockUnavailable, Timer(TimeIoKind)
    }
}
native_error! {
    pub enum StdioError for "Std.Stdio" Stdio.Error as "Stdio.error" {
        Io(StdioIoKind), InvalidUtf8(i64)
    }
}

/// Every layout the type checker validates.
pub const DATATYPE_ABIS: &[DatatypeAbi] = &[
    OPTION_DATATYPE,
    RESULT_ABI,
    FilesystemIoKind::ABI,
    FilesystemError::ABI,
    RegexError::ABI,
    JsonError::ABI,
    TransportCause::ABI,
    ClientError::ABI,
    JSON_PATH_ABI,
    SyntaxReason::ABI,
    JsonReaderError::ABI,
    DateError::ABI,
    ExecIoKind::ABI,
    ExecStream::ABI,
    ExecStatus::ABI,
    ExecError::ABI,
    TimeIoKind::ABI,
    TimeError::ABI,
    StdioIoKind::ABI,
    StdioError::ABI,
    EnvError::ABI,
    RandomError::ABI,
    BytesError::ABI,
    StringError::ABI,
    IntError::ABI,
    WordError::ABI,
    CharError::ABI,
    FloatError::ABI,
    Int32Error::ABI,
    Word32Error::ABI,
];

/// The module that may declare native layouts, if `module` is one and its
/// locked package is the layout's owner. A same-named module from another
/// package gets no native identity.
pub fn canonical_layout_module(module: &str, package: Option<&str>) -> Option<&'static str> {
    canonical_layout_module_in(DATATYPE_ABIS, module, package)
}

fn canonical_layout_module_in(
    abis: &'static [DatatypeAbi],
    module: &str,
    package: Option<&str>,
) -> Option<&'static str> {
    abis.iter()
        .find(|abi| abi.module == module && package == Some(abi.package()))
        .map(|abi| abi.module)
}

/// The layout with this type key, if any.
pub fn datatype_abi_by_key(key: &str) -> Option<&'static DatatypeAbi> {
    DATATYPE_ABIS.iter().find(|abi| abi.type_key == key)
}

/// The layout with this native signature name and number of parameters, if any.
pub fn datatype_abi(name: &str, parameters: usize) -> Option<&'static DatatypeAbi> {
    DATATYPE_ABIS
        .iter()
        .find(|abi| abi.type_name == name && abi.parameters == parameters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OPTION_NONE_TAG, OPTION_SOME_TAG};

    #[test]
    fn fixed_tags_are_constructor_positions() {
        for (abi, tag, name) in [
            (OPTION_DATATYPE, OPTION_NONE_TAG, "Option.None"),
            (OPTION_DATATYPE, OPTION_SOME_TAG, "Option.Some"),
            (RESULT_ABI, RESULT_OK_TAG, "Result.Ok"),
            (RESULT_ABI, RESULT_ERR_TAG, "Result.Err"),
        ] {
            assert_eq!(abi.constructors[usize::from(tag)].name, name);
        }
    }

    #[test]
    fn native_error_tags_follow_declaration_order() {
        let abi = FilesystemError::ABI;
        assert_eq!(abi.type_name, "Filesystem.error");
        assert_eq!(abi.source_name, "Filesystem.Error");
        assert_eq!(abi.type_key, "$abi:Filesystem.error");
        assert_eq!(abi.package(), "Std");
        for (error, name, payload) in [
            (
                FilesystemError::Io(FilesystemIoKind::NotFound),
                "Filesystem.Io",
                Some(AbiScalar::Enum(0)),
            ),
            (
                FilesystemError::Io(FilesystemIoKind::PermissionDenied),
                "Filesystem.Io",
                Some(AbiScalar::Enum(1)),
            ),
            (
                FilesystemError::InvalidPathEncoding,
                "Filesystem.InvalidPathEncoding",
                None,
            ),
            (
                FilesystemError::InvalidPattern,
                "Filesystem.InvalidPattern",
                None,
            ),
            (
                FilesystemError::InvalidUtf8(7),
                "Filesystem.InvalidUtf8",
                Some(AbiScalar::Int(7)),
            ),
        ] {
            let (tag, value) = error.into_parts();
            assert_eq!(abi.constructors[usize::from(tag)].name, name);
            assert_eq!(value, payload);
        }
        assert_eq!(
            abi.constructors[1].payload,
            AbiPayload::Primitive(AbiPrimitive::Int)
        );
    }

    #[test]
    fn only_the_owning_package_may_declare_a_layout() {
        // A non-Std owner, as an Http.Client error will be.
        const HTTP: &[DatatypeAbi] = &[DatatypeAbi {
            module: "Http.Client",
            type_name: "Client.error",
            source_name: "Client.Error",
            type_key: "$abi:Client.error",
            parameters: 0,
            constructors: &[],
        }];
        let canonical = |module, package| canonical_layout_module_in(HTTP, module, package);
        assert_eq!(canonical("Http.Client", Some("Http")), Some("Http.Client"));
        assert_eq!(canonical("Http.Client", Some("Std")), None);
        assert_eq!(canonical("Http.Client", Some("Acme")), None);
        assert_eq!(canonical("Http.Client", None), None);
        assert_eq!(canonical("Http.Other", Some("Http")), None);
        assert_eq!(
            canonical_layout_module("Std.Filesystem", Some("Std")),
            Some("Std.Filesystem")
        );
        assert_eq!(
            canonical_layout_module("Std.Filesystem", Some("Acme")),
            None
        );
    }

    #[test]
    fn layouts_have_distinct_keys_and_names() {
        for (i, a) in DATATYPE_ABIS.iter().enumerate() {
            for b in &DATATYPE_ABIS[i + 1..] {
                assert_ne!(a.type_key, b.type_key);
                assert_ne!(a.type_name, b.type_name);
                assert_ne!(a.source_name, b.source_name);
            }
        }
    }
}
