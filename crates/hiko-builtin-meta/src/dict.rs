use crate::BuiltinMeta;

pub const BUILTINS: &[BuiltinMeta] = &[
    BuiltinMeta::runtime_alias("dict_empty", "__Builtin.Dict", "Std.Dict.empty"),
    BuiltinMeta::runtime_alias("dict_get", "__Builtin.Dict", "Std.Dict.get"),
    BuiltinMeta::runtime_alias("dict_insert", "__Builtin.Dict", "Std.Dict.insert"),
    BuiltinMeta::runtime_alias("dict_remove", "__Builtin.Dict", "Std.Dict.remove"),
    BuiltinMeta::runtime_alias("dict_size", "__Builtin.Dict", "Std.Dict.size"),
    BuiltinMeta::runtime_alias("dict_to_list", "__Builtin.Dict", "Std.Dict.to_list"),
];
