use crate::{AbiConstructor, AbiPayload, DatatypeAbi};

/// `Std.Option`, the representation native return signatures use. The
/// identity is not source-spellable: only a resolved Std.Option source whose
/// declaration matches this layout receives it.
pub const OPTION_DATATYPE: DatatypeAbi = DatatypeAbi {
    module: "Std.Option",
    type_name: "Option.option",
    source_name: "Option.Option",
    type_key: "$abi:Option.option",
    parameters: 1,
    constructors: &[
        AbiConstructor {
            name: "Option.None",
            payload: AbiPayload::None,
        },
        AbiConstructor {
            name: "Option.Some",
            payload: AbiPayload::Param(0),
        },
    ],
};
pub const OPTION_NONE_TAG: u16 = 0;
pub const OPTION_SOME_TAG: u16 = 1;
