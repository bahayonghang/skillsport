// The command list and its log policies live in `skillport_core::ipc_registry`.
// This module adds the Tauri handler built from the same list, so the handler,
// the policy table, and the parity inventories cannot drift apart.

pub use skillport_core::ipc_registry::*;

#[macro_export]
#[doc(hidden)]
macro_rules! __skillport_build_handler {
    ($($name:ident => ($command:path, $policy_kind:ident($($policy_arg:ident),*)),)+) => {
        tauri::generate_handler![$($command),+]
    };
}

#[macro_export]
macro_rules! runtime_command_handler {
    () => {
        ::skillport_core::__skillport_runtime_commands!(__skillport_build_handler)
    };
}
