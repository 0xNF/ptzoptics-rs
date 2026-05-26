default:
    @just --list

# Build all workspace members in debug mode
build:
    cargo build --workspace

# Build in release mode
release:
    cargo build --workspace --release

# Run clippy lints
lint:
    cargo clippy --workspace -- -D warnings

# Format code
fmt:
    cargo fmt --all

# Check formatting without modifying files
fmt-check:
    cargo fmt --all -- --check

# Run clippy + format check
check: lint fmt-check

# Clean build artifacts
clean:
    cargo clean

# Run the CLI binary (pass args after --)
run *ARGS:
    cargo run -p ptzoptics-cli -- {{ARGS}}
