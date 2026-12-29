//! Darwin stub for the Linux-only SCSI LED CLI.
use argh::FromArgs;

#[derive(FromArgs, Debug)]
#[argh(subcommand, name = "scsi", description = "scsi LED commands (unsupported on Darwin)")]
pub struct ScsiCommand {}
