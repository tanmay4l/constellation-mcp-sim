use std::{fs, process::ExitCode};

use clap::Parser;
use constellation_mcp_sim::{
    cli::{Cli, Command},
    sim,
};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let Command::Check(args) = cli.command;
    match sim::run(&args) {
        Ok(report) => {
            println!("{}", report.status_line());
            if let Some(trace) = &report.first_trace {
                println!(
                    "first trace: trial={}, tx_ids={:?}",
                    trace.trial, trace.tx_ids
                );
            }
            if let Some(path) = args.json.as_deref() {
                match serde_json::to_string_pretty(&report)
                    .map_err(|err| err.to_string())
                    .and_then(|json| fs::write(path, json).map_err(|err| err.to_string()))
                {
                    Ok(()) => {}
                    Err(err) => {
                        eprintln!("error: failed to write report: {err}");
                        return ExitCode::from(2);
                    }
                }
            }
            if report.total_violations == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(2)
        }
    }
}
