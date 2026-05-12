use std::{fs, process::ExitCode};

use clap::Parser;
use constellation_mcp_sim::{
    cli::{Cli, Command},
    dtaa::{ExecutedTx, SerialConfig, assign_transactions},
    sim,
};

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Check(args) => run_check(args),
        Command::SerialCheck(args) => run_serial_check(args),
        Command::Sweep(args) => run_sweep(args),
    }
}

fn run_check(args: constellation_mcp_sim::cli::CheckArgs) -> ExitCode {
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

fn run_serial_check(args: constellation_mcp_sim::cli::SerialCheckArgs) -> ExitCode {
    let transactions = match fs::read_to_string(&args.input)
        .map_err(|err| err.to_string())
        .and_then(|json| {
            serde_json::from_str::<Vec<ExecutedTx>>(&json).map_err(|err| err.to_string())
        }) {
        Ok(transactions) => transactions,
        Err(err) => {
            eprintln!("error: failed to read executed transaction stream: {err}");
            return ExitCode::from(2);
        }
    };
    let config = SerialConfig {
        standard_tracks: args.standard_tracks,
        vote_tracks: args.vote_tracks,
        serial_limit: args.serial_limit,
    };
    match assign_transactions(config, &transactions) {
        Ok(schedule) => {
            println!(
                "serial-check: txs={} makespan={} limit={} exceeded={}",
                schedule.assignments.len(),
                schedule.makespan,
                schedule.config.serial_limit,
                schedule.serial_limit_exceeded_at.is_some()
            );
            if let Some(tx_id) = schedule.serial_limit_exceeded_at {
                println!("first serial-limit failure: tx_id={tx_id}");
            }
            if let Some(path) = args.json.as_deref() {
                match serde_json::to_string_pretty(&schedule)
                    .map_err(|err| err.to_string())
                    .and_then(|json| fs::write(path, json).map_err(|err| err.to_string()))
                {
                    Ok(()) => {}
                    Err(err) => {
                        eprintln!("error: failed to write schedule: {err}");
                        return ExitCode::from(2);
                    }
                }
            }
            if schedule.serial_limit_exceeded_at.is_none() {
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

fn run_sweep(args: constellation_mcp_sim::cli::SweepArgs) -> ExitCode {
    match sim::sweep(&args) {
        Ok(report) => {
            for point in &report.points {
                println!(
                    "quorum={} max_latency_ms={} avg_eligible={:.2} avg_included={:.2} violations={}",
                    point.quorum,
                    point.max_latency_ms,
                    point.average_eligible_transactions,
                    point.average_included_transactions,
                    point.trials_with_violations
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
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(2)
        }
    }
}
