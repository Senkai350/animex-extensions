use std::collections::BTreeMap;

use anm_sdk::{http_request, HttpRequest};
use serde::Deserialize;
use url::{form_urlencoded, Url};

use super::{
    animex::module::types::{Header, Quality, StreamData, StreamHls, SubtitleTrack},
    authorization, common, iframe, session,
};

const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:159.0) Gecko/20100101 Firefox/159.0";
// SHA-256 of the stable AniMex client identifier, not a provider secret.
const CLIENT_ID: &str = "d56ac4a9097a70001aa6975773faab76a7ea8b86e92f65e22c658a2058254574";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Media {
    hls_source: Vec<Audio>,
    pnr: String,
    pnk: String,
    #[serde(default)]
    tracks: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Audio {
    audio_id: serde_json::Value,
    #[serde(default)]
    default: serde_json::Value,
    quality: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct Track {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default, alias = "src", alias = "file")]
    url: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default, alias = "srclang", alias = "language")]
    lang: Option<String>,
    #[serde(default)]
    default: serde_json::Value,
}

struct Selected {
    audio_id: String,
    height: u16,
    url: String,
    qualities: Vec<Quality>,
}

fn enabled(value: &serde_json::Value) -> bool {
    value.as_bool() == Some(true)
        || value.as_u64() == Some(1)
        || matches!(value.as_str(), Some("1" | "true"))
}

fn select(media: &Media, quality: Option<&str>) -> Result<Selected, String> {
    let audio = media
        .hls_source
        .iter()
        .find(|audio| enabled(&audio.default))
        .or_else(|| media.hls_source.first())
        .ok_or("alloha: no audio streams")?;
    let audio_id = match &audio.audio_id {
        serde_json::Value::String(id) if !id.is_empty() => id.clone(),
        serde_json::Value::Number(id) => id.to_string(),
        _ => return Err("alloha: missing audio track ID".into()),
    };
    let entries: BTreeMap<_, _> = audio
        .quality
        .iter()
        .filter_map(|(label, urls)| {
            let height = label.trim_end_matches('p').parse::<u16>().ok()?;
            // The provider separates ordered alternatives with the word "or".
            let url = urls
                .as_str()?
                .split_ascii_whitespace()
                .find_map(|part| common::https_url(part).ok())?;
            Some((height, url.to_string()))
        })
        .collect();
    let height = match quality {
        Some(value) => value
            .trim_end_matches('p')
            .parse::<u16>()
            .map_err(|_| "alloha: invalid quality")?,
        None => *entries
            .keys()
            .next_back()
            .ok_or("alloha: no usable HTTPS streams")?,
    };
    let url = entries
        .get(&height)
        .ok_or("alloha: selected quality is unavailable")?
        .clone();
    let qualities = entries
        .into_iter()
        .rev()
        .map(|(height, url)| Quality {
            label: format!("{height}p"),
            url,
        })
        .collect();
    Ok(Selected {
        audio_id,
        height,
        url,
        qualities,
    })
}

fn fetch(
    url: &Url,
    headers: &[(&str, &str)],
    body: Option<Vec<u8>>,
    stage: &str,
) -> Result<String, String> {
    let mut request_headers = vec![
        ("User-Agent".into(), USER_AGENT.into()),
        ("Accept-Language".into(), "ru-RU,ru;q=0.9".into()),
    ];
    request_headers.extend(
        headers
            .iter()
            .map(|(name, value)| ((*name).into(), (*value).into())),
    );
    let response = http_request(&HttpRequest {
        url: url.to_string(),
        method: body.as_ref().map(|_| "POST".into()),
        headers: request_headers,
        body,
    })
    .map_err(|_| format!("alloha: {stage} request failed"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("alloha: {stage} returned HTTP {}", response.status));
    }
    String::from_utf8(response.body).map_err(|_| format!("alloha: invalid {stage} text"))
}

fn parse_media(body: &str) -> Result<Media, String> {
    serde_json::from_str(body).map_err(|error| {
        use serde_json::error::Category;
        match error.classify() {
            Category::Data => "alloha: playback API response has no valid HLS/session data".into(),
            _ => "alloha: playback API returned an unreadable JSON response".into(),
        }
    })
}

fn subtitle_tracks(value: serde_json::Value, embed: &Url) -> Vec<SubtitleTrack> {
    let serde_json::Value::Array(tracks) = value else {
        return Vec::new();
    };

    tracks
        .into_iter()
        .filter_map(|track| {
            // An unrelated metadata or malformed track cannot invalidate the video.
            let track: Track = serde_json::from_value(track).ok()?;
            if track
                .kind
                .as_deref()
                .is_some_and(|kind| !matches!(kind, "subtitles" | "captions"))
            {
                return None;
            }
            let path = track.url?;
            if path.trim().is_empty() {
                return None;
            }
            let url = embed.join(path.trim()).ok()?;
            Some(SubtitleTrack {
                url: common::https_url(url.as_str()).ok()?.into(),
                lang: track.lang.unwrap_or_else(|| "und".into()),
                label: track.label,
                is_default: enabled(&track.default),
            })
        })
        .collect()
}

pub(super) fn stream(
    embed: &Url,
    referer: Option<&str>,
    quality: Option<&str>,
) -> Result<StreamData, String> {
    let referer = referer.ok_or("alloha: embed referer is missing")?;
    let origin = embed.origin().ascii_serialization();
    let origin_root = format!("{origin}/");
    let html = fetch(
        embed,
        &[
            ("Referer", referer),
            ("Sec-Fetch-Dest", "iframe"),
            ("Sec-Fetch-Mode", "navigate"),
            ("Sec-Fetch-Site", "cross-site"),
        ],
        None,
        "iframe",
    )?;
    let iframe::PlayerPage {
        file_id,
        seed,
        script,
    } = iframe::parse(&html, embed)?;
    let bundle = fetch(&script, &[("Referer", &origin_root)], None, "player script")?;
    let token = authorization::client_authorization(&bundle)?;
    let embed_token = embed
        .query_pairs()
        .find(|(key, _)| key == "token")
        .ok_or("alloha: embed token is missing")?
        .1;
    let body = form_urlencoded::Serializer::new(String::new())
        .extend_pairs([
            ("token", embed_token.as_ref()),
            ("av1", "false"),
            ("autoplay", "0"),
            ("audio", ""),
            ("subtitle", ""),
        ])
        .finish()
        .into_bytes();
    let endpoint = embed
        .join(&format!("/bnsi/movies/{file_id}"))
        .map_err(|_| "alloha: invalid playback URL")?;
    let borth = format!("{CLIENT_ID}|{}", iframe::decode_seed(&seed));
    let media = fetch(
        &endpoint,
        &[
            ("Referer", embed.as_str()),
            ("Origin", &origin),
            ("X-Requested-With", "XMLHttpRequest"),
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Borth", &borth),
            ("Sec-Fetch-Dest", "empty"),
            ("Sec-Fetch-Mode", "cors"),
            ("Sec-Fetch-Site", "same-origin"),
        ],
        Some(body),
        "playback API",
    )?;
    let media = parse_media(&media)?;
    let selected = select(&media, quality)?;
    let (connection, edge_hash) = session::start(
        &media.pnr,
        &media.pnk,
        embed,
        &selected.audio_id,
        selected.height,
    )?;
    session::keep(connection)?;
    Ok(StreamData::Hls(StreamHls {
        url: selected.url,
        headers: [
            ("Referer", origin_root),
            ("Origin", origin),
            ("User-Agent", USER_AGENT.into()),
            ("Authorizations", format!("Bearer {token}")),
            ("Accepts-Controls", edge_hash),
        ]
        .into_iter()
        .map(|(name, value)| Header {
            name: name.into(),
            value,
        })
        .collect(),
        qualities: selected.qualities,
        subtitles: subtitle_tracks(media.tracks, embed),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_failed_response_stage_without_echoing_its_payload() {
        for (body, expected) in [
            ("<html>private</html>", "unreadable JSON"),
            (r#"{"error":"private"}"#, "no valid HLS/session data"),
        ] {
            let error = parse_media(body).err().unwrap();
            assert!(error.contains(expected), "{error}");
            assert!(!error.contains("private"));
        }
    }

    #[test]
    fn keeps_both_caption_tracks_in_the_same_language_and_ignores_other_entries() {
        let embed = Url::parse("https://alloha.yani.tv/").unwrap();
        let tracks = subtitle_tracks(
            serde_json::json!([
                {"kind": "captions", "label": "Full", "language": "rus", "src": "//cdn.example/dialogue.vtt"},
                {"kind": "captions", "label": "Signs", "language": "rus", "src": "/signs.vtt", "default": 1},
                {"kind": "thumbnails", "src": "/preview.vtt"},
                {"kind": "captions", "src": 42},
                {"kind": "captions", "src": "http://example.org/insecure.vtt"},
                {"kind": "captions", "src": ""}
            ]),
            &embed,
        );
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].url, "https://cdn.example/dialogue.vtt");
        assert_eq!(tracks[1].url, "https://alloha.yani.tv/signs.vtt");
        assert_eq!(tracks[0].lang, tracks[1].lang);
        assert!(tracks[1].is_default);
        assert!(subtitle_tracks(serde_json::Value::Null, &embed).is_empty());
    }

    #[test]
    fn honors_default_audio_and_requested_quality() {
        let media: Media = serde_json::from_str(
            r#"{
            "pnr":"wss://alloha.yani.tv/socket","pnk":"fixture",
            "hlsSource":[
                {"audioId":"first","quality":{"720":"https://other.example/720.m3u8"}},
                {"audioId":12,"default":true,"quality":{
                    "1080":"https://media.example/1080.m3u8",
                    "720":"http://media.example/720.m3u8 or https://media.example/720.m3u8"
                }}
            ]
        }"#,
        )
        .unwrap();
        let selected = select(&media, Some("720p")).unwrap();
        assert_eq!(selected.audio_id, "12");
        assert_eq!(selected.url, "https://media.example/720.m3u8");
        assert_eq!(selected.qualities[0].label, "1080p");
        assert_eq!(select(&media, None).unwrap().height, 1080);
        assert!(select(&media, Some("480p")).is_err());
    }
}
