use repo_tools::config::AgentConfig;

#[derive(AgentConfig)]
struct Settings {
    /// Runtime-only value.
    #[config(no_config, required)]
    value: usize,
}

fn main() {}
