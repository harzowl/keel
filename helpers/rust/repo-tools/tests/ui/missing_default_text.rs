use repo_tools::config::SettingsSchema;

#[derive(SettingsSchema)]
struct Settings {
    /// Value with an undocumented default.
    #[config(default = usize::MAX)]
    value: usize,
}

fn main() {}
