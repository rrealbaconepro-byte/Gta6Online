//! Standalone CLI entrypoint for the GTA 6 Online dedicated server (`gta6-server`).

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use g6mp_server::{DedicatedServer, ServerConfig};

fn parse_args() -> Result<ServerConfig, String> {
    let mut cfg = ServerConfig::default();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" => {
                let val = args.next().ok_or("--bind requires an address (e.g. 0.0.0.0:7777)")?;
                cfg.bind_addr = val.parse().map_err(|e| format!("invalid --bind '{val}': {e}"))?;
            }
            "--tick-rate" => {
                let val = args.next().ok_or("--tick-rate requires a number")?;
                cfg.tick_rate = val.parse().map_err(|e| format!("invalid --tick-rate: {e}"))?;
            }
            "--max-players" => {
                let val = args.next().ok_or("--max-players requires a number")?;
                cfg.max_players = val
                    .parse()
                    .map_err(|e| format!("invalid --max-players: {e}"))?;
            }
            "--interest-radius" => {
                let val = args.next().ok_or("--interest-radius requires a float")?;
                cfg.interest_radius = val
                    .parse()
                    .map_err(|e| format!("invalid --interest-radius: {e}"))?;
            }
            "--timeout-secs" => {
                let val = args.next().ok_or("--timeout-secs requires seconds")?;
                let secs: u64 = val
                    .parse()
                    .map_err(|e| format!("invalid --timeout-secs: {e}"))?;
                cfg.client_timeout = Duration::from_secs(secs);
            }
            "--motd" => {
                cfg.motd = args.next().ok_or("--motd requires a message")?;
            }
            "-h" | "--help" => {
                println!(
                    "gta6-server - Standalone Dedicated Multiplayer Server (G6MP)\n\n\
                     USAGE:\n  gta6-server [OPTIONS]\n\n\
                     OPTIONS:\n  \
                       --bind <ADDR>             UDP bind address (default: 0.0.0.0:7777)\n  \
                       --tick-rate <HZ>          Simulation tick rate (default: 30)\n  \
                       --max-players <N>         Maximum concurrent players (default: 64)\n  \
                       --interest-radius <M>     Spatial sync radius in meters, 0=global (default: 500)\n  \
                       --timeout-secs <S>        Client idle timeout in seconds (default: 15)\n  \
                       --motd <TEXT>             Message of the day\n  \
                       -h, --help                Show this help"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(cfg)
}

fn main() {
    let config = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}\nRun with --help for usage.");
            std::process::exit(2);
        }
    };

    let mut server = match DedicatedServer::bind(config) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("failed to bind server: {e}");
            std::process::exit(1);
        }
    };

    let running = Arc::new(AtomicBool::new(true));
    if let Err(e) = server.run(running) {
        eprintln!("server runtime error: {e}");
        std::process::exit(1);
    }
}
