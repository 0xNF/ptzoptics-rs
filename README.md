
---

# ptzoptics

Rust CLI and library for controlling PTZOptics cameras over their HTTP CGI API.

> **WARNING**: This code was AI-generated with minimal human oversight. Here be dragons, maybe.


# To play the Video Stream:
`ffplay -rtsp_transport tcp "rtsp://192.168.100.88:554/1"`

## Supported cameras

| Model                    | Generation | API reference                                              |
| ------------------------ | ---------- | ---------------------------------------------------------- |
| PTZOptics PT30X-SE-WH-G3 | G2 NDI     | [docs/g2_ndi_control_api.txt](docs/g2_ndi_control_api.txt) |

## Architecture

The crate is split into a **library** (`src/lib.rs`) and a **binary** (`src/main.rs`).
The library is designed to be linked independently into other Rust projects --
it exposes `PtzCamera` and all the associated types without pulling in CLI-specific
dependencies at runtime.

## Building

```sh
cargo build --release
```

The binary is written to `target/release/ptzoptics`.

## Configuration

Connection parameters can be passed as flags or set as environment variables.
Using env vars avoids repeating credentials on every invocation:

```sh
export PTZOPTICS_HOST=192.168.1.100
export PTZOPTICS_USER=admin          # default: admin
export PTZOPTICS_PASSWORD=secret
export PTZOPTICS_INSECURE=1          # accept self-signed TLS certs
export PTZOPTICS_NO_TLS=1            # use plain HTTP (omit for HTTPS)
```

Or pass them inline:

```sh
ptzoptics --host 192.168.1.100 --password secret -k <command>
```

### Authentication

These cameras use **HTTP Digest authentication** (not Basic auth).
The library handles the challenge-response handshake automatically.

### TLS

Most PTZOptics cameras serve HTTPS with a self-signed certificate.
Pass `-k` / `--skip-certificate-validation` (or set `PTZOPTICS_INSECURE=1`)
to accept it. Use `--no-tls` if the camera is configured for plain HTTP.

## CLI usage

### Pan / tilt

`move` starts **continuous movement** -- the camera keeps moving until you
send `stop`. The speed flags control velocity, not distance.

```sh
ptzoptics move up
ptzoptics move left-down --pan-speed 20 --tilt-speed 15
ptzoptics stop
```

| Flag           | Range   | Default |
| -------------- | ------- | ------- |
| `--pan-speed`  | 1 -- 24 | 12      |
| `--tilt-speed` | 1 -- 20 | 10      |

Directions: `up`, `down`, `left`, `right`, `left-up`, `right-up`, `left-down`, `right-down`.

### Direct positioning

To move the camera to a specific position and have it stop automatically, use
`goto` instead of `move`:

```sh
# Absolute position (positive = right/up, negative = left/down)
ptzoptics goto --pan 500 --tilt 200

# Relative offset from current position
ptzoptics goto --mode rel --pan -100 --tilt 50

# Custom speed
ptzoptics goto --pan 0 --tilt 0 --pan-speed 24 --tilt-speed 20
```

Pan range: roughly -2448 to 2448. Tilt range: roughly -431 to 1296.

### Zoom

```sh
ptzoptics zoom move in --speed 5     # continuous zoom in
ptzoptics zoom move out              # continuous zoom out (default speed 4)
ptzoptics zoom stop                  # stop zooming

# Jump directly to a zoom level (0 = full wide, 16384 = full tele)
ptzoptics zoom to 8192 --speed 3
```

### Focus

```sh
ptzoptics focus move in --speed 4
ptzoptics focus move out
ptzoptics focus stop

ptzoptics focus lock                 # lock current focus
ptzoptics focus unlock
```

### Home and reset

```sh
ptzoptics home                       # return to home position
ptzoptics reset                      # mechanical pan/tilt recalibration
```

### Presets

```sh
ptzoptics preset set 5               # save current position as preset 5
ptzoptics preset call 5              # recall preset 5
```

Valid preset slots: 0--89 and 100--254.

### Image adjustments

```sh
ptzoptics image set brightness 10    # 0--14
ptzoptics image set contrast 7
ptzoptics image set saturation 7
ptzoptics image set sharpness 7
ptzoptics image set hue 7

ptzoptics image orient flip on       # on / off
ptzoptics image orient mirror off

ptzoptics image defaults             # reset to factory settings
```

### Exposure and white balance

```sh
ptzoptics exposure auto              # auto, manual, shutter, iris, bright
ptzoptics white-balance outdoor      # auto, indoor, outdoor, one-push, manual, var, trigger
```

### Snapshots

```sh
ptzoptics snapshot                           # saves snapshot.jpg
ptzoptics snapshot photo.jpg --resolution 1080p   # 1080p, 600p, 300p
```

### OSD menu

```sh
ptzoptics osd open                   # enter on-screen display
ptzoptics osd up                     # navigate
ptzoptics osd confirm                # select
ptzoptics osd back                   # go back
ptzoptics osd close                  # return to PTZ mode
```

### Camera info

```sh
ptzoptics info device
ptzoptics info network
ptzoptics info video
ptzoptics info audio
ptzoptics info serial
```

## Library usage

Add the crate as a dependency and call `PtzCamera` directly:

```rust
use ptzoptics::{PtzCamera, Direction, ZoomAction};

fn main() -> Result<(), ptzoptics::Error> {
    let cam = PtzCamera::new("192.168.1.100", "admin", "secret")?;

    cam.pan_tilt(Direction::Right, 10, 10)?;
    std::thread::sleep(std::time::Duration::from_secs(2));
    cam.ptz_stop()?;

    cam.zoom(ZoomAction::In, 5)?;
    std::thread::sleep(std::time::Duration::from_secs(1));
    cam.zoom_stop()?;

    cam.goto_position(ptzoptics::PositionMode::Abs, 12, 10, 500, 200)?;

    cam.preset_set(1)?;
    cam.preset_call(1)?;

    let jpeg = cam.snapshot()?;
    std::fs::write("frame.jpg", &jpeg)?;

    println!("{}", cam.info(ptzoptics::InfoQuery::Device)?);
    Ok(())
}
```

For cameras on plain HTTP or with verified certificates, use `PtzCamera::with_options`:

```rust
let cam = PtzCamera::with_options(
    "192.168.1.100",
    "admin",
    "secret",
    false, // use_https
    false, // accept_invalid_certs
)?;
```

## API documentation

The raw HTTP API is documented in [docs/g2_ndi_control_api.txt](docs/g2_ndi_control_api.txt).
Camera-specific notes (digest auth, curl examples) are in [docs/g2_ndi_misc.txt](docs/g2_ndi_misc.txt).
