#![deny(unsafe_code)]

//! Shared Rust repository checks.

mod api;
mod builders;
mod check;
mod config;
mod consts;
mod docs;
mod names;
mod ownership;
mod repeated;
mod scalability;
mod shadows;
mod spacing;
mod structs;
mod tokens;
mod workspace;
pub mod xtask;

#[cfg(test)]
mod tests;

pub use check::CheckReport;
pub use clap;
pub use config::{
    Config, RestrictedDependencyRule, WorkspaceBaselineConfig, WorkspaceConfig,
    WorkspaceDependencyAction, WorkspaceDependencyConfig, WorkspaceDependencyKind,
    WorkspaceDependencyOrigin, WorkspaceDependencyRule, WorkspaceFacadeConfig,
    WorkspacePackagePolicy,
};
