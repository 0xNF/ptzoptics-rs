default:
    @just --list

# Build in debug mode
build:
    cargo build

# Build in release mode
release:
    cargo build --release

# Run clippy lints
lint:
    cargo clippy -- -D warnings

# Format code
fmt:
    cargo fmt

# Check formatting without modifying files
fmt-check:
    cargo fmt -- --check

# Run clippy + format check
check: lint fmt-check

# Clean build artifacts
clean:
    cargo clean

# Run the binary (pass args after --)
run *ARGS:
    cargo run -- {{ARGS}}
