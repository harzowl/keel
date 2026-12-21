//! Split `--set` values from arguments passed to clap.

use std::ffi::OsString;

use super::ConfigError;

/// Arguments split into clap inputs and `--set` values.
pub(super) struct SetArguments {
    /// Arguments kept for clap, including the program name.
    pub(super) kept: Vec<OsString>,

    /// Values passed through `--set`.
    pub(super) pairs: Vec<String>,
}

impl SetArguments {
    /// Separates `--set` pairs from the arguments passed to clap.
    pub(super) fn split(args: Vec<OsString>) -> Result<Self, ConfigError> {
        let mut pairs = Vec::new();
        let mut kept = Vec::new();
        let mut iter = args.into_iter();
        kept.push(iter.next().unwrap_or_else(|| OsString::from("app")));

        while let Some(arg) = iter.next() {
            if arg == "--set" {
                pairs.push(
                    iter.next()
                        .ok_or(ConfigError::SetMissingValue)?
                        .to_string_lossy()
                        .into_owned(),
                );
            } else if let Some(inline_pair) =
                arg.to_str().and_then(|arg| arg.strip_prefix("--set="))
            {
                pairs.push(inline_pair.to_string());
            } else {
                kept.push(arg);
            }
        }

        Ok(Self { kept, pairs })
    }
}
