//! `mogwai-beads` binary: serves the built UI and the WebSocket server on a
//! single port.
//!
//! # Usage
//! ```sh
//! mogwai-beads [--addr 127.0.0.1:8080] [--ui-dist ./dist] [--beads-dir ~/.beads]
//! ```
//!
//! Build the UI first with `trunk build` (see `Trunk.toml` / `index.html`),
//! then run this binary.

use std::net::SocketAddr;
use std::path::PathBuf;

use mogwai_beads_server::ServeOptions;

#[derive(Debug)]
struct Args {
    addr: SocketAddr,
    ui_dist: PathBuf,
    beads_dir: Option<PathBuf>,
}

fn parse_args() -> Result<Args, Box<dyn std::error::Error>> {
    let mut args = pargs::Args::from_env();
    let addr = args
        .value::<String>("--addr")
        .transpose()?
        .map(|s| s.parse::<SocketAddr>())
        .transpose()?;
    let ui_dist = args
        .value::<String>("--ui-dist")
        .transpose()?
        .map(PathBuf::from);
    let beads_dir = args
        .value::<String>("--beads-dir")
        .transpose()?
        .map(PathBuf::from);
    Ok(Args {
        addr: addr.unwrap_or_else(|| {
            mogwai_beads_wire::DEFAULT_ADDR
                .parse()
                .expect("DEFAULT_ADDR is valid")
        }),
        ui_dist: ui_dist.unwrap_or_else(|| PathBuf::from("./dist")),
        beads_dir,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args()?;
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init()
        .ok();

    let opts = ServeOptions {
        addr: args.addr,
        ui_dist: args.ui_dist,
        beads_dir: args.beads_dir,
    };

    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(mogwai_beads_server::run(opts))?;
    Ok(())
}

// Minimal argv parser so we don't pull in clap for a three-flag binary.
mod pargs {
    pub struct Args {
        iter: std::vec::IntoIter<String>,
    }

    impl Args {
        pub fn from_env() -> Self {
            let raw: Vec<String> = std::env::args().skip(1).collect();
            Self {
                iter: raw.into_iter(),
            }
        }

        /// Return the value following the given flag, if present.
        pub fn value<T: std::str::FromStr>(&mut self, flag: &str) -> Option<Result<T, T::Err>> {
            let mut peek = self.iter.clone();
            while let Some(arg) = peek.next() {
                if arg == flag {
                    let val = peek.next();
                    self.iter = peek;
                    return val.map(|v| v.parse::<T>());
                }
            }
            None
        }
    }
}