# Changelog

## Unreleased

- Fix all-features build after merge by restoring observability wiring in runtime modules and adding missing `serde_json` dependency.
- Wire activity monitoring into runtime startup/shutdown and remove all-features build warnings.
- Wire configured `rsa_key_path` into RAOP server setup so AP1 startup honors CLI/config RSA keys.
- Stabilize AP1 runtime integration test startup checks and capture child output on early exit for easier diagnosis.

## 0.1.1 - 2026-12-13

- Add a documented example configuration covering all supported settings.
- Prefer `$XDG_RUNTIME_DIR` for instance lock files, with `/tmp` fallback.
- Add AP2/PTP troubleshooting documentation for pre-play disconnect diagnosis.
- Document temporary AP2 status-flags override for fast A/B debugging.
- Document temporary AP2 features override for fast A/B debugging.
- Improve AP2 control-session interoperability (pair/setup timing-peer matching, event updateInfo payload, and AP2 route diagnostics) so sessions proceed to stream setup.
- Refresh parity and roadmap docs with AP2 interoperability progress and remaining validation scope.
