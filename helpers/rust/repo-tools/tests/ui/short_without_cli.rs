use repo_tools::config::SettingsSchema;

#[derive(SettingsSchema)]
struct Settings {
    /// Value with a short option but no CLI role.
    #[config(short, required)]
    value: usize,
}

fn main() {}
