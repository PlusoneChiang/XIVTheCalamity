mod archive;
pub(crate) mod inject;
mod install;
mod paths;
mod release;

pub use install::{install, status};
pub use paths::paths;

const MAX_ARCHIVE_SIZE: u64 = 8 * 1024 * 1024 * 1024;
