//! Core of Doomscroll: feed logic, taste, profile and update check.
//! It has no Android code, so `cargo test` covers it on any computer.

mod app;
mod mixer;
mod profile;
mod site;
mod update;

pub use app::{App, find_update};
pub use site::{Site, may_open};
pub use update::LATEST;

/// Runs inside the pages of the three sites.
pub const PAGE_SCRIPT: &str = include_str!("page.js");
