//! MPRIS "now playing" indicator source.
//!
//! A background thread follows `org.mpris.MediaPlayer2.*` players on the
//! session bus using D-Bus signals, reports the most relevant player to the
//! panel and forwards play/pause clicks to it. A missing session bus or
//! player only disables the widget.

use std::collections::HashMap;
use std::error::Error;

use smol::channel::{Receiver, Sender, unbounded};
use smol::prelude::*;
use zbus::fdo::DBusProxy;
use zbus::message::Type as MessageType;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, MatchRule, MessageStream, Proxy};

/// Well-known name prefix of MPRIS media players.
const BUS_PREFIX: &str = "org.mpris.MediaPlayer2.";
/// Object path shared by all MPRIS players.
const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
/// Root MPRIS interface (identity and capabilities).
const ROOT_INTERFACE: &str = "org.mpris.MediaPlayer2";
/// Player interface (playback status, metadata, transport controls).
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
/// Standard D-Bus properties interface.
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";

/// Playback state reported by an MPRIS player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    /// Audio/video is playing.
    Playing,
    /// Playback is paused on a current track.
    Paused,
    /// Nothing is playing.
    Stopped,
}

impl PlaybackStatus {
    fn parse(raw: &str) -> Self {
        match raw.trim() {
            "Playing" => Self::Playing,
            "Paused" => Self::Paused,
            _ => Self::Stopped,
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Playing => 2,
            Self::Paused => 1,
            Self::Stopped => 0,
        }
    }
}

/// Snapshot of the active player shown in the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaInfo {
    /// Track title (`xesam:title`), may be empty for streams.
    pub title: String,
    /// Joined artist names (`xesam:artist`), may be empty.
    pub artist: String,
    /// Player identity (`Identity`), used as a fallback label.
    pub identity: String,
    /// True while playing; false while paused.
    pub playing: bool,
}

impl MediaInfo {
    /// Builds the text shown on the panel: `Artist — Title`, falling back to
    /// the title alone and finally to the player identity.
    #[must_use]
    pub fn label(&self) -> String {
        let title = if self.title.is_empty() {
            self.identity.as_str()
        } else {
            self.title.as_str()
        };
        if title.is_empty() {
            String::new()
        } else if self.artist.is_empty() {
            title.to_string()
        } else {
            format!("{} — {}", self.artist, title)
        }
    }
}

/// Commands sent from the panel to the MPRIS thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Toggle play/pause on the active player.
    PlayPause,
}

/// Handle to the background MPRIS thread.
pub struct MprisHandle {
    commands: Sender<Command>,
    events: Receiver<Option<MediaInfo>>,
    id: u64,
}

impl MprisHandle {
    /// Starts the MPRIS thread. The thread exits when the panel exits.
    #[must_use]
    pub fn spawn() -> Self {
        let (commands, command_rx) = unbounded();
        let (event_tx, event_rx) = unbounded();
        let id = unique_id();
        let spawn_result = std::thread::Builder::new()
            .name("lumen-mpris".to_string())
            .spawn(move || {
                if let Err(err) = smol::block_on(run(command_rx, event_tx.clone())) {
                    eprintln!("[lumen-panel] mpris unavailable: {err}");
                    let _ = event_tx.try_send(None);
                }
            });
        if let Err(err) = spawn_result {
            eprintln!("[lumen-panel] failed to start mpris thread: {err}");
        }
        Self {
            commands,
            events: event_rx,
            id,
        }
    }

    /// Sends a command to the MPRIS thread.
    pub fn send(&self, command: Command) {
        let _ = self.commands.try_send(command);
    }

    /// Receiver of now-playing snapshots (cloned into the subscription).
    #[must_use]
    pub fn events(&self) -> &Receiver<Option<MediaInfo>> {
        &self.events
    }

    /// Stable id used as a subscription key.
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }
}

fn unique_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Player {
    bus_name: String,
    identity: String,
    title: String,
    artist: String,
    status: PlaybackStatus,
    generation: u64,
}

impl Player {
    fn same_content(&self, other: &Self) -> bool {
        self.bus_name == other.bus_name
            && self.identity == other.identity
            && self.title == other.title
            && self.artist == other.artist
            && self.status == other.status
    }

    fn eligible(&self) -> bool {
        self.status != PlaybackStatus::Stopped
            && (!self.title.is_empty() || !self.identity.is_empty())
    }

    fn media_info(&self) -> MediaInfo {
        MediaInfo {
            title: self.title.clone(),
            artist: self.artist.clone(),
            identity: self.identity.clone(),
            playing: self.status == PlaybackStatus::Playing,
        }
    }
}

/// Picks the player to show: playing beats paused, then the most recently
/// changed player wins; the bus name makes ties deterministic.
fn active_player(players: &[Player]) -> Option<&Player> {
    players
        .iter()
        .filter(|player| player.eligible())
        .max_by(|a, b| {
            a.status
                .rank()
                .cmp(&b.status.rank())
                .then(a.generation.cmp(&b.generation))
                .then_with(|| b.bus_name.cmp(&a.bus_name))
        })
}

fn snapshot(players: &[Player]) -> Option<MediaInfo> {
    active_player(players).map(Player::media_info)
}

enum Event {
    OwnerChanged(Option<zbus::fdo::NameOwnerChanged>),
    PropertiesChanged(Option<zbus::Message>),
    Command(Option<Command>),
}

async fn run(
    commands: Receiver<Command>,
    events: Sender<Option<MediaInfo>>,
) -> Result<(), Box<dyn Error>> {
    let conn = Connection::session().await?;
    let dbus = DBusProxy::new(&conn).await?;
    let mut owner_changes = dbus.receive_name_owner_changed().await?;

    let props_rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(PROPERTIES_INTERFACE)?
        .member("PropertiesChanged")?
        .path(OBJECT_PATH)?
        .arg(0, PLAYER_INTERFACE)?
        .build();
    let mut props_changes = MessageStream::for_match_rule(props_rule, &conn, Some(64)).await?;

    let mut players = Vec::new();
    let mut generation = 0_u64;
    let mut last = None;
    refresh_all(&conn, &mut players, &mut generation).await?;
    publish(&events, &players, &mut last);

    loop {
        let event = smol::future::race(
            async { Event::OwnerChanged(owner_changes.next().await) },
            smol::future::race(
                async {
                    Event::PropertiesChanged(props_changes.next().await.transpose().ok().flatten())
                },
                async { Event::Command(commands.recv().await.ok()) },
            ),
        )
        .await;

        match event {
            Event::OwnerChanged(Some(signal)) => {
                let relevant = signal
                    .args()
                    .is_ok_and(|args| args.name().as_str().starts_with(BUS_PREFIX));
                if relevant {
                    refresh(&conn, &mut players, &mut generation, &events, &mut last).await;
                }
            }
            Event::OwnerChanged(None) | Event::PropertiesChanged(None) => break,
            Event::PropertiesChanged(Some(_)) => {
                refresh(&conn, &mut players, &mut generation, &events, &mut last).await;
            }
            Event::Command(Some(Command::PlayPause)) => {
                toggle_playback(&conn, &players).await;
                // Do not wait for the player's signal for immediate feedback.
                refresh(&conn, &mut players, &mut generation, &events, &mut last).await;
            }
            Event::Command(None) => break,
        }
    }
    Ok(())
}

async fn refresh(
    conn: &Connection,
    players: &mut Vec<Player>,
    generation: &mut u64,
    events: &Sender<Option<MediaInfo>>,
    last: &mut Option<Option<MediaInfo>>,
) {
    match refresh_all(conn, players, generation).await {
        Ok(()) => publish(events, players, last),
        Err(err) => {
            eprintln!("[lumen-panel] mpris refresh failed: {err}");
            players.clear();
            publish(events, players, last);
        }
    }
}

fn publish(
    events: &Sender<Option<MediaInfo>>,
    players: &[Player],
    last: &mut Option<Option<MediaInfo>>,
) {
    let current = snapshot(players);
    if last.as_ref() != Some(&current) {
        let _ = events.try_send(current.clone());
        *last = Some(current);
    }
}

async fn refresh_all(
    conn: &Connection,
    players: &mut Vec<Player>,
    generation: &mut u64,
) -> zbus::Result<()> {
    let dbus = DBusProxy::new(conn).await?;
    let names = dbus.list_names().await?;
    let mut refreshed = Vec::new();
    for name in names {
        let bus_name = name.as_str();
        if !bus_name.starts_with(BUS_PREFIX) {
            continue;
        }
        let Some(mut player) = read_player(conn, bus_name).await else {
            continue;
        };
        if let Some(previous) = players.iter().find(|p| p.bus_name == bus_name) {
            if previous.same_content(&player) {
                player.generation = previous.generation;
            } else {
                *generation += 1;
                player.generation = *generation;
            }
        } else {
            *generation += 1;
            player.generation = *generation;
        }
        refreshed.push(player);
    }
    *players = refreshed;
    Ok(())
}

async fn read_player(conn: &Connection, bus_name: &str) -> Option<Player> {
    let props = Proxy::new(conn, bus_name, OBJECT_PATH, PROPERTIES_INTERFACE)
        .await
        .ok()?;
    let all: HashMap<String, OwnedValue> = props.call("GetAll", &(PLAYER_INTERFACE,)).await.ok()?;
    let status = all
        .get("PlaybackStatus")
        .and_then(owned_string)
        .map(|raw| PlaybackStatus::parse(&raw))
        .unwrap_or(PlaybackStatus::Stopped);
    let metadata = all.get("Metadata").and_then(owned_metadata);
    let title = metadata
        .as_ref()
        .and_then(|metadata| metadata_string(metadata, "xesam:title"))
        .unwrap_or_default();
    let artist = metadata.as_ref().map(metadata_artist).unwrap_or_default();
    let identity = read_identity(conn, bus_name).await.unwrap_or_default();
    Some(Player {
        bus_name: bus_name.to_string(),
        identity,
        title,
        artist,
        status,
        generation: 0,
    })
}

async fn read_identity(conn: &Connection, bus_name: &str) -> Option<String> {
    let root = Proxy::new(conn, bus_name, OBJECT_PATH, ROOT_INTERFACE)
        .await
        .ok()?;
    let identity: String = root.get_property("Identity").await.ok()?;
    let identity = identity.trim();
    (!identity.is_empty()).then(|| identity.to_string())
}

async fn toggle_playback(conn: &Connection, players: &[Player]) {
    let Some(player) = active_player(players) else {
        return;
    };
    let result = match Proxy::new(
        conn,
        player.bus_name.as_str(),
        OBJECT_PATH,
        PLAYER_INTERFACE,
    )
    .await
    {
        Ok(proxy) => proxy.call_method("PlayPause", &()).await.map(|_| ()),
        Err(err) => Err(err),
    };
    if let Err(err) = result {
        eprintln!(
            "[lumen-panel] mpris PlayPause failed for {}: {err}",
            player.bus_name
        );
    }
}

fn owned_string(value: &OwnedValue) -> Option<String> {
    let value = value.try_clone().ok()?;
    String::try_from(value).ok()
}

fn owned_metadata(value: &OwnedValue) -> Option<HashMap<String, OwnedValue>> {
    let value = value.try_clone().ok()?;
    HashMap::<String, OwnedValue>::try_from(value).ok()
}

fn metadata_string(metadata: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    let text = metadata.get(key).and_then(owned_string)?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn metadata_artist(metadata: &HashMap<String, OwnedValue>) -> String {
    let Some(value) = metadata.get("xesam:artist") else {
        return String::new();
    };
    let artists = value
        .try_clone()
        .ok()
        .and_then(|value| Vec::<String>::try_from(value).ok())
        .or_else(|| {
            value
                .try_clone()
                .ok()
                .and_then(|value| String::try_from(value).ok())
                .map(|artist| vec![artist])
        });
    artists
        .unwrap_or_default()
        .into_iter()
        .map(|artist| artist.trim().to_string())
        .filter(|artist| !artist.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Clip a string to `max_chars` Unicode scalar values, appending an ellipsis
/// when shortened.
#[must_use]
pub fn truncate(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() && max_chars > 0 {
        let mut shortened: String = prefix.chars().take(max_chars.saturating_sub(1)).collect();
        shortened.push('…');
        shortened
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(bus_name: &str, status: PlaybackStatus, generation: u64) -> Player {
        Player {
            bus_name: bus_name.to_string(),
            identity: "Test Player".to_string(),
            title: "Track".to_string(),
            artist: "Artist".to_string(),
            status,
            generation,
        }
    }

    #[test]
    fn parses_playback_status() {
        assert_eq!(PlaybackStatus::parse("Playing"), PlaybackStatus::Playing);
        assert_eq!(PlaybackStatus::parse("Paused"), PlaybackStatus::Paused);
        assert_eq!(PlaybackStatus::parse("Stopped"), PlaybackStatus::Stopped);
        assert_eq!(PlaybackStatus::parse("garbage"), PlaybackStatus::Stopped);
    }

    #[test]
    fn formats_now_playing_label() {
        let info = MediaInfo {
            title: "Song".to_string(),
            artist: "Band".to_string(),
            identity: "Player".to_string(),
            playing: true,
        };
        assert_eq!(info.label(), "Band — Song");
        assert_eq!(
            MediaInfo {
                artist: String::new(),
                ..info.clone()
            }
            .label(),
            "Song"
        );
        assert_eq!(
            MediaInfo {
                title: String::new(),
                artist: String::new(),
                ..info
            }
            .label(),
            "Player"
        );
    }

    #[test]
    fn active_player_prefers_playing_then_recent() {
        let players = vec![
            player("org.mpris.MediaPlayer2.a", PlaybackStatus::Paused, 3),
            player("org.mpris.MediaPlayer2.b", PlaybackStatus::Playing, 2),
            player("org.mpris.MediaPlayer2.c", PlaybackStatus::Playing, 5),
        ];
        let active = active_player(&players).expect("an active player");
        assert_eq!(active.bus_name, "org.mpris.MediaPlayer2.c");

        let paused_only = vec![
            player("org.mpris.MediaPlayer2.a", PlaybackStatus::Paused, 1),
            player("org.mpris.MediaPlayer2.b", PlaybackStatus::Paused, 4),
        ];
        assert_eq!(
            active_player(&paused_only).map(|p| p.bus_name.as_str()),
            Some("org.mpris.MediaPlayer2.b")
        );
    }

    #[test]
    fn stopped_players_are_hidden() {
        let mut stopped = player("org.mpris.MediaPlayer2.a", PlaybackStatus::Stopped, 1);
        stopped.title = "Song".to_string();
        assert!(snapshot(&[stopped]).is_none());

        let mut no_title = player("org.mpris.MediaPlayer2.b", PlaybackStatus::Playing, 2);
        no_title.title.clear();
        no_title.artist.clear();
        no_title.identity.clear();
        assert!(snapshot(&[no_title]).is_none());
    }

    #[test]
    fn snapshot_marks_paused_state() {
        let paused = player("org.mpris.MediaPlayer2.a", PlaybackStatus::Paused, 1);
        let info = snapshot(&[paused]).expect("paused player is shown");
        assert!(!info.playing);
        assert_eq!(info.label(), "Artist — Track");
    }

    #[test]
    fn truncates_unicode_safely() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
        assert_eq!(truncate("привет", 4), "при…");
        assert_eq!(truncate("abc", 0), "");
    }
}
