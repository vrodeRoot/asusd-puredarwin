//! Darwin stub for the Linux-only fan-curve CLI.
use argh::FromArgs;

#[derive(FromArgs, Debug)]
#[argh(subcommand, name = "fan-curve", description = "fan curve commands (unsupported on Darwin)")]
pub struct FanCurveCommand {}
