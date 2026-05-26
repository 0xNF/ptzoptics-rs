use std::process;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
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
    env_logger::Builder::from_env(
        env_logger::Env::new()
            .filter("PTZOPTICS_LOG")
            .write_style("PTZOPTICS_LOG_STYLE"),
    )
    .filter_level(log::LevelFilter::Error)
    .init();

    let cli = Cli::parse();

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
    }

    Ok(())
}
