use keel_tools::config::SettingsSchema;

#[derive(SettingsSchema)]
struct Settings {
    /// Runtime-only value.
    #[config(no_config, required)]
    value: usize,
}

fn main() {}
