//! Darwin stub for the Linux-only Slash LED bar CLI.
use argh::FromArgs;

#[derive(FromArgs, Debug)]
#[argh(subcommand, name = "slash", description = "slash ledbar commands (unsupported on Darwin)")]
pub struct SlashCommand {}
