# Contributing

Dev notes for working on the `ptzoptics` workspace.

## Prerequisites

- **Rust** (edition 2024, tested on 1.95+)
- **just** (task runner) -- optional but recommended

## Workspace layout

```
ptzoptics/            # library crate (no CLI deps)
  src/lib.rs          # PtzCamera, enums, VISCA, capability system
  Cargo.toml          # optional "clap" feature for ValueEnum derives

ptzoptics-cli/        # binary crate
  src/main.rs         # CLI (clap), interactive mode (crossterm)
  Cargo.toml          # depends on ptzoptics with clap feature

docs/
  g2_ndi_control_api.txt   # raw HTTP API reference (from PTZOptics)
  g2_ndi_misc.txt          # auth quirks, curl examples
```

The library is designed to be linked into other Rust projects without pulling in
`clap` or `crossterm`. The `clap` feature gate on the library controls whether
enums derive `clap::ValueEnum`.

## Build & lint

```sh
just build        # cargo build --workspace
just release      # cargo build --workspace --release
just lint         # cargo clippy --workspace -- -D warnings
just fmt          # cargo fmt --all
just check        # lint + fmt-check
just run -- ...   # cargo run -p ptzoptics-cli -- ...
```

Or use cargo directly:

```sh
cargo build --workspace
cargo clippy --workspace -- -D warnings
cargo fmt --all -- --check
```

There are no tests yet. The library talks to real hardware over HTTP/VISCA and
there is no mock layer.

## Camera model system

Every API method on `PtzCamera` is gated behind a `Capability` check.
The flow is:

1. `PtzCamera` stores a `CameraModel` (passed at construction time).
2. Each public method calls `self.require(Capability::Xxx)?` before doing I/O.
3. `CameraModel::supports(cap)` returns `true`/`false` per model.
4. Unsupported calls return `Error::Unsupported` with a human-readable message.

Currently the only model is `G2Ndi` (which supports everything). The CLI
defaults to `--model g2-ndi`.

### Adding a new camera model

1. Add a variant to `CameraModel` in `ptzoptics/src/lib.rs`:

   ```rust
   pub enum CameraModel {
       #[cfg_attr(feature = "clap", value(name = "g2-ndi"))]
       G2Ndi,
       #[cfg_attr(feature = "clap", value(name = "move-se"))]
       MoveSe,    // <-- new
   }
   ```

2. Add a `display_name()` arm.

3. Add a `supports()` arm. The inner `match cap` is **exhaustive** -- the
   compiler will force you to decide `true`/`false` for every `Capability`
   variant:

   ```rust
   Self::MoveSe => match cap {
       Capability::PanTilt
       | Capability::Zoom
       | Capability::Presets => true,
       Capability::Focus
       | Capability::ImageSettings
       | Capability::Exposure
       | Capability::WhiteBalance
       | Capability::Snapshot
       | Capability::Osd
       | Capability::Info
       | Capability::PositionQuery
       | Capability::Visca => false,
   },
   ```

4. That's it. The CLI `--model` flag picks up the new variant automatically
   via `clap::ValueEnum`, and unsupported commands will fail with a clear error.

### Adding a new capability

1. Add a variant to the `Capability` enum.
2. Add a `display_name()` arm for it.
3. The compiler will error on every `CameraModel::supports()` arm that doesn't
   handle the new variant -- update each model.
4. Add `self.require(Capability::NewThing)?;` to the relevant `PtzCamera`
   methods.

## Capabilities reference

| Capability      | Methods it gates                                                     |
| --------------- | -------------------------------------------------------------------- |
| `PanTilt`       | `pan_tilt`, `ptz_stop`, `home`, `pt_reset`, `goto_position`         |
| `Zoom`          | `zoom`, `zoom_stop`, `zoom_to`                                      |
| `Focus`         | `focus`, `focus_stop`, `focus_lock`                                  |
| `Presets`       | `preset_set`, `preset_call`                                         |
| `ImageSettings` | `set_image`, `set_orientation`, `reset_image_defaults`               |
| `Exposure`      | `set_exposure`                                                       |
| `WhiteBalance`  | `set_white_balance`                                                  |
| `Snapshot`      | `snapshot`, `set_snapshot_resolution`                                |
| `Osd`           | `osd`                                                                |
| `Info`          | `info`                                                               |
| `PositionQuery` | `get_pan_tilt_position`, `get_zoom_position`                         |
| `Visca`         | `query_position_visca`                                               |

The raw `get()` method (used by the `probe` command) is ungated -- it's
explicitly for endpoint discovery on unknown models.

## HTTP API details

All camera communication goes through two CGI endpoints:

- `/cgi-bin/ptzctrl.cgi` -- movement, zoom, focus, presets, direct positioning, OSD nav
- `/cgi-bin/param.cgi` -- focus lock, reset, image settings, exposure, white balance, info queries

Authentication is **HTTP Digest** (not Basic). The library handles the
challenge-response automatically via the `digest_auth` crate.

Most cameras serve HTTPS with a self-signed certificate. The `--no-tls` flag
switches to plain HTTP.

## VISCA over TCP

Position queries (`query_position_visca`) use VISCA binary protocol over TCP
port 5678 (configurable via `--visca-port`). This is a separate connection from
the HTTP API. The interactive mode uses this to display live pan/tilt/zoom
coordinates.

## Environment variables

All CLI flags have corresponding env vars (prefix `PTZOPTICS_`):

| Flag                             | Env var              |
| -------------------------------- | -------------------- |
| `--host`                         | `PTZOPTICS_HOST`     |
| `--model`                        | `PTZOPTICS_MODEL`    |
| `--user`                         | `PTZOPTICS_USER`     |
| `--password`                     | `PTZOPTICS_PASSWORD` |
| `--skip-certificate-validation`  | `PTZOPTICS_INSECURE` |
| `--no-tls`                       | `PTZOPTICS_NO_TLS`   |
| `--log`                          | `PTZOPTICS_LOG`      |
| `--visca-port`                   | `PTZOPTICS_VISCA_PORT` |

## Testing against a camera

There are no unit tests. To test, you need a real PTZOptics camera on the
network:

```sh
export PTZOPTICS_HOST=192.168.1.100
export PTZOPTICS_PASSWORD=secret
export PTZOPTICS_INSECURE=1

just run -- info device              # verify connectivity
just run -- home                     # move to home position
just run -- interactive              # arrow-key control
just run -- probe                    # discover supported endpoints
```

The RTSP stream can be viewed with:

```sh
ffplay -rtsp_transport tcp "rtsp://<camera-ip>:554/1"
```
