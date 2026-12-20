use std::path::PathBuf;

use repo_tools::config::AgentConfig;

#[derive(AgentConfig)]
struct MissingDocs {
    #[config(section)]
    paths: Paths,
}

#[derive(AgentConfig)]
struct Paths {
    #[config(required)]
    input_dir: PathBuf,
}

fn main() {}
