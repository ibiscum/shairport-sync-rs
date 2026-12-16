# Changelog

## Unreleased

# 0.2.0 - 2026-12-16

- Require RSA crate version 0.10.0 or newer.
- Add an opt-in native Shairport D-Bus metadata worker for scrobbler clients, including playback-state updates and D-Bus property-change signals.
- Use the sibling `../shairplay-rust` checkout for the playback-rate callback needed by the D-Bus worker.
- Fix all-features build after merge by restoring observability wiring in runtime modules and adding missing `serde_json` dependency.
- Wire activity monitoring into runtime startup/shutdown and remove all-features build warnings.
- Wire configured `rsa_key_path` into RAOP server setup so AP1 startup honors CLI/config RSA keys.
- Stabilize AP1 runtime integration test startup checks and capture child output on early exit for easier diagnosis.
- Add `dbus` cargo feature with optional `zbus` dependency and stage generated D-Bus/MPRIS proxy interfaces from XML introspection using `zbus-xmlgen`.
- Add helper script `scripts/regenerate-dbus-interfaces.sh` to regenerate zbus proxy scaffolding from XML interface files.
- Add manual-dispatch CI enforcement in Debian smoke workflow to regenerate D-Bus interfaces and fail if generated files are out of date.
- Make `scripts/shairport-sync-rs.example.toml` the canonical TOML example consumed by config validation tests and README usage instructions.

## 0.1.1 - 2026-12-13

- Add a documented example configuration covering all supported settings.
- Prefer `$XDG_RUNTIME_DIR` for instance lock files, with `/tmp` fallback.
- Add AP2/PTP troubleshooting documentation for pre-play disconnect diagnosis.
- Document temporary AP2 status-flags override for fast A/B debugging.
- Document temporary AP2 features override for fast A/B debugging.
- Improve AP2 control-session interoperability (pair/setup timing-peer matching, event updateInfo payload, and AP2 route diagnostics) so sessions proceed to stream setup.
- Refresh parity and roadmap docs with AP2 interoperability progress and remaining validation scope.
