use log::{debug, info, trace, warn};
use reqwest::blocking::Client;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("server returned 401 without WWW-Authenticate header")]
    MissingAuthChallenge,

    #[error("digest authentication failed: {0}")]
    DigestAuth(#[from] digest_auth::Error),

    #[error("malformed response header: {0}")]
    InvalidHeader(#[from] reqwest::header::ToStrError),

    #[error("camera returned HTTP {status}: {body}")]
    Camera { status: u16, body: String },

    #[error("VISCA I/O error: {0}")]
    ViscaIo(#[from] io::Error),

    #[error("VISCA protocol error: unexpected response")]
    ViscaProtocol,

    #[error("{capability} is not supported on {model}")]
    Unsupported {
        model: &'static str,
        capability: &'static str,
    },
}

// ---------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
    LeftUp,
    RightUp,
    LeftDown,
    RightDown,
}

impl Direction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Left => "left",
            Self::Right => "right",
            Self::LeftUp => "leftup",
            Self::RightUp => "rightup",
            Self::LeftDown => "leftdown",
            Self::RightDown => "rightdown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum ZoomAction {
    In,
    Out,
}

impl ZoomAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::In => "zoomin",
            Self::Out => "zoomout",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum FocusAction {
    In,
    Out,
}

impl FocusAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::In => "focusin",
            Self::Out => "focusout",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum PositionMode {
    Abs,
    Rel,
}

impl PositionMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Abs => "abs",
            Self::Rel => "rel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum ImageSetting {
    Brightness,
    Saturation,
    Contrast,
    Sharpness,
    Hue,
}

impl ImageSetting {
    fn as_str(self) -> &'static str {
        match self {
            Self::Brightness => "bright",
            Self::Saturation => "saturation",
            Self::Contrast => "contrast",
            Self::Sharpness => "sharpness",
            Self::Hue => "hue",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum Orientation {
    Flip,
    Mirror,
}

impl Orientation {
    fn as_str(self) -> &'static str {
        match self {
            Self::Flip => "flip",
            Self::Mirror => "mirror",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum ExposureMode {
    Auto,
    Manual,
    Shutter,
    Iris,
    Bright,
}

impl ExposureMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Shutter => "shutter",
            Self::Iris => "iris",
            Self::Bright => "bright",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum WhiteBalanceMode {
    Auto,
    Indoor,
    Outdoor,
    OnePush,
    Manual,
    Var,
    Trigger,
}

impl WhiteBalanceMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Indoor => "indoor",
            Self::Outdoor => "outdoor",
            Self::OnePush => "onepush",
            Self::Manual => "manual",
            Self::Var => "var",
            Self::Trigger => "trigger",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum SnapshotResolution {
    #[cfg_attr(feature = "clap", value(name = "1080p"))]
    Full,
    #[cfg_attr(feature = "clap", value(name = "600p"))]
    Medium,
    #[cfg_attr(feature = "clap", value(name = "300p"))]
    Small,
}

impl SnapshotResolution {
    fn as_str(self) -> &'static str {
        match self {
            Self::Full => "1920x1080",
            Self::Medium => "960x600",
            Self::Small => "480x300",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum OsdAction {
    Open,
    Close,
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum InfoQuery {
    Device,
    Network,
    Video,
    Audio,
    Serial,
}

// ---------------------------------------------------------------------------
// Camera models & capabilities
// ---------------------------------------------------------------------------

/// Supported PTZOptics camera model families.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum CameraModel {
    /// PTZOptics G2 NDI series (e.g. PT30X-SE-WH-G3)
    #[cfg_attr(feature = "clap", value(name = "g2-ndi"))]
    G2Ndi,
}

impl CameraModel {
    /// Human-readable name for this model family.
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::G2Ndi => "PTZOptics G2 NDI",
        }
    }

    /// Check whether this model supports a given capability.
    pub fn supports(&self, cap: Capability) -> bool {
        match self {
            Self::G2Ndi => match cap {
                Capability::PanTilt
                | Capability::Zoom
                | Capability::Focus
                | Capability::Presets
                | Capability::ImageSettings
                | Capability::Exposure
                | Capability::WhiteBalance
                | Capability::Snapshot
                | Capability::Osd
                | Capability::Info
                | Capability::PositionQuery
                | Capability::Visca => true,
            },
        }
    }
}

/// Camera capabilities that vary across model families.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    /// Pan/tilt movement, stop, home, reset, and direct positioning
    PanTilt,
    /// Zoom in/out, stop, and direct zoom
    Zoom,
    /// Focus in/out, stop, and lock/unlock
    Focus,
    /// Preset save and recall
    Presets,
    /// Image adjustments (brightness, contrast, etc.) and orientation
    ImageSettings,
    /// Exposure mode control
    Exposure,
    /// White balance mode control
    WhiteBalance,
    /// JPEG snapshot capture
    Snapshot,
    /// On-screen display navigation
    Osd,
    /// Device/network/video/audio/serial queries
    Info,
    /// HTTP-based position queries
    PositionQuery,
    /// VISCA over TCP position queries
    Visca,
}

impl Capability {
    /// Human-readable name for error messages.
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::PanTilt => "pan/tilt",
            Self::Zoom => "zoom",
            Self::Focus => "focus",
            Self::Presets => "presets",
            Self::ImageSettings => "image settings",
            Self::Exposure => "exposure",
            Self::WhiteBalance => "white balance",
            Self::Snapshot => "snapshot",
            Self::Osd => "OSD",
            Self::Info => "info queries",
            Self::PositionQuery => "position queries",
            Self::Visca => "VISCA",
        }
    }
}

// ---------------------------------------------------------------------------
// Camera client
// ---------------------------------------------------------------------------

pub struct PtzCamera {
    model: CameraModel,
    client: Client,
    host: String,
    base_url: String,
    username: String,
    password: String,
}

impl PtzCamera {
    /// Create a new camera client using HTTPS and accepting invalid (self-signed) certs.
    pub fn new(model: CameraModel, host: &str, username: &str, password: &str) -> Result<Self, Error> {
        Self::with_options(model, host, username, password, true, true)
    }

    /// Create a camera client with explicit transport options.
    pub fn with_options(
        model: CameraModel,
        host: &str,
        username: &str,
        password: &str,
        use_https: bool,
        accept_invalid_certs: bool,
    ) -> Result<Self, Error> {
        let client = Client::builder()
            .danger_accept_invalid_certs(accept_invalid_certs)
            .timeout(Duration::from_secs(10))
            .build()?;

        let scheme = if use_https { "https" } else { "http" };
        let base_url = format!("{scheme}://{host}");
        info!(
            "camera client created: {base_url} (user={username}, accept_invalid_certs={accept_invalid_certs})"
        );
        Ok(Self {
            model,
            client,
            host: host.to_string(),
            base_url,
            username: username.to_string(),
            password: password.to_string(),
        })
    }

    // -----------------------------------------------------------------------
    // Capability check
    // -----------------------------------------------------------------------

    fn require(&self, cap: Capability) -> Result<(), Error> {
        if self.model.supports(cap) {
            Ok(())
        } else {
            Err(Error::Unsupported {
                model: self.model.display_name(),
                capability: cap.display_name(),
            })
        }
    }

    /// Returns the camera model.
    pub fn model(&self) -> CameraModel {
        self.model
    }

    // -----------------------------------------------------------------------
    // HTTP helpers (digest auth)
    // -----------------------------------------------------------------------

    /// Send an authenticated GET request, returning the raw response.
    fn send(&self, path: &str) -> Result<reqwest::blocking::Response, Error> {
        let url = format!("{}{}", self.base_url, path);
        debug!("GET {url}");

        let initial = self.client.get(&url).send()?;
        debug!("initial response: {}", initial.status());

        if initial.status() != reqwest::StatusCode::UNAUTHORIZED {
            return Self::check_status(initial);
        }

        // 401 — perform digest auth handshake
        debug!("received 401, performing digest auth handshake");
        let www_auth = initial
            .headers()
            .get("www-authenticate")
            .ok_or(Error::MissingAuthChallenge)?
            .to_str()?
            .to_string();
        trace!("WWW-Authenticate: {www_auth}");
        drop(initial);

        let context = digest_auth::AuthContext::new(&self.username, &self.password, path);
        let mut prompt = digest_auth::parse(&www_auth)?;
        let answer = prompt.respond(&context)?;
        trace!("Authorization: {}", answer.to_header_string());

        let resp = self
            .client
            .get(&url)
            .header("Authorization", answer.to_header_string())
            .send()?;
        debug!("authenticated response: {}", resp.status());

        Self::check_status(resp)
    }

    fn check_status(
        resp: reqwest::blocking::Response,
    ) -> Result<reqwest::blocking::Response, Error> {
        if resp.status().is_client_error() || resp.status().is_server_error() {
            let status = resp.status().as_u16();
            let body = resp.text().unwrap_or_default();
            warn!("camera returned HTTP {status}: {body}");
            return Err(Error::Camera { status, body });
        }
        Ok(resp)
    }

    fn send_text(&self, path: &str) -> Result<String, Error> {
        let body = self.send(path)?.text()?;
        trace!("response body: {body}");
        Ok(body)
    }

    fn send_bytes(&self, path: &str) -> Result<Vec<u8>, Error> {
        let bytes = self.send(path)?.bytes()?.to_vec();
        debug!("received {} bytes", bytes.len());
        Ok(bytes)
    }

    // -----------------------------------------------------------------------
    // Pan & Tilt
    // -----------------------------------------------------------------------

    /// Move the camera in the given direction.
    /// `pan_speed`: 1–24, `tilt_speed`: 1–20.
    pub fn pan_tilt(
        &self,
        direction: Direction,
        pan_speed: u8,
        tilt_speed: u8,
    ) -> Result<String, Error> {
        self.require(Capability::PanTilt)?;
        let ps = clamp_warn("pan_speed", pan_speed, 1, 24);
        let ts = clamp_warn("tilt_speed", tilt_speed, 1, 20);
        debug!(
            "pan_tilt: direction={:?} pan_speed={ps} tilt_speed={ts}",
            direction
        );
        self.send_text(&format!(
            "/cgi-bin/ptzctrl.cgi?ptzcmd&{}&{}&{}",
            direction.as_str(),
            ps,
            ts,
        ))
    }

    /// Stop all pan/tilt movement.
    pub fn ptz_stop(&self) -> Result<String, Error> {
        self.require(Capability::PanTilt)?;
        debug!("ptz_stop");
        self.send_text("/cgi-bin/ptzctrl.cgi?ptzcmd&ptzstop")
    }

    // -----------------------------------------------------------------------
    // Zoom
    // -----------------------------------------------------------------------

    /// Zoom in or out. `speed`: 1–7.
    pub fn zoom(&self, action: ZoomAction, speed: u8) -> Result<String, Error> {
        self.require(Capability::Zoom)?;
        let s = clamp_warn("zoom_speed", speed, 1, 7);
        debug!("zoom: action={:?} speed={s}", action);
        self.send_text(&format!(
            "/cgi-bin/ptzctrl.cgi?ptzcmd&{}&{}",
            action.as_str(),
            s,
        ))
    }

    /// Stop zooming.
    pub fn zoom_stop(&self) -> Result<String, Error> {
        self.require(Capability::Zoom)?;
        debug!("zoom_stop");
        self.send_text("/cgi-bin/ptzctrl.cgi?ptzcmd&zoomstop")
    }

    /// Move directly to a zoom position.
    /// `speed`: 0–7, `position`: 0x0000 (wide) – 0x4000 (tele).
    pub fn zoom_to(&self, speed: u8, position: u16) -> Result<String, Error> {
        self.require(Capability::Zoom)?;
        let s = clamp_warn("zoom_speed", speed, 0, 7);
        let p = position.min(0x4000);
        if p != position {
            warn!("zoom_position clamped: {position} -> {p}");
        }
        debug!("zoom_to: speed={s} position=0x{p:04X}");
        self.send_text(&format!(
            "/cgi-bin/ptzctrl.cgi?ptzcmd&zoomto&{}&{:04X}",
            s, p,
        ))
    }

    // -----------------------------------------------------------------------
    // Focus
    // -----------------------------------------------------------------------

    /// Focus in or out. `speed`: 1–7.
    pub fn focus(&self, action: FocusAction, speed: u8) -> Result<String, Error> {
        self.require(Capability::Focus)?;
        let s = clamp_warn("focus_speed", speed, 1, 7);
        debug!("focus: action={:?} speed={s}", action);
        self.send_text(&format!(
            "/cgi-bin/ptzctrl.cgi?ptzcmd&{}&{}",
            action.as_str(),
            s,
        ))
    }

    /// Stop focusing.
    pub fn focus_stop(&self) -> Result<String, Error> {
        self.require(Capability::Focus)?;
        debug!("focus_stop");
        self.send_text("/cgi-bin/ptzctrl.cgi?ptzcmd&focusstop")
    }

    /// Lock or unlock the focus.
    pub fn focus_lock(&self, lock: bool) -> Result<String, Error> {
        self.require(Capability::Focus)?;
        let action = if lock { "lock" } else { "unlock" };
        debug!("focus_lock: {action}");
        self.send_text(&format!("/cgi-bin/param.cgi?ptzcmd&{action}_mfocus"))
    }

    // -----------------------------------------------------------------------
    // Home & Reset
    // -----------------------------------------------------------------------

    /// Move camera to the HOME position.
    pub fn home(&self) -> Result<String, Error> {
        self.require(Capability::PanTilt)?;
        debug!("home");
        self.send_text("/cgi-bin/ptzctrl.cgi?ptzcmd&home")
    }

    /// Perform a pan/tilt mechanical reset.
    pub fn pt_reset(&self) -> Result<String, Error> {
        self.require(Capability::PanTilt)?;
        debug!("pt_reset");
        self.send_text("/cgi-bin/param.cgi?pan_tiltdrive_reset")
    }

    // -----------------------------------------------------------------------
    // Presets
    // -----------------------------------------------------------------------

    /// Save the current position as a preset.
    /// Valid numbers: 0–89, 100–254.
    pub fn preset_set(&self, number: u16) -> Result<String, Error> {
        self.require(Capability::Presets)?;
        debug!("preset_set: {number}");
        self.send_text(&format!("/cgi-bin/ptzctrl.cgi?ptzcmd&posset&{}", number,))
    }

    /// Recall (go to) a saved preset.
    pub fn preset_call(&self, number: u16) -> Result<String, Error> {
        self.require(Capability::Presets)?;
        debug!("preset_call: {number}");
        self.send_text(&format!("/cgi-bin/ptzctrl.cgi?ptzcmd&poscall&{}", number,))
    }

    // -----------------------------------------------------------------------
    // Direct position recall
    // -----------------------------------------------------------------------

    /// Move to an absolute or relative pan/tilt position.
    ///
    /// Positions are signed 16-bit values encoded as 4-digit hex:
    /// - Pan:  positive = right (max 0x0990), negative = left (min -0x0990)
    /// - Tilt: positive = up (max 0x0510), negative = down (min -0x01AF)
    pub fn goto_position(
        &self,
        mode: PositionMode,
        pan_speed: u8,
        tilt_speed: u8,
        pan: i16,
        tilt: i16,
    ) -> Result<String, Error> {
        self.require(Capability::PanTilt)?;
        let ps = clamp_warn("pan_speed", pan_speed, 1, 24);
        let ts = clamp_warn("tilt_speed", tilt_speed, 1, 20);
        debug!(
            "goto_position: mode={:?} pan_speed={ps} tilt_speed={ts} pan={pan} tilt={tilt}",
            mode
        );
        self.send_text(&format!(
            "/cgi-bin/ptzctrl.cgi?ptzcmd&{}&{}&{}&{:04X}&{:04X}",
            mode.as_str(),
            ps,
            ts,
            pan as u16,
            tilt as u16,
        ))
    }

    // -----------------------------------------------------------------------
    // Image settings
    // -----------------------------------------------------------------------

    /// Adjust an image setting (brightness, saturation, contrast, sharpness, hue).
    /// `level`: 0–14.
    pub fn set_image(&self, setting: ImageSetting, level: u8) -> Result<String, Error> {
        self.require(Capability::ImageSettings)?;
        let l = level.min(14);
        if l != level {
            warn!("image level clamped: {level} -> {l}");
        }
        debug!("set_image: setting={:?} level={l}", setting);
        self.send_text(&format!(
            "/cgi-bin/param.cgi?post_image_value&{}&{}",
            setting.as_str(),
            l,
        ))
    }

    /// Enable or disable flip / mirror.
    pub fn set_orientation(&self, mode: Orientation, enabled: bool) -> Result<String, Error> {
        self.require(Capability::ImageSettings)?;
        debug!("set_orientation: mode={:?} enabled={enabled}", mode);
        let v = u8::from(enabled);
        self.send_text(&format!(
            "/cgi-bin/param.cgi?post_image_value&{}&{}",
            mode.as_str(),
            v,
        ))
    }

    /// Reset all image settings to factory defaults.
    pub fn reset_image_defaults(&self) -> Result<String, Error> {
        self.require(Capability::ImageSettings)?;
        debug!("reset_image_defaults");
        self.send_text("/cgi-bin/param.cgi?get_image_default_conf")
    }

    /// Set the exposure mode.
    pub fn set_exposure(&self, mode: ExposureMode) -> Result<String, Error> {
        self.require(Capability::Exposure)?;
        debug!("set_exposure: mode={:?}", mode);
        self.send_text(&format!(
            "/cgi-bin/param.cgi?post_image_value&aemode&{}",
            mode.as_str(),
        ))
    }

    /// Set the white balance mode.
    pub fn set_white_balance(&self, mode: WhiteBalanceMode) -> Result<String, Error> {
        self.require(Capability::WhiteBalance)?;
        debug!("set_white_balance: mode={:?}", mode);
        self.send_text(&format!(
            "/cgi-bin/param.cgi?post_image_value&wbmode&{}",
            mode.as_str(),
        ))
    }

    // -----------------------------------------------------------------------
    // Snapshots
    // -----------------------------------------------------------------------

    /// Take a JPEG snapshot and return the raw image bytes.
    pub fn snapshot(&self) -> Result<Vec<u8>, Error> {
        self.require(Capability::Snapshot)?;
        debug!("snapshot");
        self.send_bytes("/snapshot.jpg")
    }

    /// Change the JPEG snapshot resolution.
    pub fn set_snapshot_resolution(&self, resolution: SnapshotResolution) -> Result<String, Error> {
        self.require(Capability::Snapshot)?;
        debug!("set_snapshot_resolution: {:?}", resolution);
        self.send_text(&format!(
            "/cgi-bin/snapshot.cgi?post_snapshot_conf&resolution={}",
            resolution.as_str(),
        ))
    }

    // -----------------------------------------------------------------------
    // OSD navigation
    // -----------------------------------------------------------------------

    /// Perform an OSD action (open/close menu, navigate, confirm, back).
    pub fn osd(&self, action: OsdAction) -> Result<String, Error> {
        self.require(Capability::Osd)?;
        debug!("osd: action={:?}", action);
        match action {
            OsdAction::Open => self.send_text("/cgi-bin/param.cgi?navigate_mode&OSD"),
            OsdAction::Close => self.send_text("/cgi-bin/param.cgi?navigate_mode&PTZ"),
            OsdAction::Confirm => self.send_text("/cgi-bin/param.cgi?navigate_mode&CONFIRM"),
            OsdAction::Back => self.send_text("/cgi-bin/param.cgi?navigate_mode&OSD_BACK"),
            OsdAction::Up | OsdAction::Down | OsdAction::Left | OsdAction::Right => {
                let dir = match action {
                    OsdAction::Up => "up",
                    OsdAction::Down => "down",
                    OsdAction::Left => "left",
                    OsdAction::Right => "right",
                    _ => unreachable!(),
                };
                self.send_text(&format!("/cgi-bin/ptzctrl.cgi?ptzcmd&{dir}"))
            }
        }
    }

    // -----------------------------------------------------------------------
    // Inquiries
    // -----------------------------------------------------------------------

    /// Query camera information.
    pub fn info(&self, query: InfoQuery) -> Result<String, Error> {
        self.require(Capability::Info)?;
        debug!("info: query={:?}", query);
        match query {
            InfoQuery::Video => self.send_text("/cgi-bin/param.cgi?get_media_video"),
            InfoQuery::Audio => self.send_text("/cgi-bin/param.cgi?get_media_audio"),
            InfoQuery::Network => self.send_text("/cgi-bin/param.cgi?get_network_conf"),
            InfoQuery::Device => self.send_text("/cgi-bin/param.cgi?get_device_conf"),
            InfoQuery::Serial => self.send_text("/cgi-bin/param.cgi?get_serial_number"),
        }
    }

    // -----------------------------------------------------------------------
    // Position queries
    // -----------------------------------------------------------------------

    /// Query the current pan/tilt position (raw response).
    pub fn get_pan_tilt_position(&self) -> Result<String, Error> {
        self.require(Capability::PositionQuery)?;
        debug!("get_pan_tilt_position");
        self.send_text("/cgi-bin/param.cgi?get_pantilt_position")
    }

    /// Query the current zoom position (raw response).
    pub fn get_zoom_position(&self) -> Result<String, Error> {
        self.require(Capability::PositionQuery)?;
        debug!("get_zoom_position");
        self.send_text("/cgi-bin/param.cgi?get_zoom_position")
    }

    // -----------------------------------------------------------------------
    // Raw HTTP (for endpoint discovery)
    // -----------------------------------------------------------------------

    /// Send an authenticated GET to an arbitrary path and return the response
    /// body as a string.  Useful for probing undocumented endpoints.
    pub fn get(&self, path: &str) -> Result<String, Error> {
        self.send_text(path)
    }

    // -----------------------------------------------------------------------
    // VISCA over TCP
    // -----------------------------------------------------------------------

    /// Query pan, tilt, and zoom positions via VISCA over TCP.
    ///
    /// PTZOptics cameras typically listen for VISCA on TCP port 5678.
    /// Returns `(pan, tilt, zoom)` where pan/tilt are signed positions and
    /// zoom ranges from 0x0000 (full wide) to 0x4000 (full tele).
    pub fn query_position_visca(&self, port: u16) -> Result<(i16, i16, u16), Error> {
        self.require(Capability::Visca)?;
        debug!("query_position_visca: {}:{port}", self.host);

        let timeout = Duration::from_secs(2);
        let addr = (self.host.as_str(), port)
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::AddrNotAvailable, "could not resolve host")
            })?;
        let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;

        // Pan/Tilt Position Inquiry: 81 09 06 12 FF
        // Response: 90 50 0w 0w 0w 0w 0z 0z 0z 0z FF
        stream.write_all(&[0x81, 0x09, 0x06, 0x12, 0xFF])?;
        let pt = visca_read_response(&mut stream)?;
        if pt.len() < 10 || pt[1] != 0x50 {
            return Err(Error::ViscaProtocol);
        }
        let pan = visca_decode_nibbles(&pt[2..6]) as i16;
        let tilt = visca_decode_nibbles(&pt[6..10]) as i16;

        // Zoom Position Inquiry: 81 09 04 47 FF
        // Response: 90 50 0p 0q 0r 0s FF
        stream.write_all(&[0x81, 0x09, 0x04, 0x47, 0xFF])?;
        let z = visca_read_response(&mut stream)?;
        if z.len() < 6 || z[1] != 0x50 {
            return Err(Error::ViscaProtocol);
        }
        let zoom = visca_decode_nibbles(&z[2..6]);

        debug!("VISCA position: pan={pan} tilt={tilt} zoom={zoom}");
        Ok((pan, tilt, zoom))
    }
}

/// Read a VISCA response (bytes up to and including the 0xFF terminator).
fn visca_read_response(stream: &mut TcpStream) -> Result<Vec<u8>, Error> {
    let mut buf = Vec::with_capacity(16);
    let mut byte = [0u8; 1];
    loop {
        stream.read_exact(&mut byte)?;
        buf.push(byte[0]);
        if byte[0] == 0xFF {
            break;
        }
    }
    trace!("VISCA response: {:02X?}", buf);
    Ok(buf)
}

/// Decode a 4-byte VISCA nibble-encoded value: `[0p, 0q, 0r, 0s]` → `0xpqrs`.
fn visca_decode_nibbles(bytes: &[u8]) -> u16 {
    (u16::from(bytes[0] & 0x0F) << 12)
        | (u16::from(bytes[1] & 0x0F) << 8)
        | (u16::from(bytes[2] & 0x0F) << 4)
        | u16::from(bytes[3] & 0x0F)
}

fn clamp_warn(name: &str, value: u8, min: u8, max: u8) -> u8 {
    let clamped = value.clamp(min, max);
    if clamped != value {
        warn!("{name} clamped: {value} -> {clamped} (valid range {min}..={max})");
    }
    clamped
}
