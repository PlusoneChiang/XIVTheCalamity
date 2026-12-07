mod profiles;
mod settings;
mod storage;
mod validation;

pub use profiles::{active, create_profile, profile_dir, profiles, switch};
#[cfg(target_os = "macos")]
pub(crate) use settings::{WINE_RC_ARM64EC, WINE_RC_X86_64, wine_runtime_id};
pub use settings::{
    defaults, global, load, merge, save_global_update, save_profile_update, set_dalamud_enabled,
};
pub use storage::{read, root, storage_path, write};
pub use validation::{validate_global_update, validate_profile_update};

#[cfg(test)]
mod tests;
