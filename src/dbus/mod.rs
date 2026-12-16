#[cfg(feature = "dbus")]
pub mod generated;

use std::collections::HashMap;
use std::env;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::mpsc;
use tracing::{debug, error, info};
use zbus::{OwnedVariant, Str, connection::Builder};

const SERVICE: &str = "org.gnome.ShairportSync";
const PATH: &str = "/org/gnome/ShairportSync";

enum Event {
    Metadata(shairplay::TrackMetadata),
    Playback(&'static str),
    SessionPlayback(u64, &'static str),
}

#[derive(Clone)]
pub struct MetadataSender {
    events: mpsc::UnboundedSender<Event>,
    generation: Arc<AtomicU64>,
}

impl MetadataSender {
    fn send(&self, event: Event) {
        if self.events.send(event).is_err() {
            error!("D-Bus metadata worker has stopped");
        }
    }

    pub fn metadata(&self, metadata: shairplay::TrackMetadata) {
        self.send(Event::Metadata(metadata));
    }

    pub fn playing(&self) {
        self.send(Event::Playback("Playing"));
    }

    pub fn paused(&self) {
        self.send(Event::Playback("Paused"));
    }

    pub fn start_session(&self) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.session_playback(generation, "Playing");
        generation
    }

    pub fn session_playback(&self, generation: u64, playback: &'static str) {
        self.send(Event::SessionPlayback(generation, playback));
    }
}

#[derive(Default)]
struct RemoteControl {
    metadata: HashMap<String, OwnedVariant>,
    player_state: &'static str,
}

#[zbus::interface(name = "org.gnome.ShairportSync.RemoteControl")]
impl RemoteControl {
    #[zbus(property)]
    fn player_state(&self) -> &str {
        self.player_state
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedVariant> {
        self.metadata.clone()
    }
}

fn metadata_map(metadata: shairplay::TrackMetadata) -> HashMap<String, OwnedVariant> {
    let mut result = HashMap::new();
    for (key, value) in [
        ("xesam:title", metadata.title),
        ("artist", metadata.artist),
        ("xesam:album", metadata.album),
        ("genre", metadata.genre),
    ] {
        if let Some(value) = value {
            result.insert(
                key.to_string(),
                OwnedVariant::from(Str::from(value.replace('\0', ""))),
            );
        }
    }
    if let Some(duration) = metadata.duration_ms {
        result.insert(
            "mpris:length".into(),
            OwnedVariant::from(i64::from(duration) * 1_000),
        );
    }
    if let Some(track) = metadata.track_number {
        result.insert(
            "xesam:trackNumber".into(),
            OwnedVariant::from(i64::from(track)),
        );
    }
    result
}

pub struct MetadataWorker {
    sender: MetadataSender,
    task: tokio::task::JoinHandle<()>,
}

impl MetadataWorker {
    pub fn sender(&self) -> MetadataSender {
        self.sender.clone()
    }
}

impl Drop for MetadataWorker {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub async fn start_from_environment() -> Result<Option<MetadataWorker>, String> {
    let bus = match env::var("SSR_DBUS_BUS") {
        Ok(bus) => bus,
        Err(env::VarError::NotPresent) => return Ok(None),
        Err(error) => return Err(format!("invalid SSR_DBUS_BUS: {error}")),
    };
    let builder = match bus.as_str() {
        "system" => Builder::system(),
        "session" => Builder::session(),
        _ => return Err("SSR_DBUS_BUS must be 'system' or 'session'".into()),
    };
    let worker = start(builder, SERVICE)
        .await
        .map_err(|error| format!("failed to start D-Bus metadata service on {bus} bus: {error}"))?;
    info!(
        bus,
        service = SERVICE,
        path = PATH,
        "D-Bus metadata service started"
    );
    Ok(Some(worker))
}

async fn start(builder: Builder<'_>, service: &str) -> zbus::Result<MetadataWorker> {
    let connection = builder
        .name(service)
        .serve_at(
            PATH,
            RemoteControl {
                player_state: "Stopped",
                ..Default::default()
            },
        )
        .build()
        .await?;
    let interface = connection
        .object_server()
        .interface::<_, RemoteControl>(PATH)
        .await?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let generation = Arc::new(AtomicU64::new(0));
    let current_generation = Arc::clone(&generation);
    let task = tokio::spawn(async move {
        // Keep the connection alive until the worker is stopped.
        let _connection = connection;
        while let Some(event) = rx.recv().await {
            let mut state = interface.get_mut().await;
            let event = match event {
                Event::SessionPlayback(id, playback) => {
                    if id != current_generation.load(Ordering::Acquire)
                        || (playback == "Paused" && state.player_state == "Stopped")
                    {
                        continue;
                    }
                    Event::Playback(playback)
                }
                event => event,
            };
            match event {
                Event::Metadata(metadata) => {
                    debug!(?metadata, "dispatching D-Bus metadata");
                    state.metadata = metadata_map(metadata);
                    if let Err(error) = state.metadata_changed(interface.signal_emitter()).await {
                        error!(%error, "failed to emit D-Bus metadata change");
                    }
                }
                Event::Playback(playback) if state.player_state != playback => {
                    debug!(playback, "dispatching D-Bus playback state");
                    state.player_state = playback;
                    if let Err(error) = state.player_state_changed(interface.signal_emitter()).await
                    {
                        error!(%error, "failed to emit D-Bus playback state change");
                    }
                    if playback == "Stopped" && !state.metadata.is_empty() {
                        state.metadata.clear();
                        if let Err(error) = state.metadata_changed(interface.signal_emitter()).await
                        {
                            error!(%error, "failed to emit cleared D-Bus metadata");
                        }
                    }
                }
                Event::Playback(_) => {}
                Event::SessionPlayback(_, _) => unreachable!(),
            }
        }
    });
    Ok(MetadataWorker {
        sender: MetadataSender {
            events: tx,
            generation,
        },
        task,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AirPlayModeConfig, AppConfig};
    use crate::observability::ActivityMonitor;
    use futures_util::StreamExt;
    use shairplay::{AudioCodec, AudioFormat, TrackMetadata};
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::Arc;
    use std::time::Duration;
    use zbus::proxy::CacheProperties;

    struct TestBus(Child);

    #[test]
    fn metadata_omits_missing_fields_and_removes_nuls() {
        let metadata = metadata_map(TrackMetadata {
            title: Some("A\0B".into()),
            duration_ms: Some(u32::MAX),
            ..Default::default()
        });
        assert_eq!(<&str>::try_from(&metadata["xesam:title"]).unwrap(), "AB");
        assert_eq!(
            i64::try_from(&metadata["mpris:length"]).unwrap(),
            i64::from(u32::MAX) * 1_000
        );
        assert!(!metadata.contains_key("artist"));
        assert!(!metadata.contains_key("xesam:album"));
    }

    impl Drop for TestBus {
        fn drop(&mut self) {
            self.0.kill().expect("stop test D-Bus daemon");
            self.0.wait().expect("reap test D-Bus daemon");
        }
    }

    async fn wait_for_state(proxy: &zbus::Proxy<'_>, expected: &str) {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let state: String = proxy.get_property("PlayerState").await.unwrap();
                if state == expected {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("playback state update");
    }

    #[tokio::test]
    async fn scrobbler_reads_metadata_and_playback_transitions() {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("start isolated D-Bus daemon");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .expect("read D-Bus address");
        let _bus = TestBus(daemon);
        let address = address.trim();
        let worker = start(Builder::address(address), SERVICE).await.unwrap();
        let client = Builder::address(address).build().await.unwrap();
        let proxy = zbus::proxy::Builder::<zbus::Proxy<'_>>::new(&client)
            .destination(SERVICE)
            .path(PATH)
            .interface("org.gnome.ShairportSync.RemoteControl")
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .unwrap();
        let properties = zbus::fdo::PropertiesProxy::builder(&client)
            .destination(SERVICE)
            .path(PATH)
            .build()
            .await
            .unwrap();
        let mut changes = properties.receive_properties_changed().await.unwrap();
        wait_for_state(&proxy, "Stopped").await;

        let cfg = AppConfig {
            airplay_mode: AirPlayModeConfig::Ap1,
            ..AppConfig::default()
        };
        let handler = crate::audio::make_handler_with_monitor(
            &cfg,
            Arc::new(ActivityMonitor::new(30, None)),
            Some(worker.sender()),
        );
        handler.on_metadata(&TrackMetadata {
            title: Some("Song".into()),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            duration_ms: Some(123_456),
            track_number: Some(7),
            ..Default::default()
        });
        let mut session = handler.audio_init(AudioFormat {
            codec: AudioCodec::Pcm,
            bits: 32,
            channels: 2,
            sample_rate: 44_100,
        });
        wait_for_state(&proxy, "Playing").await;
        tokio::time::timeout(Duration::from_secs(5), async {
            let (mut metadata_changed, mut playback_changed) = (false, false);
            while !metadata_changed || !playback_changed {
                let signal = changes.next().await.expect("property change signal");
                let args = signal.args().unwrap();
                metadata_changed |= args.changed_properties().contains_key("Metadata");
                playback_changed |= args.changed_properties().contains_key("PlayerState");
            }
        })
        .await
        .expect("metadata and playback property signals");
        let metadata: HashMap<String, OwnedVariant> = proxy.get_property("Metadata").await.unwrap();
        assert_eq!(<&str>::try_from(&metadata["xesam:title"]).unwrap(), "Song");
        assert_eq!(<&str>::try_from(&metadata["artist"]).unwrap(), "Artist");
        assert_eq!(<&str>::try_from(&metadata["xesam:album"]).unwrap(), "Album");
        assert_eq!(
            i64::try_from(&metadata["mpris:length"]).unwrap(),
            123_456_000
        );
        assert_eq!(i64::try_from(&metadata["xesam:trackNumber"]).unwrap(), 7);

        handler.on_stream_flush();
        wait_for_state(&proxy, "Paused").await;
        session.audio_process(&[0.0, 0.0]);
        wait_for_state(&proxy, "Playing").await;
        session.audio_flush();
        wait_for_state(&proxy, "Paused").await;
        session.audio_process(&[0.0, 0.0]);
        wait_for_state(&proxy, "Playing").await;
        handler.on_playback_rate(0);
        wait_for_state(&proxy, "Paused").await;
        handler.on_playback_rate(1);
        wait_for_state(&proxy, "Playing").await;

        let replacement = handler.audio_init(AudioFormat {
            codec: AudioCodec::Pcm,
            bits: 32,
            channels: 2,
            sample_rate: 44_100,
        });
        drop(session);
        handler.on_playback_rate(0);
        wait_for_state(&proxy, "Paused").await;
        let metadata: HashMap<String, OwnedVariant> = proxy.get_property("Metadata").await.unwrap();
        assert_eq!(<&str>::try_from(&metadata["xesam:title"]).unwrap(), "Song");
        handler.on_playback_rate(1);
        wait_for_state(&proxy, "Playing").await;
        drop(replacement);
        wait_for_state(&proxy, "Stopped").await;
        let metadata: HashMap<String, OwnedVariant> = proxy.get_property("Metadata").await.unwrap();
        assert!(metadata.is_empty());
    }
}
