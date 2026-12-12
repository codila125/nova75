//! `nova75`: command-line control for the AULA NOVA75 keyboard.
#![allow(clippy::print_stdout, clippy::print_stderr)] // printing is this binary's job

mod args;

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{Context, bail};
use clap::Parser;
use jiff::ZonedDateTime;
use nova75::anim::{Preset, dim};
use nova75::layout::{self, KeyRef};
use nova75::{
    Direction, EffectConfig, Frames, HidTransport, Layer, Media, Modifiers, Nova75, Settings, State, clock,
    macros, remap,
};

use crate::args::{
    AnimArgs, AnimChoice, Cli, ClockArgs, Command, ImageArgs, LightArgs, MacroArgs, PerkeyArgs, RemapArgs,
    SettingsArgs,
};

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Command::Image(a) => image(&a),
        Command::Clock(a) => clock(&a),
        Command::Light(a) => light(&a),
        Command::Perkey(a) => perkey(&a),
        Command::Remap(a) => remap(&a),
        Command::Macro(a) => macro_(&a),
        Command::Settings(a) => settings(&a),
        Command::Anim(a) => anim(&a),
        Command::Keys => {
            keys();
            Ok(())
        }
        Command::State => state(),
        Command::Read => read(),
        Command::Probe => probe(),
    }
}

fn open() -> anyhow::Result<Nova75<HidTransport>> {
    Ok(Nova75::open()?)
}

fn image(a: &ImageArgs) -> anyhow::Result<()> {
    let frames = Frames::open(&a.path, a.fit).with_context(|| format!("reading {}", a.path.display()))?;
    if frames.truncated() {
        eprintln!("warning: truncated to {} frames (the keyboard's limit)", nova75::lcd::MAX_FRAMES);
    }
    if let Some(out) = &a.preview {
        let (first, _) = frames.iter().next().context("image has no frames")?;
        first.save(out).with_context(|| format!("writing {}", out.display()))?;
        println!("{} frame(s); preview written to {}", frames.len(), out.display());
        return Ok(());
    }
    println!("{} frame(s) -> slot {}", frames.len(), a.slot);
    let report = open()?.upload(&frames, a.slot, &a.path.display().to_string(), |i, n| {
        eprint!("\rpage {i}/{n}");
    })?;
    eprintln!();
    if report.unacknowledged > 0 {
        eprintln!("warning: {} of {} pages weren't acknowledged", report.unacknowledged, report.pages);
    }
    println!("done");
    Ok(())
}

fn clock(a: &ClockArgs) -> anyhow::Result<()> {
    let now = ZonedDateTime::now().datetime();
    if a.dry_run {
        println!("{}", hex(&clock::packet(now)?));
        return Ok(());
    }
    let reply = open()?.sync_clock(now)?;
    if a.verbose {
        println!("init  -> {}", hex(&reply.init[..11]));
        println!("data  -> {}", hex(&reply.data[..11]));
    }
    println!("clock set to {}", now.strftime("%Y-%m-%d %H:%M:%S %a"));
    Ok(())
}

fn light(a: &LightArgs) -> anyhow::Result<()> {
    let cfg = EffectConfig {
        effect: a.effect,
        color: a.color,
        rainbow: a.rainbow,
        brightness: a.brightness,
        speed: a.speed,
        direction: if a.reverse { Direction::Reverse } else { Direction::Forward },
    };
    if a.dry_run {
        println!("{}", hex(&cfg.packet()));
        return Ok(());
    }
    open()?.set_effect(&cfg)?;
    println!("set {}", a.effect);
    Ok(())
}

fn perkey(a: &PerkeyArgs) -> anyhow::Result<()> {
    if a.colors.is_empty() && a.all.is_none() {
        bail!("nothing to set; give --all and/or KEY=RRGGBB");
    }
    // Resolve names before opening the device so typos fail fast.
    let colors =
        a.colors.iter().map(|c| Ok((c.key.resolve()?, c.value))).collect::<nova75::Result<Vec<_>>>()?;
    open()?.set_key_colors(colors, a.all, a.brightness)?;
    println!("set {} keys", if a.all.is_some() { layout::keys().len() } else { a.colors.len() });
    Ok(())
}

fn remap(a: &RemapArgs) -> anyhow::Result<()> {
    let layer = if a.fn_layer { Layer::Fn } else { Layer::Normal };
    let mapping =
        a.remaps.iter().map(|r| Ok((r.key.resolve()?, r.value))).collect::<nova75::Result<Vec<_>>>()?;
    if a.dry_run {
        let table: BTreeMap<u8, _> = mapping.iter().map(|(k, act)| (k.key_index, *act)).collect();
        let bytes = remap::table(&table)?;
        for &idx in table.keys() {
            let i = usize::from(idx) * 4;
            println!("key_index {idx:3} @0x{i:03x}: {}", hex(&bytes[i..i + 4]));
        }
        return Ok(());
    }
    let count = mapping.len();
    open()?.remap(layer, mapping)?;
    let name = if a.fn_layer { "Fn" } else { "normal" };
    println!("{name} layer: {count} remap(s) set, all other keys default");
    Ok(())
}

fn macro_(a: &MacroArgs) -> anyhow::Result<()> {
    if a.dry_run {
        let compiled = a.macros.iter().map(|m| macros::compile(m)).collect::<nova75::Result<Vec<_>>>()?;
        for (offset, line) in macros::buffer(&compiled)?.chunks(16).enumerate() {
            println!("{:04x}: {}", offset * 16, hex(line));
        }
        return Ok(());
    }
    let packets = open()?.set_macros(&a.macros)?;
    if a.clear {
        println!("cleared all macros");
    } else {
        println!("uploaded {} macro(s) in {packets} packets", a.macros.len());
    }
    Ok(())
}

fn settings(a: &SettingsArgs) -> anyhow::Result<()> {
    let s = Settings {
        sleep: a.sleep,
        response: a.response,
        fn_switch: a.fn_switch,
        block_win: a.block_win,
        block_alt_f4: a.block_alt_f4,
        block_alt_tab: a.block_alt_tab,
    };
    if a.dry_run {
        let p = s.packet();
        println!("{} ... {}", hex(&p[..9]), hex(&p[62..]));
        return Ok(());
    }
    open()?.set_settings(s)?;
    println!(
        "sleep={} response=level {} fn_switch={} block win/alt+f4/alt+tab={}/{}/{}",
        s.sleep,
        s.response,
        u8::from(s.fn_switch),
        u8::from(s.block_win),
        u8::from(s.block_alt_f4),
        u8::from(s.block_alt_tab)
    );
    Ok(())
}

fn anim(a: &AnimArgs) -> anyhow::Result<()> {
    let (presets, seconds): (Vec<Preset>, Option<f32>) = match a.preset {
        AnimChoice::One(p) => (vec![p], a.seconds),
        AnimChoice::Showcase => (Preset::ALL.to_vec(), Some(a.seconds.unwrap_or(6.0))),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    ctrlc::set_handler(move || flag.store(true, Ordering::Relaxed)).context("installing Ctrl-C handler")?;

    let mut kb = open()?;
    let brightness = a.brightness.clamp(0.0, 1.0);
    let (mut frames, started) = (0_u32, Instant::now());
    let result = (|| -> anyhow::Result<()> {
        for preset in presets {
            let mut animation = preset.build(a.color, a.speed);
            let t0 = Instant::now();
            while !stop.load(Ordering::Relaxed) && seconds.is_none_or(|s| t0.elapsed().as_secs_f32() < s) {
                kb.live_frame(&dim(animation.frame(t0.elapsed().as_secs_f32()), brightness))?;
                frames += 1;
            }
        }
        Ok(())
    })();
    let elapsed = started.elapsed().as_secs_f32();
    if elapsed > 0.0 {
        eprintln!("{frames} frames in {elapsed:.1}s = {:.1} fps", f64::from(frames) / f64::from(elapsed));
    }
    if !a.keep {
        kb.set_effect(&EffectConfig { effect: a.restore, ..EffectConfig::default() })?;
    }
    result
}

fn keys() {
    let names: Vec<_> = layout::keys().iter().map(|k| k.name.as_str()).collect();
    println!("keys:      {}", names.join(" "));
    println!("targets:   {}", layout::extra_targets().collect::<Vec<_>>().join(" "));
    println!("modifiers: {}", Modifiers::names().collect::<Vec<_>>().join(" "));
    println!("media:     {}", Media::ALL.iter().map(|m| m.name()).collect::<Vec<_>>().join(" "));
    println!("macros:    macro:N or macro:N:LOOPS");
    println!("effects:   {}", nova75::Effect::ALL.iter().map(|e| e.name()).collect::<Vec<_>>().join(" "));
    println!("presets:   {} showcase", Preset::ALL.iter().map(|p| p.name()).collect::<Vec<_>>().join(" "));
}

fn state() -> anyhow::Result<()> {
    let st = State::load_default();
    if let Some(path) = st.path() {
        eprintln!("{}", path.display());
    }
    println!("{}", serde_json::to_string_pretty(st.snapshot())?);
    Ok(())
}

fn read() -> anyhow::Result<()> {
    let mut kb = Nova75::open()?;
    let remap: BTreeMap<String, String> = kb
        .read_remap()?
        .into_iter()
        .map(|(index, action)| {
            let key = layout::keys().iter().find(|k| k.key_index == index);
            (key.map_or_else(|| format!("#{index}"), |k| k.name.clone()), action.to_string())
        })
        .collect();
    // Each macro as steps (`text:hi`) when they reproduce it exactly, else as raw events.
    let stored_macros: BTreeMap<u8, Vec<String>> = kb
        .read_macros()?
        .into_iter()
        .map(|(index, events)| {
            let shown = macros::decompile(&events).map_or_else(
                || events.iter().map(ToString::to_string).collect(),
                |steps| steps.iter().map(ToString::to_string).collect(),
            );
            (index, shown)
        })
        .collect();
    let stored = serde_json::json!({
        "device": kb.read_info()?.to_string(),
        "settings": kb.read_settings()?,
        "lighting": kb.read_lighting()?,
        "remap": remap,
        "macros": stored_macros,
    });
    println!("{}", serde_json::to_string_pretty(&stored)?);
    Ok(())
}

fn probe() -> anyhow::Result<()> {
    use nova75::Transport;
    let mut transport = HidTransport::open()?;
    println!("{}", hex(&transport.get_feature()?[..8]));
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_nested_macros_and_assignments() {
        let cli = Cli::try_parse_from([
            "nova75",
            "macro",
            "--macro",
            "text:hi",
            "--macro",
            "key:cmd+c",
            "delay:50",
        ])
        .unwrap();
        let Command::Macro(m) = cli.command else { panic!("expected macro") };
        assert_eq!(m.macros.len(), 2);
        assert_eq!(m.macros[1].len(), 2);

        let cli = Cli::try_parse_from(["nova75", "remap", "capslock=ctrl", "f1=mute", "--fn"]).unwrap();
        let Command::Remap(r) = cli.command else { panic!("expected remap") };
        assert!(r.fn_layer);
        assert_eq!(r.remaps[0].key, "capslock");

        assert!(Cli::try_parse_from(["nova75", "light", "static", "-b", "6"]).is_err());
        assert!(Cli::try_parse_from(["nova75", "remap", "end=nokey"]).is_err());
    }
}
