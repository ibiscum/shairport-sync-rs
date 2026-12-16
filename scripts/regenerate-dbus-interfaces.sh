#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dbus_dir="${repo_root}/src/dbus"
generated_dir="${dbus_dir}/generated"

mkdir -p "${generated_dir}"
rm -f \
  "${generated_dir}/advanced_remote_control.rs" \
  "${generated_dir}/client.rs" \
  "${generated_dir}/diagnostics.rs" \
  "${generated_dir}/media_player2.rs" \
  "${generated_dir}/player.rs" \
  "${generated_dir}/remote_control.rs" \
  "${generated_dir}/shairport_sync_rs.rs"

(
  cd "${generated_dir}"
  zbus-xmlgen file ../org.mpris.MediaPlayer2.xml
  zbus-xmlgen file ../org.gnome.ShairportSync.xml
)

# zbus-xmlgen currently emits duplicate Rust method names when an interface
# defines both a writable property and a method with matching names.
perl -0pi -e 's#/// SetVolume method\n    fn set_volume\(&self, volume: f64\) -> zbus::Result<\(\)>;#/// SetVolume method\n    #[zbus(name = "SetVolume")]\n    fn set_volume_method(&self, volume: f64) -> zbus::Result<()>;#g' "${generated_dir}/player.rs"
perl -0pi -e 's#/// SetVolume method\n    fn set_volume\(&self, volume: i32\) -> zbus::Result<\(\)>;#/// SetVolume method\n    #[zbus(name = "SetVolume")]\n    fn set_volume_method(&self, volume: i32) -> zbus::Result<()>;#g' "${generated_dir}/advanced_remote_control.rs"
perl -0pi -e 's#/// SetAirplayVolume method\n    fn set_airplay_volume\(&self, volume: f64\) -> zbus::Result<\(\)>;#/// SetAirplayVolume method\n    #[zbus(name = "SetAirplayVolume")]\n    fn set_airplay_volume_method(&self, volume: f64) -> zbus::Result<()>;#g' "${generated_dir}/remote_control.rs"
