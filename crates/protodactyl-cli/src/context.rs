use std::path::PathBuf;

use protodactyl_model::{ErrorCode, Project, ProtodactylError, Result};

fn io_error(error: std::io::Error) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!("cannot read working directory: {error}"),
    )
}

pub fn project_root(flag: Option<PathBuf>) -> Result<PathBuf> {
    match flag {
        Some(dir) => {
            if dir.join("design").join("protodactyl.json").is_file() {
                Ok(dir)
            } else {
                Err(ProtodactylError::new(
                    ErrorCode::NoProject,
                    format!("no protodactyl project in {}", dir.display()),
                )
                .with_hint("run \"protodactyl init\" in your app's root folder"))
            }
        }
        None => Project::discover(&std::env::current_dir().map_err(io_error)?),
    }
}

pub fn init_root(flag: Option<PathBuf>) -> Result<PathBuf> {
    match flag {
        Some(dir) => std::path::absolute(dir).map_err(io_error),
        None => std::env::current_dir().map_err(io_error),
    }
}
