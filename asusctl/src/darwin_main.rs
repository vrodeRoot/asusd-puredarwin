//! Darwin/XNU CLI front-end for `asusctl`.
//!
//! Talks to `asusd` over the `rog-ipc` Unix socket instead of D-Bus. Commands
//! unsupported by the Darwin backend print a clear message and exit cleanly.

use std::error::Error;

use env_logger::Env;
use rog_aura::keyboard::{AuraPowerState, LaptopAuraPower};
use rog_aura::{AuraEffect, PowerZones};
use rog_ipc::Client;
use rog_platform::platform::PlatformProfile;
use serde_json::{json, Value};

use crate::aura_cli::{SetAuraBuiltin, SetAuraZoneEnabled};
use crate::cli_opts::*;

type Res<T> = Result<T, Box<dyn Error>>;

fn call(client: &mut Client, method: &str, params: Value) -> Res<Value> {
    client.call(method, params).map_err(|e| e.to_string().into())
}

fn connect() -> Res<Client> {
    Client::connect().map_err(|e| {
        let path = rog_ipc::socket_path();
        format!(
            "Could not connect to asusd at {}: {e}. Is asusd running?",
            path.display()
        )
        .into()
    })
}

pub fn run() {
    env_logger::Builder::from_env(Env::default().default_filter_or("warn,tracing=error"))
        .format_timestamp(None)
        .init();

    let parsed: CliStart = argh::from_env();
    if let Err(e) = dispatch(&parsed) {
        println!("\nError: {e}\n");
        print_info();
    }
}

fn print_info() {
    let dmi = dmi_id::DMIID::new().unwrap_or_default();
    println!("Software version: {}", env!("CARGO_PKG_VERSION"));
    println!("  Product family: {}", dmi.product_family.trim());
    println!("      Board name: {}", dmi.board_name.trim());
}

fn dispatch(parsed: &CliStart) -> Res<()> {
    let mut client = connect()?;
    let version = call(&mut client, "version", json!({}))?;
    let asusd_version = version.as_str().unwrap_or_default();
    let self_version = env!("CARGO_PKG_VERSION");
    if asusd_version != self_version {
        return Err(format!(
            "Version mismatch: asusctl = {self_version}, asusd = {asusd_version}"
        )
        .into());
    }

    match &parsed.command {
        CliCommand::Aura(a) => match &a.command {
            AuraSubCommand::Effect(mode) => handle_aura(&mut client, mode)?,
            AuraSubCommand::PowerTuf(p) => {
                let power = LaptopAuraPower {
                    states: vec![AuraPowerState {
                        zone: PowerZones::Keyboard,
                        boot: p.boot.unwrap_or(false),
                        awake: p.awake.unwrap_or(false),
                        sleep: p.sleep.unwrap_or(false),
                        shutdown: p.shutdown.unwrap_or(false),
                    }],
                };
                let res = call(&mut client, "aura_set_power", serde_json::to_value(power)?)?;
                print_aura_result(&res, "Aura power state updated");
            }
            AuraSubCommand::Power(p) => {
                let mut states = Vec::new();
                match &p.command {
                    Some(SetAuraZoneEnabled::Keyboard(z)) => states.push(AuraPowerState {
                        zone: PowerZones::Keyboard,
                        boot: z.boot,
                        awake: z.awake,
                        sleep: z.sleep,
                        shutdown: z.shutdown,
                    }),
                    Some(SetAuraZoneEnabled::Logo(z)) => states.push(AuraPowerState {
                        zone: PowerZones::Logo,
                        boot: z.boot,
                        awake: z.awake,
                        sleep: z.sleep,
                        shutdown: z.shutdown,
                    }),
                    Some(SetAuraZoneEnabled::Lightbar(z)) => states.push(AuraPowerState {
                        zone: PowerZones::Lightbar,
                        boot: z.boot,
                        awake: z.awake,
                        sleep: z.sleep,
                        shutdown: z.shutdown,
                    }),
                    Some(SetAuraZoneEnabled::Lid(z)) => states.push(AuraPowerState {
                        zone: PowerZones::Lid,
                        boot: z.boot,
                        awake: z.awake,
                        sleep: z.sleep,
                        shutdown: z.shutdown,
                    }),
                    Some(SetAuraZoneEnabled::RearGlow(z)) => states.push(AuraPowerState {
                        zone: PowerZones::RearGlow,
                        boot: z.boot,
                        awake: z.awake,
                        sleep: z.sleep,
                        shutdown: z.shutdown,
                    }),
                    Some(SetAuraZoneEnabled::Ally(z)) => states.push(AuraPowerState {
                        zone: PowerZones::Ally,
                        boot: z.boot,
                        awake: z.awake,
                        sleep: z.sleep,
                        shutdown: z.shutdown,
                    }),
                    None => {
                        println!("Specify a power zone (keyboard, logo, lightbar, lid, rear-glow, ally)");
                        return Ok(());
                    }
                }
                let power = LaptopAuraPower { states };
                let res = call(&mut client, "aura_set_power", serde_json::to_value(power)?)?;
                print_aura_result(&res, "Aura power state updated");
            }
        },
        CliCommand::Brightness(cmd) => handle_brightness(&mut client, cmd)?,
        CliCommand::Profile(cmd) => handle_profile(&mut client, cmd)?,
        CliCommand::Battery(cmd) => handle_battery(&mut client, cmd)?,
        CliCommand::Info(info) => handle_info(&mut client, info)?,
        CliCommand::Armoury(cmd) => handle_armoury(&mut client, cmd)?,
        CliCommand::FanCurve(_) => {
            println!("Fan-curve control is not supported on Darwin (no EC access)");
        }
        CliCommand::Backlight(_) => {
            println!("Screenpad backlight control is not supported on Darwin");
        }
        CliCommand::Anime(_) => {
            println!("AniMe Matrix control is not supported on Darwin");
        }
        CliCommand::Slash(_) => {
            println!("Slash LED bar control is not supported on Darwin");
        }
        CliCommand::Scsi(_) => {
            println!("SCSI LED control is not supported on Darwin");
        }
        CliCommand::XgmLed(_) => {
            println!("XG Mobile LED control is not supported on Darwin");
        }
    }
    Ok(())
}

fn print_aura_result(value: &Value, ok_msg: &str) {
    if value.get("sent").and_then(|v| v.as_bool()).unwrap_or(false) {
        println!("{ok_msg} (sent to HID device)");
    } else {
        println!("{ok_msg} (mock: no ASUS HID device)");
    }
}

fn handle_aura(client: &mut Client, mode: &LedModeCommand) -> Res<()> {
    const MODES: [&str; 12] = [
        "Static",
        "Breathe",
        "RainbowCycle",
        "RainbowWave",
        "Star",
        "Rain",
        "Highlight",
        "Laser",
        "Ripple",
        "Pulse",
        "Comet",
        "Flash",
    ];
    if mode.command.is_none() && !mode.prev_mode && !mode.next_mode {
        println!("Missing arg or command; run 'asusctl aura --help' for usage");
        println!("Available modes:");
        for m in MODES {
            println!("  {m}");
        }
        return Ok(());
    }
    if mode.next_mode && mode.prev_mode {
        println!("Please specify either next or previous");
        return Ok(());
    }
    if mode.next_mode || mode.prev_mode {
        let current = call(client, "aura_get_mode", json!({}))?;
        let cur = current
            .get("mode")
            .and_then(|v| v.as_str())
            .unwrap_or("Static");
        let pos = MODES.iter().position(|m| *m == cur).unwrap_or(0);
        let next = if mode.next_mode {
            (pos + 1) % MODES.len()
        } else {
            (pos + MODES.len() - 1) % MODES.len()
        };
        let target = MODES[next];
        call(client, "aura_set_mode", json!({"mode": target}))?;
        println!("Aura mode set to {target}");
        return Ok(());
    }
    if let Some(cmd) = mode.command.as_ref() {
        let effect: AuraEffect = AuraEffect::from(cmd);
        let mode_name = <&str>::from(&effect.mode);
        let value = serde_json::to_value(&effect)?;
        let res = call(client, "aura_set_effect", value)?;
        println!(
            "Aura effect set to {mode_name} (colour1={:?}, colour2={:?}, speed={:?})",
            effect.colour1, effect.colour2, effect.speed
        );
        print_aura_result(&res, "Aura effect");
    }
    Ok(())
}

fn handle_brightness(client: &mut Client, cmd: &BrightnessCommand) -> Res<()> {
    let current = call(client, "brightness_get", json!({}))?
        .as_u64()
        .unwrap_or(0) as u8;
    match &cmd.command {
        BrightnessSubCommand::Get(_) => {
            println!("Current keyboard led brightness: {}", current);
        }
        BrightnessSubCommand::Set(s) => {
            if let Some(level) = s.level.level() {
                call(client, "brightness_set", json!({"level": level}))?;
                println!("Keyboard led brightness set to {level}");
            } else {
                println!("Current keyboard led brightness: {}", current);
            }
        }
        BrightnessSubCommand::Next(_) => {
            let next = current.saturating_add(1).min(3);
            call(client, "brightness_set", json!({"level": next}))?;
            println!("Keyboard led brightness set to {next}");
        }
        BrightnessSubCommand::Prev(_) => {
            let prev = current.saturating_sub(1);
            call(client, "brightness_set", json!({"level": prev}))?;
            println!("Keyboard led brightness set to {prev}");
        }
    }
    Ok(())
}

fn handle_profile(client: &mut Client, cmd: &ProfileCommand) -> Res<()> {
    let choices: Vec<PlatformProfile> = call(client, "platform_profile_choices", json!({}))?
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.as_str().and_then(|s| s.parse().ok()))
        .collect();
    let current_str = call(client, "platform_profile_get", json!({}))?;
    let current: PlatformProfile = current_str
        .as_str()
        .unwrap_or("balanced")
        .parse()
        .unwrap_or(PlatformProfile::Balanced);

    match &cmd.command {
        ProfileSubCommand::Next(_) => {
            let next = PlatformProfile::next(current, &choices);
            call(client, "platform_profile_set", json!({"profile": <&str>::from(next)}))?;
            println!("Active profile: {next:?}");
        }
        ProfileSubCommand::Set(s) => {
            let name = <&str>::from(s.profile);
            if s.ac {
                call(client, "platform_profile_ac_set", json!({"profile": name}))?;
                println!("AC profile set to {:?}", s.profile);
            }
            if s.battery {
                call(client, "platform_profile_battery_set", json!({"profile": name}))?;
                println!("Battery profile set to {:?}", s.profile);
            }
            if !s.ac && !s.battery {
                call(client, "platform_profile_set", json!({"profile": name}))?;
                println!("Active profile: {:?}", s.profile);
            }
        }
        ProfileSubCommand::List(_) => {
            for p in &choices {
                println!("{p:?}");
            }
        }
        ProfileSubCommand::Get(_) => {
            let ac = call(client, "platform_profile_ac_get", json!({}))?;
            let bat = call(client, "platform_profile_battery_get", json!({}))?;
            println!("Active profile: {current:?}");
            println!();
            println!("AC profile {}", ac.as_str().unwrap_or("unknown"));
            println!("Battery profile {}", bat.as_str().unwrap_or("unknown"));
        }
        ProfileSubCommand::Tuning(t) => match t.enable {
            Some(v) => {
                call(client, "tuning_set", json!({"enable": v}))?;
                println!(
                    "Profile tuning {}",
                    if v { "enabled" } else { "disabled" }
                );
            }
            None => {
                let v = call(client, "tuning_get", json!({}))?;
                println!("Profile tuning: {}", v.as_bool().unwrap_or(false));
            }
        },
    }
    Ok(())
}

fn handle_battery(client: &mut Client, cmd: &BatteryCommand) -> Res<()> {
    match &cmd.command {
        BatterySubCommand::Limit(l) => {
            call(client, "charge_limit_set", json!({"limit": l.limit}))?;
            println!("Current battery charge limit: {}%", l.limit);
        }
        BatterySubCommand::OneShot(o) => {
            if let Some(p) = o.percent {
                call(client, "charge_limit_set", json!({"limit": p}))?;
                println!("Current battery charge limit: {}%", p);
            }
            let res = call(client, "one_shot_full_charge", json!({}))?;
            let base = res["base"].as_u64().unwrap_or(100);
            println!("One-shot full charge enabled: 100% (previous limit {base}% saved)");
        }
        BatterySubCommand::Info(_) => {
            let limit = call(client, "charge_limit_get", json!({}))?;
            println!("Current battery charge limit: {}%", limit);
        }
    }
    Ok(())
}

fn handle_info(client: &mut Client, info_opt: &InfoCommand) -> Res<()> {
    let info = call(client, "info", json!({}))?;
    println!("asusctl v{}", env!("CARGO_PKG_VERSION"));
    println!();
    print_info();
    println!();
    println!("Backend: {}", info["backend"].as_str().unwrap_or("unknown"));
    println!(
        "Platform profile: {}",
        info["platform_profile"].as_str().unwrap_or("unknown")
    );
    println!("Battery charge limit: {}%", info["charge_limit"]);
    println!(
        "Battery status: {}",
        info["battery_status"].as_str().unwrap_or("unknown")
    );
    if let Some(temp) = info["cpu_temp"].as_f64() {
        println!("CPU temperature: {temp:.1} C");
    }
    if let Some(temp) = info["gpu_temp"].as_f64() {
        println!("GPU temperature: {temp:.1} C");
    }
    if let Some(b) = info["brightness"].as_u64() {
        println!("Keyboard brightness: {b}");
    }
    if let Some(mode) = info["gpu_mode"].as_str() {
        println!("GPU mode: {mode}");
    }
    if let Some(mux) = info["gpu_mux"].as_u64() {
        println!("GPU MUX: {mux}");
    }
    if let Some(ac) = info["ac_online"].as_bool() {
        println!("AC online: {ac}");
    }
    if let Some(rpms) = info["fan_rpms"].as_array() {
        println!("Fan RPMs: {rpms:?}");
    }

    if info_opt.show_supported {
        let interfaces = call(client, "supported_interfaces", json!({}))?;
        let properties = call(client, "supported_properties", json!({}))?;
        println!("Supported Core Functions:\n{interfaces:#?}");
        println!("Supported Platform Properties:\n{properties:#?}");
    }
    Ok(())
}

fn handle_armoury(client: &mut Client, cmd: &ArmouryCommand) -> Res<()> {
    match &cmd.command {
        ArmourySubCommand::List(_) => {
            let list = call(client, "armoury_list", json!({}))?;
            let attrs = list.as_array().cloned().unwrap_or_default();
            if attrs.is_empty() {
                println!("No firmware attributes are available on Darwin");
                return Ok(());
            }
            println!("Available firmware attributes:");
            for attr in attrs {
                let name = attr["name"].as_str().unwrap_or("?");
                let value = match attr["value"].as_i64() {
                    Some(v) => v.to_string(),
                    None => "unavailable".to_string(),
                };
                let ro = if attr["read_only"].as_bool().unwrap_or(false) {
                    " [read-only]"
                } else {
                    ""
                };
                let help = attr["help"].as_str().unwrap_or("");
                println!("  {name} = {value}{ro}  {help}");
            }
        }
        ArmourySubCommand::Get(g) => {
            let res = call(client, "armoury_get", json!({"name": g.property}))?;
            println!("{} = {}", g.property, res);
        }
        ArmourySubCommand::Set(s) => {
            call(
                client,
                "armoury_set",
                json!({"name": s.property, "value": s.value}),
            )?;
            println!("{} = {}", s.property, s.value);
            if matches!(
                s.property.as_str(),
                "dgpu_disable" | "gpu_mux_mode"
            ) {
                println!("GPU mode change requires a reboot to take effect");
            }
        }
    }
    Ok(())
}

#[allow(dead_code)]
fn _keep_builtin(_: &SetAuraBuiltin) {}
