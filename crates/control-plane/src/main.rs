use std::process::ExitCode;

fn main() -> ExitCode {
    componentor_control_plane::configure().run()
}
