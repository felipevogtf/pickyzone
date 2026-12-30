# Runs every check.
Set-Location (Split-Path $PSScriptRoot)
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
exit $LASTEXITCODE
