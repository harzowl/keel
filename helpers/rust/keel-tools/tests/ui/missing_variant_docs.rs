use keel_tools::config::SettingsValueEnum;

#[derive(SettingsValueEnum)]
enum TraceTargets {
    /// Off.
    Off,
    All,
}

fn main() {}
