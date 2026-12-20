use repo_tools::config::AgentConfig;

#[derive(AgentConfig)]
struct Settings {
    /// Value with an undocumented default.
    #[config(default = usize::MAX)]
    value: usize,
}

fn main() {}
