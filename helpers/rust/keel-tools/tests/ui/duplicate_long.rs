use std::path::PathBuf as Path;

use keel_tools::config::SettingsSchema;

#[derive(SettingsSchema)]
#[config(prefix = "DUPLONG", file = "long.toml")]
struct LongSettings {
    /// Left path section.
    #[config(section)]
    left: Left,

    /// Right path section.
    #[config(section)]
    right: Right,
}

#[derive(SettingsSchema)]
struct Left {
    /// Directory holding the application input data.
    #[config(cli, required)]
    data_dir: Path,
}

#[derive(SettingsSchema)]
struct Right {
    /// Directory holding the trace output.
    #[config(cli, required)]
    data_dir: Path,
}

fn main() {}
