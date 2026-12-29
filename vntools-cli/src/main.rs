//! The `vntools` command; what it does is in the library.

use std::process::ExitCode;

fn main() -> ExitCode {
    vntools_cli::run(std::env::args_os())
}
