//! Command-line arguments.

use std::path::PathBuf;
use std::str::FromStr;

use clap::{Arg, ArgAction, ArgMatches, Args, FromArgMatches, Parser, Subcommand, value_parser};
use nova75::anim::Preset;
use nova75::{Action, Effect, Fit, Level, Response, Rgb, Sleep, Step};

/// Control the AULA NOVA75 keyboard over USB.
#[derive(Debug, Parser)]
#[command(version, about, propagate_version = true)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Upload an image or GIF (up to 107 frames) to the 240×135 screen.
    Image(ImageArgs),
    /// Set the screen clock to the local time.
    Clock(ClockArgs),
    /// Set a built-in lighting effect.
    Light(LightArgs),
    /// Set per-key colours.
    Perkey(PerkeyArgs),
    /// Remap keys. Each call replaces the whole layer.
    Remap(RemapArgs),
    /// Store macros (bind with `nova75 remap KEY=macro:N`).
    Macro(MacroArgs),
    /// Set sleep time, key response and key blocking.
    Settings(SettingsArgs),
    /// Play an animated lighting preset (Ctrl-C to stop).
    Anim(AnimArgs),
    /// List key names, remap targets, effects and presets.
    Keys,
    /// Show what was last applied through this tool.
    State,
    /// Read the settings stored on the keyboard: identity, function settings, lighting and remaps.
    Read,
    /// Check the connection by reading one raw config report.
    Probe,
}

#[derive(Debug, Args)]
pub(crate) struct ImageArgs {
    /// PNG, JPEG or GIF file.
    pub(crate) path: PathBuf,
    /// `fill` crops to fill the screen, `pad` letterboxes.
    #[arg(long, default_value_t = Fit::Fill)]
    pub(crate) fit: Fit,
    /// Image slot.
    #[arg(long, default_value_t = 1)]
    pub(crate) slot: u8,
    /// Write the resized first frame to this PNG instead of uploading.
    #[arg(long, value_name = "PNG")]
    pub(crate) preview: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub(crate) struct ClockArgs {
    /// Print the keyboard's replies.
    #[arg(short, long)]
    pub(crate) verbose: bool,
    /// Print the packet without sending it.
    #[arg(long)]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Args)]
pub(crate) struct LightArgs {
    /// Effect name (see `nova75 keys`).
    pub(crate) effect: Effect,
    /// Colour as RRGGBB.
    #[arg(short, long, default_value_t = Rgb::WHITE)]
    pub(crate) color: Rgb,
    /// Multicolour instead of --color.
    #[arg(short, long)]
    pub(crate) rainbow: bool,
    /// Brightness 0–5.
    #[arg(short, long, default_value_t = Level::MAX)]
    pub(crate) brightness: Level,
    /// Speed 0–5.
    #[arg(short, long, default_value_t = Level::DEFAULT_SPEED)]
    pub(crate) speed: Level,
    /// Reverse the direction of moving effects.
    #[arg(short = 'd', long)]
    pub(crate) reverse: bool,
    /// Print the packet without sending it.
    #[arg(long)]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Args)]
pub(crate) struct PerkeyArgs {
    /// KEY=RRGGBB pairs, e.g. `w=ff0000`.
    #[arg(value_name = "KEY=COLOR")]
    pub(crate) colors: Vec<Assign<Rgb>>,
    /// Colour for every key not listed (otherwise they're off).
    #[arg(long, value_name = "RRGGBB")]
    pub(crate) all: Option<Rgb>,
    /// Brightness 0–5.
    #[arg(short, long, default_value_t = Level::MAX)]
    pub(crate) brightness: Level,
}

#[derive(Debug, Args)]
#[command(after_help = "Examples: capslock=ctrl  end=cmd+c  f1=mute  f2=macro:0  --reset")]
pub(crate) struct RemapArgs {
    /// KEY=ACTION pairs; ACTION is a key, mod+key, media key, `macro:N[:LOOPS]` or default.
    #[arg(value_name = "KEY=ACTION", required_unless_present = "reset")]
    pub(crate) remaps: Vec<Assign<Action>>,
    /// Edit the Fn layer instead of the normal layer.
    #[arg(long = "fn")]
    pub(crate) fn_layer: bool,
    /// Clear every remap on the layer.
    #[arg(long, conflicts_with = "remaps")]
    pub(crate) reset: bool,
    /// Print the table slots without sending.
    #[arg(long)]
    pub(crate) dry_run: bool,
}

/// `nova75 macro`. Implemented by hand because each `--macro` takes several steps and derive
/// can't keep the groups apart (`Vec<Vec<T>>` is still unstable in clap's derive).
#[derive(Debug)]
pub(crate) struct MacroArgs {
    /// Steps per macro; index = macro number.
    pub(crate) macros: Vec<Vec<Step>>,
    /// Delete all stored macros.
    pub(crate) clear: bool,
    /// Print the buffer without sending.
    pub(crate) dry_run: bool,
}

impl Args for MacroArgs {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        cmd.arg(
            Arg::new("macro")
                .long("macro")
                .value_name("STEP")
                .num_args(1..)
                .action(ArgAction::Append)
                .value_parser(value_parser!(Step))
                .required_unless_present("clear")
                .help("One macro's steps: text:..., key:..., delay:MS. Repeat for macro 0, 1, 2, …"),
        )
        .arg(
            Arg::new("clear")
                .long("clear")
                .action(ArgAction::SetTrue)
                .conflicts_with("macro")
                .help("Delete all stored macros"),
        )
        .arg(
            Arg::new("dry_run")
                .long("dry-run")
                .action(ArgAction::SetTrue)
                .help("Print the buffer without sending"),
        )
        .after_help("Example: --macro text:hello --macro key:cmd+c delay:50 key:cmd+v")
    }

    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        Self::augment_args(cmd)
    }
}

impl FromArgMatches for MacroArgs {
    fn from_arg_matches(m: &ArgMatches) -> Result<Self, clap::Error> {
        let macros = m
            .get_occurrences::<Step>("macro")
            .map_or_else(Vec::new, |groups| groups.map(|steps| steps.cloned().collect()).collect());
        Ok(Self { macros, clear: m.get_flag("clear"), dry_run: m.get_flag("dry_run") })
    }

    fn update_from_arg_matches(&mut self, m: &ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(m)?;
        Ok(())
    }
}

#[derive(Debug, Args)]
#[allow(clippy::struct_excessive_bools)] // independent on/off flags
pub(crate) struct SettingsArgs {
    /// Auto-sleep: never, 1m, 5m or 30m.
    #[arg(long)]
    pub(crate) sleep: Sleep,
    /// Key response level 1 (fastest) – 5; raise it if keys chatter.
    #[arg(long)]
    pub(crate) response: Response,
    /// Enable the driver's "Fn switch" option.
    #[arg(long)]
    pub(crate) fn_switch: bool,
    /// Disable the Win/Cmd key.
    #[arg(long)]
    pub(crate) block_win: bool,
    /// Disable Alt+F4.
    #[arg(long)]
    pub(crate) block_alt_f4: bool,
    /// Disable Alt+Tab.
    #[arg(long)]
    pub(crate) block_alt_tab: bool,
    /// Print the packet without sending it.
    #[arg(long)]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Args)]
pub(crate) struct AnimArgs {
    /// A preset name, or `showcase` to cycle through all of them.
    pub(crate) preset: AnimChoice,
    /// Colour for breathe and twinkle.
    #[arg(short, long, default_value_t = Rgb::WHITE)]
    pub(crate) color: Rgb,
    /// Speed multiplier.
    #[arg(short, long, default_value_t = 1.0)]
    pub(crate) speed: f32,
    /// Brightness 0.0–1.0.
    #[arg(short, long, default_value_t = 1.0)]
    pub(crate) brightness: f32,
    /// Stop after this many seconds (showcase: per preset, default 6).
    #[arg(short = 't', long)]
    pub(crate) seconds: Option<f32>,
    /// On exit, keep the last frame instead of restoring a built-in effect.
    #[arg(long)]
    pub(crate) keep: bool,
    /// Built-in effect to restore on exit (rainbow).
    #[arg(long, default_value_t = Effect::Rolling)]
    pub(crate) restore: Effect,
}

/// `preset` or `showcase`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum AnimChoice {
    One(Preset),
    Showcase,
}

impl FromStr for AnimChoice {
    type Err = nova75::Error;

    fn from_str(s: &str) -> nova75::Result<Self> {
        if s.eq_ignore_ascii_case("showcase") { Ok(Self::Showcase) } else { s.parse().map(Self::One) }
    }
}

/// A `KEY=VALUE` argument.
#[derive(Clone, Debug)]
pub(crate) struct Assign<T> {
    pub(crate) key: String,
    pub(crate) value: T,
}

impl<T: FromStr<Err = nova75::Error>> FromStr for Assign<T> {
    type Err = nova75::Error;

    fn from_str(s: &str) -> nova75::Result<Self> {
        let (key, value) = s
            .split_once('=')
            .ok_or_else(|| nova75::Error::Invalid(format!("expected KEY=VALUE, got {s:?}")))?;
        Ok(Self { key: key.to_ascii_lowercase(), value: value.parse()? })
    }
}
