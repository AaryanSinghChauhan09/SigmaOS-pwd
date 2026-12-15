#![forbid(unsafe_code)]
use sigmaos_pwd::run;
use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(run() as u8)
}
