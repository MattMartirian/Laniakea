//! Laniakea service: the Axum HTTP layer over `laniakea-core` (GDD 6.2).
//!
//! It listens on loopback only. The desktop shell starts it, then opens the
//! single-use launch URL in its window; see `guard` for the access rules.

mod api;
mod assets;
mod config;
mod guard;
mod state;

pub use config::Config;
