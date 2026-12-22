use std::path::PathBuf as Path;

use keel_tools::config::SettingsSchema;

#[derive(SettingsSchema)]
#[config(prefix = "DUPSHORT", file = "short.toml")]
struct ShortSettings {
    /// Files used by the test.
    #[config(section)]
    files: Files,
}

#[derive(SettingsSchema)]
struct Files {
    /// Application input data location.
    #[config(cli, short, required)]
    data_dir: Path,

    /// Debug dump location.
    #[config(cli, short, required)]
    dump_dir: Path,
}

fn main() {}
