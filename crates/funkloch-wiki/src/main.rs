//! Funkloch Wiki – Modul zum Lesen von ZIM-Archiven (FUNKLOCH.md §6, §7.1).

use std::process::ExitCode;

use funkloch_wiki::cli::{self, Command};

fn main() -> ExitCode {
    match cli::parse(std::env::args_os().skip(1)) {
        Ok(Command::Version) => {
            println!("funkloch-wiki {}", funkloch_wiki::pages::VERSION);
            ExitCode::SUCCESS
        }
        Ok(Command::Help) => {
            print!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Run(options)) => match cli::run(options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                funkloch_wiki::server::log(&e);
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            funkloch_wiki::server::log(&e);
            eprint!("{}", cli::USAGE);
            ExitCode::from(2)
        }
    }
}
