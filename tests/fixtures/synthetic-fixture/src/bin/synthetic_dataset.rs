//! Imprime um dataset rotulado sintético em JSON (stdout).
//!
//! Uso: cargo run -p synthetic-fixture --bin synthetic-dataset -- --seed 42 --segments 120

use std::process::ExitCode;

use synthetic_fixture::dataset::{generate, to_pretty_json, DatasetConfig};

fn main() -> ExitCode {
    let mut config = DatasetConfig::default();
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let value = it.next();
        match (flag.as_str(), value) {
            ("--seed", Some(v)) => match v.parse() {
                Ok(seed) => config.seed = seed,
                Err(_) => return fail("--seed inválido"),
            },
            ("--segments", Some(v)) => match v.parse() {
                Ok(n) => config.segments = n,
                Err(_) => return fail("--segments inválido"),
            },
            _ => return fail("uso: synthetic-dataset [--seed N] [--segments N]"),
        }
    }
    println!("{}", to_pretty_json(&generate(config)));
    ExitCode::SUCCESS
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("{msg}");
    ExitCode::from(2)
}
