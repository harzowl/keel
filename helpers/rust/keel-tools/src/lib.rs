#![deny(unsafe_code)]

//! Shared runtime helpers exposed under the `keel_tools` namespace.

/// Schema-generated configuration, loading and the configuration builder.
pub mod config;

/// Shared tracing, logging and trace report runtime.
pub mod trace;
