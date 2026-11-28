use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use anm_sdk::websocket::{self, Message, ReceiveResult};
use serde::Deserialize;
use serde_json::json;
use url::Url;

static ACTIVE: Mutex<Option<Connection>> = Mutex::new(None);

pub(super) struct Connection(u64);

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = websocket::close(self.0);
    }
}

#[derive(Deserialize)]
struct ControlMessage {
    #[serde(rename = "type")]
    kind: String,
    edge_hash: Option<String>,
}

pub(super) fn start(
    endpoint: &str,
    session_id: &str,
    embed: &Url,
    audio_id: &str,
    quality: u16,
) -> Result<(Connection, String), String> {
    let mut endpoint = Url::parse(endpoint).map_err(|_| "alloha: invalid WebSocket URL")?;
    if endpoint.scheme() != "wss"
        || endpoint.host_str() != embed.host_str()
        || endpoint.port() != embed.port()
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.fragment().is_some()
    {
        return Err("alloha: unexpected WebSocket destination".into());
    }
    if session_id.is_empty() || session_id.len() > 4096 {
        return Err("alloha: invalid WebSocket session ID".into());
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "alloha: system clock is unavailable")?
        .as_millis() as u64;
    endpoint.query_pairs_mut().extend_pairs([
        ("sid", session_id),
        ("v", "2.1"),
        ("t", &stamp.to_string()),
    ]);
    let socket = Connection(websocket::open(
        endpoint.as_str(),
        &[("Origin".into(), embed.origin().ascii_serialization())],
    )?);
    websocket::send(
        socket.0,
        &Message::Text(
            json!({
                "type": "playback_start",
                "current_time": 0,
                "resolution": quality.to_string(),
                "track_id": audio_id,
                "speed": 1,
                "subtitle": -1,
                "ts": stamp,
            })
            .to_string(),
        ),
    )?;
    for _ in 0..12 {
        match websocket::receive(socket.0, 1000)? {
            ReceiveResult::Data(Message::Text(message)) => {
                if let Ok(message) = serde_json::from_str::<ControlMessage>(&message) {
                    if message.kind == "config_update" {
                        if let Some(hash) = message.edge_hash.filter(|value| {
                            !value.is_empty()
                                && value.len() <= 1024
                                && value.bytes().all(|byte| byte.is_ascii_graphic())
                        }) {
                            return Ok((socket, hash));
                        }
                    }
                }
            }
            ReceiveResult::Closed => return Err("alloha: WebSocket closed during setup".into()),
            _ => {}
        }
    }
    Err("alloha: playback authorization did not arrive".into())
}

pub(super) fn keep(connection: Connection) -> Result<(), String> {
    // A successful replacement closes the previous connection. The host
    // also closes the remaining connection when it unloads the module.
    *ACTIVE
        .lock()
        .map_err(|_| "alloha: playback connection unavailable")? = Some(connection);
    Ok(())
}
