use std::collections::HashMap;
use std::io::{self, Write};
use std::process;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal;
use ptzoptics::{
    Direction, ExposureMode, FocusAction, ImageSetting, InfoQuery, Orientation, OsdAction,
    PositionMode, PtzCamera, SnapshotResolution, WhiteBalanceMode, ZoomAction,
};

#[derive(Parser)]
#[command(name = "ptzoptics", about = "Control PTZOptics cameras via HTTP API")]
struct Cli {
    /// Camera hostname or IP address
    #[arg(long, env = "PTZOPTICS_HOST")]
    host: String,

    /// Username for digest authentication
    #[arg(long, env = "PTZOPTICS_USER", default_value = "admin")]
    user: String,

    /// Password for digest authentication
    #[arg(long, env = "PTZOPTICS_PASSWORD", hide = true)]
    password: String,

    /// Accept invalid TLS certificates (required for self-signed certs)
    #[arg(long, short = 'k', env = "PTZOPTICS_INSECURE")]
    skip_certificate_validation: bool,

    /// Use plain HTTP instead of HTTPS
    #[arg(long, env = "PTZOPTICS_NO_TLS")]
    no_tls: bool,

    /// Standard logging levels to print, acceptable values are DEBUG, TRACE, INFO, WARN, ERROR
    #[arg(long = "log", env = "PTZOPTICS_LOG", default_value = "ERROR")]
    logging: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Pan/tilt the camera in a direction
    #[command(name = "move")]
    Move {
        /// Direction to move
        direction: Direction,

        /// Pan speed (1-24)
        #[arg(long, default_value_t = 12)]
        pan_speed: u8,

        /// Tilt speed (1-20)
        #[arg(long, default_value_t = 10)]
        tilt_speed: u8,
    },

    /// Interactive mode — control pan/tilt with arrow keys
    Interactive {
        /// Pan speed (1-24)
        #[arg(long, default_value_t = 12)]
        pan_speed: u8,

        /// Tilt speed (1-20)
        #[arg(long, default_value_t = 10)]
        tilt_speed: u8,

        /// Zoom speed (1-7)
        #[arg(long, default_value_t = 4)]
        zoom_speed: u8,
    },

    /// Stop all pan/tilt movement
    Stop,

    /// Zoom control
    Zoom {
        #[command(subcommand)]
        action: ZoomCmd,
    },

    /// Focus control
    Focus {
        #[command(subcommand)]
        action: FocusCmd,
    },

    /// Move camera to the HOME position
    Home,

    /// Perform pan/tilt mechanical reset
    Reset,

    /// Save or recall a preset position
    Preset {
        #[command(subcommand)]
        action: PresetCmd,
    },

    /// Move to an absolute or relative pan/tilt position
    Goto {
        /// Positioning mode
        #[arg(long, default_value = "abs")]
        mode: PositionMode,

        /// Pan speed (1-24)
        #[arg(long, default_value_t = 12)]
        pan_speed: u8,

        /// Tilt speed (1-20)
        #[arg(long, default_value_t = 10)]
        tilt_speed: u8,

        /// Pan position (positive = right, negative = left; range approx -2448..2448)
        #[arg(long)]
        pan: i16,

        /// Tilt position (positive = up, negative = down; range approx -431..1296)
        #[arg(long)]
        tilt: i16,
    },

    /// Adjust image settings
    Image {
        #[command(subcommand)]
        action: ImageCmd,
    },

    /// Set the exposure mode
    Exposure {
        /// Exposure mode
        mode: ExposureMode,
    },

    /// Set the white balance mode
    WhiteBalance {
        /// White balance mode
        mode: WhiteBalanceMode,
    },

    /// Take a JPEG snapshot and save to a file
    Snapshot {
        /// Output file path
        #[arg(default_value = "snapshot.jpg")]
        output: String,

        /// Snapshot resolution (change before capturing)
        #[arg(long)]
        resolution: Option<SnapshotResolution>,
    },

    /// Control the on-screen display menu
    Osd {
        /// OSD action
        action: OsdAction,
    },

    /// Query camera information
    Info {
        /// What to query
        query: InfoQuery,
    },

    /// Probe the camera for position-query endpoints
    Probe,
}

// -- Zoom sub-commands ------------------------------------------------------

#[derive(Subcommand)]
enum ZoomCmd {
    /// Zoom in or out continuously
    #[command(name = "move")]
    Move {
        /// Zoom direction
        action: ZoomAction,
        /// Zoom speed (1-7)
        #[arg(long, default_value_t = 4)]
        speed: u8,
    },
    /// Stop zooming
    Stop,
    /// Move directly to a zoom position
    To {
        /// Target position (0x0000 = full wide, 0x4000 = full tele, decimal)
        position: u16,
        /// Zoom speed (0-7)
        #[arg(long, default_value_t = 4)]
        speed: u8,
    },
}

// -- Focus sub-commands -----------------------------------------------------

#[derive(Subcommand)]
enum FocusCmd {
    /// Focus in or out continuously
    #[command(name = "move")]
    Move {
        /// Focus direction
        action: FocusAction,
        /// Focus speed (1-7)
        #[arg(long, default_value_t = 4)]
        speed: u8,
    },
    /// Stop focusing
    Stop,
    /// Lock the current focus position
    Lock,
    /// Unlock focus
    Unlock,
}

// -- Preset sub-commands ----------------------------------------------------

#[derive(Subcommand)]
enum PresetCmd {
    /// Save the current position to a preset slot
    Set {
        /// Preset number (0-89 or 100-254)
        number: u16,
    },
    /// Recall a saved preset position
    Call {
        /// Preset number (0-89 or 100-254)
        number: u16,
    },
}

// -- Image sub-commands -----------------------------------------------------

#[derive(Subcommand)]
enum ImageCmd {
    /// Adjust an image parameter (brightness, saturation, contrast, sharpness, hue)
    Set {
        /// Which setting to adjust
        setting: ImageSetting,
        /// Level (0-14)
        level: u8,
    },
    /// Enable or disable flip/mirror
    Orient {
        /// Orientation mode
        mode: Orientation,
        /// Enable (on) or disable (off)
        #[arg(value_parser = parse_on_off)]
        enabled: bool,
    },
    /// Reset all image settings to factory defaults
    Defaults,
}

// ---------------------------------------------------------------------------
// Interactive mode
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Action {
    Move(Direction),
    Zoom(ZoomAction),
    PanSpeedUp,
    PanSpeedDown,
    ZoomSpeedUp,
    ZoomSpeedDown,
    Quit,
}

fn default_keymap() -> HashMap<KeyCode, Action> {
    HashMap::from([
        (KeyCode::Up, Action::Move(Direction::Up)),
        (KeyCode::Down, Action::Move(Direction::Down)),
        (KeyCode::Left, Action::Move(Direction::Left)),
        (KeyCode::Right, Action::Move(Direction::Right)),
        (KeyCode::Char('+'), Action::Zoom(ZoomAction::In)),
        (KeyCode::Char('='), Action::Zoom(ZoomAction::In)),
        (KeyCode::Char('-'), Action::Zoom(ZoomAction::Out)),
        (KeyCode::Char('e'), Action::PanSpeedUp),
        (KeyCode::Char('q'), Action::PanSpeedDown),
        (KeyCode::Char('r'), Action::ZoomSpeedUp),
        (KeyCode::Char('w'), Action::ZoomSpeedDown),
        (KeyCode::Esc, Action::Quit),
    ])
}

/// Tracked camera position, updated after movement stops.
#[derive(Default)]
struct CameraPos {
    pan: Option<i16>,
    tilt: Option<i16>,
    zoom: Option<u16>,
}

impl CameraPos {
    /// Query the camera for current pan/tilt/zoom and update stored values.
    /// Failures are silently ignored (position just stays at its last known value).
    fn refresh(&mut self, cam: &PtzCamera) {
        if let Ok(resp) = cam.get_pan_tilt_position() {
            if let Some(v) = parse_key_hex(&resp, &["pan", "pan_pos", "panpos"]) {
                self.pan = Some(v as i16);
            }
            if let Some(v) = parse_key_hex(&resp, &["tilt", "tilt_pos", "tiltpos"]) {
                self.tilt = Some(v as i16);
            }
        }
        if let Ok(resp) = cam.get_zoom_position()
            && let Some(v) = parse_key_hex(&resp, &["zoom", "zoom_pos", "zoompos"])
        {
            self.zoom = Some(v);
        }
    }
}

/// Search a `key=VALUE` response for any of the given key names and parse the
/// value as a hex integer.  Falls back to decimal if hex parsing fails.
fn parse_key_hex(resp: &str, keys: &[&str]) -> Option<u16> {
    for line in resp.lines() {
        let line = line.trim();
        for &key in keys {
            if let Some(val) = line
                .strip_prefix(key)
                .and_then(|s| s.strip_prefix('='))
            {
                let val = val.trim();
                if let Ok(v) = u16::from_str_radix(val, 16) {
                    return Some(v);
                }
                if let Ok(v) = val.parse::<u16>() {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn fmt_i16_or_dash(v: Option<i16>) -> String {
    match v {
        Some(n) => format!("{n}"),
        None => "---".into(),
    }
}

fn fmt_zoom(v: Option<u16>) -> String {
    match v {
        Some(n) => format!("{n}"),
        None => "---".into(),
    }
}

fn run_interactive(cam: &PtzCamera, pan_speed: u8, tilt_speed: u8, zoom_speed: u8) -> Result<()> {
    let keymap = default_keymap();

    // Suppress logging — raw mode mangles newlines in log output.
    log::set_max_level(log::LevelFilter::Off);

    terminal::enable_raw_mode().context("failed to enable raw mode")?;
    let result = interactive_loop(cam, &keymap, pan_speed, tilt_speed, zoom_speed);
    terminal::disable_raw_mode().context("failed to disable raw mode")?;

    // Print on a fresh line after raw mode is off
    println!();
    result
}

/// Poll timeout — when no key arrives within this window after movement
/// started, we send a stop command. 150ms is short enough to feel responsive
/// but long enough for the terminal's key-repeat interval.
const IDLE_TIMEOUT: Duration = Duration::from_millis(150);

fn interactive_loop(
    cam: &PtzCamera,
    keymap: &HashMap<KeyCode, Action>,
    mut pan_speed: u8,
    tilt_speed: u8,
    mut zoom_speed: u8,
) -> Result<()> {
    let mut stdout = io::stdout();
    write!(stdout, "\r\n  Interactive PTZ control\r\n")?;
    write!(stdout, "  ─────────────────────\r\n")?;
    write!(stdout, "  Arrow keys : move camera\r\n")?;
    write!(stdout, "  + / =      : zoom in\r\n")?;
    write!(stdout, "  -          : zoom out\r\n")?;
    write!(stdout, "  e / q      : pan speed up / down\r\n")?;
    write!(stdout, "  r / w      : zoom speed up / down\r\n")?;
    write!(stdout, "  Esc        : quit\r\n\r\n")?;
    stdout.flush()?;

    let mut moving = false;
    let mut zooming = false;
    let mut pos = CameraPos::default();

    // Fetch initial position from camera.
    pos.refresh(cam);

    let print_status =
        |stdout: &mut io::Stdout, ps: u8, zs: u8, pos: &CameraPos| -> Result<()> {
            write!(
                stdout,
                "\r  pan spd: {ps:<2}  zoom spd: {zs:<2}  \
                 |  pan: {:<6}  tilt: {:<6}  zoom: {:<6}",
                fmt_i16_or_dash(pos.pan),
                fmt_i16_or_dash(pos.tilt),
                fmt_zoom(pos.zoom),
            )?;
            stdout.flush()?;
            Ok(())
        };
    print_status(&mut stdout, pan_speed, zoom_speed, &pos)?;

    loop {
        if !event::poll(IDLE_TIMEOUT).context("failed to poll terminal events")? {
            // No key arrived — stop anything that was active.
            let was_active = moving || zooming;
            if moving {
                cam.ptz_stop().context("stop failed")?;
                moving = false;
            }
            if zooming {
                cam.zoom_stop().context("zoom stop failed")?;
                zooming = false;
            }
            if was_active {
                pos.refresh(cam);
                print_status(&mut stdout, pan_speed, zoom_speed, &pos)?;
            }
            continue;
        }

        let ev = event::read().context("failed to read terminal event")?;

        let Event::Key(key) = ev else {
            continue;
        };

        if key.kind != KeyEventKind::Press {
            continue;
        }

        // Ctrl+C — always quit, regardless of keymap.
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            if moving {
                let _ = cam.ptz_stop();
            }
            if zooming {
                let _ = cam.zoom_stop();
            }
            break;
        }

        let Some(action) = keymap.get(&key.code) else {
            continue;
        };

        match action {
            Action::Quit => {
                if moving {
                    let _ = cam.ptz_stop();
                }
                if zooming {
                    let _ = cam.zoom_stop();
                }
                break;
            }
            Action::Move(dir) => {
                cam.pan_tilt(*dir, pan_speed, tilt_speed)
                    .context("move failed")?;
                moving = true;
            }
            Action::PanSpeedUp => {
                pan_speed = (pan_speed + 1).min(24);
                print_status(&mut stdout, pan_speed, zoom_speed, &pos)?;
            }
            Action::PanSpeedDown => {
                pan_speed = pan_speed.saturating_sub(1).max(1);
                print_status(&mut stdout, pan_speed, zoom_speed, &pos)?;
            }
            Action::ZoomSpeedUp => {
                zoom_speed = (zoom_speed + 1).min(7);
                print_status(&mut stdout, pan_speed, zoom_speed, &pos)?;
            }
            Action::ZoomSpeedDown => {
                zoom_speed = zoom_speed.saturating_sub(1).max(1);
                print_status(&mut stdout, pan_speed, zoom_speed, &pos)?;
            }
            Action::Zoom(z) => {
                cam.zoom(*z, zoom_speed).context("zoom failed")?;
                zooming = true;
            }
        }
    }

    Ok(())
}

fn parse_on_off(s: &str) -> std::result::Result<bool, String> {
    match s.to_lowercase().as_str() {
        "on" | "true" | "1" | "yes" => Ok(true),
        "off" | "false" | "0" | "no" => Ok(false),
        _ => Err(format!("expected on/off, got '{s}'")),
    }
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

fn main() {
    let cli = Cli::parse();

    let level = cli.logging.parse::<log::LevelFilter>().unwrap_or_else(|_| {
        eprintln!(
            "warning: invalid log level '{}', defaulting to ERROR",
            cli.logging
        );
        log::LevelFilter::Error
    });
    env_logger::Builder::new().filter_level(level).init();

    if let Err(e) = run(&cli) {
        eprintln!("error: {e:#}");
        process::exit(1);
    }
}

fn run(cli: &Cli) -> Result<()> {
    let cam = PtzCamera::with_options(
        &cli.host,
        &cli.user,
        &cli.password,
        !cli.no_tls,
        cli.skip_certificate_validation,
    )
    .context("failed to create camera client")?;

    match &cli.command {
        // -- PTZ movement ---------------------------------------------------
        Commands::Move {
            direction,
            pan_speed,
            tilt_speed,
        } => {
            let resp = cam
                .pan_tilt(*direction, *pan_speed, *tilt_speed)
                .context("move command failed")?;
            println!("{resp}");
        }
        Commands::Interactive {
            pan_speed,
            tilt_speed,
            zoom_speed,
        } => {
            run_interactive(&cam, *pan_speed, *tilt_speed, *zoom_speed)
                .context("interactive mode failed")?;
        }
        Commands::Stop => {
            let resp = cam.ptz_stop().context("stop command failed")?;
            println!("{resp}");
        }

        // -- Zoom -----------------------------------------------------------
        Commands::Zoom { action } => match action {
            ZoomCmd::Move { action, speed } => {
                let resp = cam.zoom(*action, *speed).context("zoom failed")?;
                println!("{resp}");
            }
            ZoomCmd::Stop => {
                let resp = cam.zoom_stop().context("zoom stop failed")?;
                println!("{resp}");
            }
            ZoomCmd::To { position, speed } => {
                let resp = cam.zoom_to(*speed, *position).context("zoom-to failed")?;
                println!("{resp}");
            }
        },

        // -- Focus ----------------------------------------------------------
        Commands::Focus { action } => match action {
            FocusCmd::Move { action, speed } => {
                let resp = cam.focus(*action, *speed).context("focus failed")?;
                println!("{resp}");
            }
            FocusCmd::Stop => {
                let resp = cam.focus_stop().context("focus stop failed")?;
                println!("{resp}");
            }
            FocusCmd::Lock => {
                let resp = cam.focus_lock(true).context("focus lock failed")?;
                println!("{resp}");
            }
            FocusCmd::Unlock => {
                let resp = cam.focus_lock(false).context("focus unlock failed")?;
                println!("{resp}");
            }
        },

        // -- Home & Reset ---------------------------------------------------
        Commands::Home => {
            let resp = cam.home().context("home command failed")?;
            println!("{resp}");
        }
        Commands::Reset => {
            let resp = cam.pt_reset().context("reset command failed")?;
            println!("{resp}");
        }

        // -- Presets --------------------------------------------------------
        Commands::Preset { action } => match action {
            PresetCmd::Set { number } => {
                let resp = cam.preset_set(*number).context("preset set failed")?;
                println!("{resp}");
            }
            PresetCmd::Call { number } => {
                let resp = cam.preset_call(*number).context("preset call failed")?;
                println!("{resp}");
            }
        },

        // -- Direct position ------------------------------------------------
        Commands::Goto {
            mode,
            pan_speed,
            tilt_speed,
            pan,
            tilt,
        } => {
            let resp = cam
                .goto_position(*mode, *pan_speed, *tilt_speed, *pan, *tilt)
                .context("goto command failed")?;
            println!("{resp}");
        }

        // -- Image ----------------------------------------------------------
        Commands::Image { action } => match action {
            ImageCmd::Set { setting, level } => {
                let resp = cam
                    .set_image(*setting, *level)
                    .context("image set failed")?;
                println!("{resp}");
            }
            ImageCmd::Orient { mode, enabled } => {
                let resp = cam
                    .set_orientation(*mode, *enabled)
                    .context("image orient failed")?;
                println!("{resp}");
            }
            ImageCmd::Defaults => {
                let resp = cam
                    .reset_image_defaults()
                    .context("image defaults failed")?;
                println!("{resp}");
            }
        },

        // -- Exposure & WB --------------------------------------------------
        Commands::Exposure { mode } => {
            let resp = cam.set_exposure(*mode).context("exposure failed")?;
            println!("{resp}");
        }
        Commands::WhiteBalance { mode } => {
            let resp = cam
                .set_white_balance(*mode)
                .context("white-balance failed")?;
            println!("{resp}");
        }

        // -- Snapshot -------------------------------------------------------
        Commands::Snapshot { output, resolution } => {
            if let Some(res) = resolution {
                cam.set_snapshot_resolution(*res)
                    .context("failed to set snapshot resolution")?;
            }
            let data = cam.snapshot().context("snapshot failed")?;
            std::fs::write(output, &data).with_context(|| format!("failed to write {output}"))?;
            println!("saved snapshot to {output} ({} bytes)", data.len());
        }

        // -- OSD ------------------------------------------------------------
        Commands::Osd { action } => {
            let resp = cam.osd(*action).context("OSD command failed")?;
            println!("{resp}");
        }

        // -- Info -----------------------------------------------------------
        Commands::Info { query } => {
            let resp = cam.info(*query).context("info query failed")?;
            println!("{resp}");
        }

        // -- Probe ----------------------------------------------------------
        Commands::Probe => {
            let endpoints = [
                // ptzctrl.cgi variants (this CGI responded before, just wrong command)
                "/cgi-bin/ptzctrl.cgi?ptzcmd&getptpos",
                "/cgi-bin/ptzctrl.cgi?ptzcmd&getzoompos",
                "/cgi-bin/ptzctrl.cgi?ptzcmd&getpos",
                "/cgi-bin/ptzctrl.cgi?ptzcmd&getptzinfo",
                "/cgi-bin/ptzctrl.cgi?ptzcmd&query",
                "/cgi-bin/ptzctrl.cgi?ptzcmd&pos",
                "/cgi-bin/ptzctrl.cgi?ptzcmd&info",
                "/cgi-bin/ptzctrl.cgi?ptzcmd&status",
                // param.cgi ptz-specific variants
                "/cgi-bin/param.cgi?get_pos",
                "/cgi-bin/param.cgi?get_ptz",
                "/cgi-bin/param.cgi?get_ptz_info",
                "/cgi-bin/param.cgi?get_ptz_conf",
                "/cgi-bin/param.cgi?get_ptz_status",
                "/cgi-bin/param.cgi?get_pantilt_conf",
                "/cgi-bin/param.cgi?get_zoom_conf",
                // other CGI scripts
                "/cgi-bin/ptz.cgi?action=getStatus",
                "/cgi-bin/ptz.cgi?action=getPosition",
                "/cgi-bin/ptzinfo.cgi",
                "/cgi-bin/status.cgi",
                "/ptz/position",
                "/api/PTZCtrl/channels/1/status",
            ];
            for ep in &endpoints {
                match cam.get(ep) {
                    Ok(body) => {
                        let body = body.trim();
                        if body.is_empty() {
                            println!("[OK empty]  {ep}");
                        } else {
                            let oneline = body.replace('\n', " | ");
                            println!("[OK]        {ep}\n            {oneline}");
                        }
                    }
                    Err(e) => {
                        println!("[ERR]       {ep}  ({e})");
                    }
                }
            }
        }
    }

    Ok(())
}
