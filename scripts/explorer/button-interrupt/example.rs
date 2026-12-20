//! Disposable guest executable only.
fn main() -> std::process::ExitCode {
    if std::env::var("MOONFRAME_GESTURE_GUEST").as_deref() != Ok("1") {
        return std::process::ExitCode::FAILURE;
    }
    moonframe::Moonframe::new("button-interrupt")
        .title("Button interruption")
        .app_dir(std::path::PathBuf::from("app"))
        .run()
}
