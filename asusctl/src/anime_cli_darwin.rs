//! Darwin stub for the Linux-only AniMe Matrix CLI.
use argh::FromArgs;

#[derive(FromArgs, Debug)]
#[argh(subcommand, name = "anime", description = "anime commands (unsupported on Darwin)")]
pub struct AnimeCommand {}
