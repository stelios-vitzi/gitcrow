pub mod askpass;
#[cfg(feature = "desktop")]
mod desktop;
pub mod git;
pub mod model;
pub mod store;
pub mod terminal;
pub mod workspace;
#[cfg(feature = "desktop")]
pub use desktop::run;
