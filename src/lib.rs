//! Rustalog: GitHub'daki Rust programlarını tek tıkla kuran sade mağaza.

pub mod i18n;

pub mod app;
pub mod archive;
pub mod avatars;
pub mod feed;
pub mod github;
mod home;
pub mod install;
mod lang;
#[cfg(windows)]
mod migrate;
pub mod pick;
pub mod platform;
pub mod shelves;
pub mod store;
pub mod theme;
mod ui;
