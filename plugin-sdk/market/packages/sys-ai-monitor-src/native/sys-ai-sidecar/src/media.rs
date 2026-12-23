use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MEDIA_POLL_INTERVAL: Duration = Duration::from_millis(1500);
const MEDIA_ACTIVE_WINDOW: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSnapshot {
    pub available: bool,
    pub status: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app: String,
    pub position_seconds: Option<u64>,
    pub duration_seconds: Option<u64>,
    pub updated_at_ms: Option<u64>,
}

impl MediaSnapshot {
    fn idle() -> Self {
        Self {
            available: false,
            status: "idle".into(),
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            source_app: String::new(),
            position_seconds: None,
            duration_seconds: None,
            updated_at_ms: None,
        }
    }
}

struct MediaShared {
    snapshot: MediaSnapshot,
    active_until: Instant,
}

#[derive(Clone)]
pub struct MediaTracker {
    shared: Arc<Mutex<MediaShared>>,
}

impl MediaTracker {
    pub fn start() -> Self {
        let initial = query_current_media().unwrap_or_else(MediaSnapshot::idle);
        let shared = Arc::new(Mutex::new(MediaShared {
            snapshot: initial,
            active_until: Instant::now() + MEDIA_ACTIVE_WINDOW,
        }));
        let worker_shared = Arc::clone(&shared);
        thread::spawn(move || media_loop(worker_shared));
        Self { shared }
    }

    pub fn snapshot(&self) -> MediaSnapshot {
        let Ok(mut guard) = self.shared.lock() else {
            return MediaSnapshot::idle();
        };
        guard.active_until = Instant::now() + MEDIA_ACTIVE_WINDOW;
        guard.snapshot.clone()
    }
}

fn media_loop(shared: Arc<Mutex<MediaShared>>) {
    loop {
        thread::sleep(MEDIA_POLL_INTERVAL);
        let should_poll = shared
            .lock()
            .map(|guard| Instant::now() <= guard.active_until)
            .unwrap_or(false);
        if !should_poll {
            continue;
        }
        let next = query_current_media().unwrap_or_else(MediaSnapshot::idle);
        if let Ok(mut guard) = shared.lock() {
            guard.snapshot = next;
        }
    }
}

#[cfg(windows)]
fn query_current_media() -> Option<MediaSnapshot> {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession,
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };

    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .join()
        .ok()?;
    let sessions = manager.GetSessions().ok()?;
    let mut chosen: Option<GlobalSystemMediaTransportControlsSession> = None;

    for index in 0..sessions.Size().unwrap_or(0) {
        let Ok(session) = sessions.GetAt(index) else {
            continue;
        };
        let playing = session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .map(|status| {
                status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
            })
            .unwrap_or(false);
        if playing {
            chosen = Some(session);
            break;
        }
        if chosen.is_none() {
            chosen = Some(session);
        }
    }

    let session = chosen.or_else(|| manager.GetCurrentSession().ok())?;
    let playback_status = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .unwrap_or(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed);
    let status = match playback_status {
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => "playing",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => "paused",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped => "stopped",
        _ => "idle",
    };

    let properties = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.join().ok())?;
    let title = properties
        .Title()
        .map(|value| value.to_string_lossy())
        .unwrap_or_default()
        .trim()
        .to_string();
    let artist = properties
        .Artist()
        .map(|value| value.to_string_lossy())
        .unwrap_or_default()
        .trim()
        .to_string();
    let album = properties
        .AlbumTitle()
        .map(|value| value.to_string_lossy())
        .unwrap_or_default()
        .trim()
        .to_string();
    if title.is_empty() && artist.is_empty() {
        return None;
    }

    let source_raw = session
        .SourceAppUserModelId()
        .map(|value| value.to_string_lossy())
        .unwrap_or_default();
    let source_app = friendly_media_app(&source_raw);

    let (position_seconds, duration_seconds) = session
        .GetTimelineProperties()
        .ok()
        .map(|timeline| {
            let start_ticks = timeline.StartTime().map(|span| span.Duration).unwrap_or(0);
            let end_ticks = timeline.EndTime().map(|span| span.Duration).unwrap_or(0);
            let pos_ticks = timeline.Position().map(|span| span.Duration).unwrap_or(0);
            let duration_sec =
                (end_ticks > start_ticks).then(|| ((end_ticks - start_ticks) / 10_000_000) as u64);
            let position_sec =
                (pos_ticks >= start_ticks).then(|| ((pos_ticks - start_ticks) / 10_000_000) as u64);
            (position_sec, duration_sec)
        })
        .unwrap_or((None, None));

    Some(MediaSnapshot {
        available: true,
        status: status.into(),
        title,
        artist,
        album,
        source_app,
        position_seconds,
        duration_seconds,
        updated_at_ms: Some(unix_timestamp_ms()),
    })
}

#[cfg(not(windows))]
fn query_current_media() -> Option<MediaSnapshot> {
    None
}

#[cfg_attr(not(windows), allow(dead_code))]
fn friendly_media_app(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("cloudmusic") {
        return "网易云音乐".into();
    }
    if lower.contains("qqmusic") {
        return "QQ 音乐".into();
    }
    if lower.contains("kugou") {
        return "酷狗音乐".into();
    }
    if lower.contains("spotify") {
        return "Spotify".into();
    }
    if lower.contains("applemusic") || lower.contains("itunes") {
        return "Apple Music".into();
    }
    if lower.contains("chrome") {
        return "Chrome".into();
    }
    if lower.contains("msedge") {
        return "Edge".into();
    }
    if lower.contains("firefox") {
        return "Firefox".into();
    }
    if lower.contains("foobar") {
        return "foobar2000".into();
    }
    if lower.contains("potplayer") {
        return "PotPlayer".into();
    }
    if lower.contains("vlc") {
        return "VLC".into();
    }
    if lower.contains("zune") {
        return "媒体播放器".into();
    }
    let tail = trimmed
        .rsplit(['\\', '/', '!'])
        .next()
        .unwrap_or(trimmed)
        .trim();
    tail.strip_suffix(".exe")
        .or_else(|| tail.strip_suffix(".EXE"))
        .unwrap_or(tail)
        .chars()
        .take(24)
        .collect()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn unix_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_media_apps() {
        assert_eq!(friendly_media_app("cloudmusic.exe"), "网易云音乐");
        assert_eq!(
            friendly_media_app("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
            "Spotify"
        );
        assert_eq!(friendly_media_app("MSEdge"), "Edge");
        assert_eq!(friendly_media_app("custom-player.exe"), "custom-player");
        assert_eq!(friendly_media_app(""), "");
    }
}
