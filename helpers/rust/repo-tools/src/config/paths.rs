//! Platform configuration, data and cache directory helpers.

use std::path::PathBuf;

use etcetera::BaseStrategy as _;

/// Returns the platform config directory for `app`.
///
/// The config file lives here, separately from data and cache directories.
/// Follows the platform convention through `etcetera`, with a temporary
/// directory as the last resort when the home directory cannot be found.
#[must_use]
pub fn default_config_dir(app: &str) -> PathBuf {
    etcetera::choose_base_strategy()
        .map(|strategy| strategy.config_dir().join(app))
        .unwrap_or_else(|_| std::env::temp_dir().join(app))
}

/// Joins `file` onto `default_config_dir(app)`; the file need not exist.
#[must_use]
pub fn default_config_path(app: &str, file: &str) -> PathBuf {
    default_config_dir(app).join(file)
}

/// Returns the platform data directory for `app`.
///
/// Application data, caches and generated reports live here separately from
/// configuration.
#[must_use]
pub fn default_data_dir(app: &str) -> PathBuf {
    etcetera::choose_base_strategy()
        .map(|strategy| strategy.data_dir().join(app))
        .unwrap_or_else(|_| std::env::temp_dir().join(app))
}

/// Returns the platform cache directory for `app`.
///
/// Caches live here separately from configuration and application data.
#[must_use]
pub fn default_cache_dir(app: &str) -> PathBuf {
    etcetera::choose_base_strategy()
        .map(|strategy| strategy.cache_dir().join(app))
        .unwrap_or_else(|_| std::env::temp_dir().join(app))
}
