# Troubleshooting

## AP2 connects then disconnects before playback

If logs show AP2 pairing, encrypted RTSP, `SETUP` with `has_streams=false`, and
then immediate disconnect, the sender is ending the session before media setup.
In that control-only phase, you may not see PTP packet logs yet.

Use this command to inspect timing and AP2 control flow:

```bash
sudo env RUST_LOG=shairplay::net::ptp=trace,shairplay::raop::handlers_ap2=trace,shairplay::raop::event_channel=trace,shairplay::net::server=debug ./target/debug/shairport-sync-rs --config ./shairport-sync-rs.toml
```

Check startup for one of:

- `PTP sink bound` (timing listener active)
- `PTP sink: cannot bind ...` (permission/capability issue on 319/320)

If the sender disconnects before stream setup (`has_streams` stays `false`), no
PTP traffic may be emitted yet, so packet-level PTP logs can remain absent.
For pair-setup diagnostics, check `AP2 pair-setup M3/M4 summary`:
`ok=true` and `m4_has_proof=true` confirms SRP proof exchange succeeded.

For fast A/B tests, you can temporarily override AP2 `statusFlags` (used in
`/info`, `updateInfo`, and mDNS `sf`/`flags`) without clearing pairing state:

```bash
sudo env SHAIRPLAY_AP2_STATUS_FLAGS_OVERRIDE=0x204 RUST_LOG=shairplay::raop::handlers_ap2=trace,shairplay::raop::event_channel=trace,shairplay::net::server=debug ./target/debug/shairport-sync-rs --config ./shairport-sync-rs.toml
```

Use `0x204` (PIN, unpaired shape) or `0x604` (PIN, paired shape). Remove the
override after debugging.

You can also override AP2 feature bits for A/B tests:

```bash
sudo env SHAIRPLAY_AP2_STATUS_FLAGS_OVERRIDE=0x204 \
SHAIRPLAY_AP2_FEATURES_OVERRIDE=0x527FFEE6 \
RUST_LOG=shairplay::raop::config=warn,shairplay::raop::handlers_ap2=trace,shairplay::raop::event_channel=trace,shairplay::net::server=debug \
/opt/data/shairport-sync-rs/target/debug/shairport-sync-rs --config /opt/data/shairport-sync-rs/shairport-sync-rs.toml
```

`SHAIRPLAY_AP2_FEATURES_OVERRIDE` accepts hex (`0x...`) or decimal values and
is applied consistently to `/info`, `updateInfo`, and mDNS feature fields.
