#![allow(clippy::all, dead_code, unused_imports, unused_variables, unused_mut)]
pub mod app;
pub mod cover;
pub mod epub;
pub mod error;
pub mod i18n;
#[cfg(target_os = "macos")]
pub mod macos_open;
#[cfg(target_os = "macos")]
pub mod menu;
pub mod metadata;
pub mod open_instances;
pub mod types;
