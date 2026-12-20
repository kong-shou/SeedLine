pub mod anim;
pub mod layout;
pub mod markdown;
pub mod model;
pub mod theme;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod renderer;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod watcher;

use seedline_core::{Result, SeedLineService};

pub fn run_ui(service: SeedLineService, start_expanded: bool) -> Result<()> {
    #[cfg(windows)]
    {
        app::run(service, start_expanded)
    }

    #[cfg(not(windows))]
    {
        let _ = (service, start_expanded);
        Err(seedline_core::SeedLineError::InvalidInput(
            "SeedLine native Win32 + Direct2D UI is only supported on Windows".into(),
        ))
    }
}
