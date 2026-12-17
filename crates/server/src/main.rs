//! `undermere-server`: host one Undermere world for joining clients.
//!
//! Usage: undermere-server [--port 7777] [--seed 7]
//!        [--width 2400] [--height 600] [--radius 3] [--max-players 100]

use std::net::TcpListener;
use std::process::ExitCode;

use undermere_server::{serve, ServerConfig};

fn main() -> ExitCode {
    let mut port: u16 = 7777;
    let mut config = ServerConfig::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--help" || flag == "-h" {
            println!(
                "usage: undermere-server [--port 7777] [--seed 7] \
                 [--width 2400] [--height 600] [--radius 3] [--max-players 100]"
            );
            return ExitCode::SUCCESS;
        }
        let Some(value) = args.get(i + 1) else {
            eprintln!("missing value for {flag}");
            return ExitCode::FAILURE;
        };
        let parsed = match flag {
            "--port" => value.parse().map(|v| port = v).map_err(|_| ()),
            "--seed" => value.parse().map(|v| config.seed = v).map_err(|_| ()),
            "--width" => value.parse().map(|v| config.width = v).map_err(|_| ()),
            "--height" => value.parse().map(|v| config.height = v).map_err(|_| ()),
            "--radius" => value
                .parse()
                .map(|v| config.view_radius = v)
                .map_err(|_| ()),
            "--max-players" => value
                .parse()
                .map(|v| config.max_players = v)
                .map_err(|_| ()),
            _ => {
                eprintln!("unknown flag {flag} (try --help)");
                return ExitCode::FAILURE;
            }
        };
        if parsed.is_err() {
            eprintln!("bad value for {flag}: {value}");
            return ExitCode::FAILURE;
        }
        i += 2;
    }
    if config.width < 64 || config.height < 64 {
        eprintln!("world must be at least 64x64 tiles");
        return ExitCode::FAILURE;
    }
    let listener = match TcpListener::bind(("0.0.0.0", port)) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("cannot bind port {port}: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "undermere-server listening on port {port}: seed {} world {}x{} view radius {} max players {}",
        config.seed, config.width, config.height, config.view_radius, config.max_players
    );
    match serve(listener, config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("server error: {e}");
            ExitCode::FAILURE
        }
    }
}
