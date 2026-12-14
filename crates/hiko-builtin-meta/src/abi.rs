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

/// Every layout the type checker validates.
pub const DATATYPE_ABIS: &[DatatypeAbi] = &[
    OPTION_DATATYPE,
    RESULT_ABI,
    <FilesystemError as NativeError>::ABI,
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
            (FilesystemError::NotFound, "Filesystem.NotFound", None),
            (
                FilesystemError::PermissionDenied,
                "Filesystem.PermissionDenied",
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
            abi.constructors[2].payload,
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
