use repo_tools::config::AgentConfig;

#[derive(AgentConfig)]
struct Settings {
    /// Value with a short option but no CLI role.
    #[config(short, required)]
    value: usize,
}

fn main() {}
