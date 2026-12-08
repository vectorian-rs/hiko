/// Existing Std.Option representation used by native return signatures.
/// The identity is not source-spellable. Only a resolved Std.Option source
/// whose declaration matches this layout may receive it.
#[derive(Debug, Clone, Copy)]
pub struct OptionAbi {
    pub module: &'static str,
    pub type_name: &'static str,
    pub type_key: &'static str,
    pub parameters: usize,
    pub none_name: &'static str,
    pub none_tag: u16,
    pub some_name: &'static str,
    pub some_tag: u16,
    pub payload_parameter: usize,
}

/// Source declaration qualified by its Std module. Keep `OptionAbi::type_name`
/// for the existing host signature dialect.
pub const OPTION_SOURCE_TYPE: &str = "Option.Option";

pub const OPTION_ABI: OptionAbi = OptionAbi {
    module: "Std.Option",
    type_name: "Option.option",
    type_key: "$abi:Option.option",
    parameters: 1,
    none_name: "Option.None",
    none_tag: 0,
    some_name: "Option.Some",
    some_tag: 1,
    payload_parameter: 0,
};
