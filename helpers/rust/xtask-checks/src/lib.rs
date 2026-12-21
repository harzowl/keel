#![deny(unsafe_code)]

//! Shared Rust repository checks.

mod api;
mod builders;
mod check;
mod config;
mod consts;
mod docs;
mod ownership;
mod repeated;
mod scalability;
mod shadows;
mod spacing;
mod tokens;
pub mod xtask;

#[cfg(test)]
mod tests;

pub use config::Config;

/// Runs the configured checks and returns formatted `path:line: message` failures.
pub fn check(config: &Config) -> Vec<String> {
    check::run(config)
}
