use std::path::PathBuf;

use repo_tools::config::SettingsSchema;

#[derive(SettingsSchema)]
struct MissingDocs {
    #[config(section)]
    paths: Paths,
}

#[derive(SettingsSchema)]
struct Paths {
    #[config(required)]
    input_dir: PathBuf,
}

fn main() {}
