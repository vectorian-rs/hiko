use crate::BuiltinMeta;

pub const BUILTINS: &[BuiltinMeta] = &[
    BuiltinMeta::module_only_opt_in(
        "read_file",
        "capabilities.filesystem.read_text",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.read_text",
    ),
    BuiltinMeta::module_only_opt_in(
        "read_file_bytes",
        "capabilities.filesystem.read_bytes",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.read_bytes",
    ),
    BuiltinMeta::module_only_opt_in(
        "write_file",
        "capabilities.filesystem.write_text",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.write_text",
    ),
    BuiltinMeta::module_only_opt_in(
        "file_exists",
        "capabilities.filesystem.exists",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.exists",
    ),
    BuiltinMeta::module_only_opt_in(
        "list_dir",
        "capabilities.filesystem.list_entries",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.list_entries",
    ),
    BuiltinMeta::module_only_opt_in(
        "remove_file",
        "capabilities.filesystem.remove",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.remove",
    ),
    BuiltinMeta::module_only_opt_in(
        "create_dir",
        "capabilities.filesystem.create_directory",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.create_directory",
    ),
    BuiltinMeta::module_only_opt_in(
        "is_dir",
        "capabilities.filesystem.is_directory",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.is_directory",
    ),
    BuiltinMeta::module_only_opt_in(
        "is_file",
        "capabilities.filesystem.is_regular_file",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.is_regular_file",
    ),
    BuiltinMeta::module_only_opt_in(
        "glob",
        "capabilities.filesystem.glob_matches",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.glob_matches",
    ),
    BuiltinMeta::module_only_opt_in(
        "walk_dir",
        "capabilities.filesystem.walk",
        &["__Builtin.Filesystem"],
        "Std.Filesystem.walk",
    ),
];

crate::native_error! {
    /// `Std.Filesystem.Error`: the failures a caller can handle. Anything else
    /// stops the script.
    pub enum FilesystemError for "Std.Filesystem" Filesystem.Error as "Filesystem.error" {
        /// The path does not exist.
        NotFound,
        /// The operating system refused access, with no sandbox policy.
        PermissionDenied,
        /// The file is not valid UTF-8; the payload is the byte offset of the
        /// first invalid sequence.
        InvalidUtf8(i64),
    }
}
