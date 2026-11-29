//! Alloha player module (`org.alloha.player`).
//!
//! Resolves native HLS from a validated `alloha.embed.v1` episode and dub.

wit_bindgen::generate!({ path: "../../vendor/sdk/wit", world: "player-module" });
#[path = "../../player-embed-common/alloha.rs"]
mod alloha;
mod authorization;
#[path = "../../player-embed-common/mod.rs"]
mod common;
mod iframe;
mod resolve;
mod session;

use animex::module::types::{Dub, PlayerCapabilities, StreamData, StreamIframe};
use exports::animex::module::player_api::Guest;
use url::Url;

fn embed_url(url: &str) -> Result<Url, String> {
    let url = common::https_url(url)?;
    alloha::validate(&url)?;
    Ok(url)
}

fn resolve_or_embed(
    embed: Url,
    prefer_embed: bool,
    native: impl FnOnce(&Url) -> Result<StreamData, String>,
    warn: impl FnOnce(&str),
) -> StreamData {
    if prefer_embed {
        return StreamData::Iframe(StreamIframe { url: embed.into() });
    }
    match native(&embed) {
        Ok(stream) => stream,
        Err(error) => {
            warn(&error);
            StreamData::Iframe(StreamIframe { url: embed.into() })
        }
    }
}

struct Component;
impl Guest for Component {
    fn describe() -> Result<PlayerCapabilities, String> {
        Ok(PlayerCapabilities {
            qualities: vec![],
            protocols: vec!["alloha.embed.v1".into()],
            languages: vec!["ru".into()],
        })
    }
    fn get_dubs(payload: String) -> Result<Vec<Dub>, String> {
        let payload = common::parse(&payload)?;
        Ok(payload
            .variants
            .into_iter()
            .enumerate()
            .map(|(index, variant)| Dub {
                id: variant.id,
                name: variant.label,
                language: variant.language,
                qualities: vec![],
                is_default: index == 0,
            })
            .collect())
    }
    fn get_link(
        payload: String,
        dub_id: String,
        quality: Option<String>,
    ) -> Result<StreamData, String> {
        let payload = common::parse(&payload)?;
        let variant = common::selected(&payload, &dub_id)?;
        let embed = embed_url(&variant.url)?;
        Ok(resolve_or_embed(
            embed,
            anm_sdk::config_get("playback.prefer_embed")
                .ok()
                .flatten()
                .as_deref()
                == Some("true"),
            |embed| resolve::stream(embed, payload.referer.as_deref(), quality.as_deref()),
            |error| anm_sdk::log_warn(&format!("{error}; using the official Alloha player")),
        ))
    }
}
export!(Component);
#[cfg(test)]
mod tests {
    use super::*;

    /// Placeholder tokens of the real shape; live values never appear here.
    const PAYLOAD: &str = r#"{"referer":"https://old.yummyani.me/","variants":[
        {"id":"Озвучка AniLibria","label":"Озвучка AniLibria","url":"https://alloha.yani.tv/?token_movie=00000000000000000000000000000000&translation=340&season=1&episode=1&token=111111111111111111111111111111&hidden=translation,season,episode"},
        {"id":"Субтитры","label":"Субтитры","language":"ru","url":"https://alloha.yani.tv/?token_movie=00000000000000000000000000000000&translation=341&season=1&episode=2&token=111111111111111111111111111111&hidden=translation,season,episode"}]}"#;

    #[test]
    fn dubs_come_from_the_payload_in_order() {
        let dubs = Component::get_dubs(PAYLOAD.into()).unwrap();
        assert_eq!(dubs.len(), 2);
        assert_eq!(dubs[0].id, "Озвучка AniLibria");
        assert!(dubs[0].is_default);
        assert!(!dubs[1].is_default);
        assert_eq!(dubs[1].language.as_deref(), Some("ru"));
    }

    #[test]
    fn resolves_the_original_embed_for_the_exact_dub() {
        let payload = common::parse(PAYLOAD).unwrap();
        let variant = common::selected(&payload, "Субтитры").unwrap();
        assert_eq!(embed_url(&variant.url).unwrap().as_str(), variant.url);
        assert!(Component::get_link(PAYLOAD.into(), "missing".into(), None).is_err());
    }

    #[test]
    fn accepts_original_embeds_with_alternate_movie_selectors_and_short_form() {
        for query in [
            "kp=1&season=1&episode=2",
            "world_art=2&season=1&episode=2",
            "token_movie=3",
        ] {
            let url = format!("https://alloha.yani.tv/?{query}&translation=340&token=fixture");
            assert_eq!(embed_url(&url).unwrap().as_str(), url);
        }
    }

    #[test]
    fn embedded_recovery_does_not_open_a_native_session() {
        let payload = common::parse(PAYLOAD).unwrap();
        let variant = common::selected(&payload, "Субтитры").unwrap();
        let stream = resolve_or_embed(
            embed_url(&variant.url).unwrap(),
            true,
            |_| panic!("native resolution must not run"),
            |_| panic!("no failure occurred"),
        );
        match stream {
            StreamData::Iframe(frame) => assert_eq!(frame.url, variant.url),
            _ => panic!("expected the official Alloha player"),
        }
    }

    #[test]
    fn malformed_native_response_falls_back_to_the_same_episode_and_dub() {
        let payload = common::parse(PAYLOAD).unwrap();
        let variant = common::selected(&payload, "Субтитры").unwrap();
        let stream = resolve_or_embed(
            embed_url(&variant.url).unwrap(),
            false,
            |_| Err("alloha: invalid playback response".into()),
            |error| assert_eq!(error, "alloha: invalid playback response"),
        );
        match stream {
            StreamData::Iframe(frame) => assert_eq!(frame.url, variant.url),
            _ => panic!("expected the official Alloha player"),
        }
    }

    #[test]
    fn rejects_foreign_hosts_paths_schemes_and_incomplete_urls() {
        for url in [
            "https://player.aksor.tv/video/0123456789abcdef0123456789abcdef",
            "https://alloha.yani.tv/video/1",
            "https://alloha.yani.tv/embed",
            // No query parameters at all.
            "https://alloha.yani.tv/",
            // Missing movie selector.
            "https://alloha.yani.tv/?translation=1&season=1&episode=1&token=1",
            // Blank required parameter.
            "https://alloha.yani.tv/?token_movie=&translation=1&season=1&episode=1&token=1",
            // Duplicate required parameter.
            "https://alloha.yani.tv/?token_movie=0&translation=1&season=1&episode=1&token=1&token=2",
            // Ambiguous movie selector and incomplete episode context.
            "https://alloha.yani.tv/?token_movie=0&kp=1&translation=1&token=1",
            "https://alloha.yani.tv/?kp=1&translation=1&episode=2&token=1",
            // Plain http and credentials are never accepted.
            "http://alloha.yani.tv/?token_movie=0&translation=1&season=1&episode=1&token=1",
            "https://user:pass@alloha.yani.tv/?token_movie=0&translation=1&season=1&episode=1&token=1",
            // Non-default ports are never accepted.
            "https://alloha.yani.tv:8443/?token_movie=0&translation=1&season=1&episode=1&token=1",
        ] {
            assert!(embed_url(url).is_err(), "must reject {url}");
        }
    }

    #[test]
    fn errors_never_echo_the_raw_url() {
        let error = embed_url("https://secret-host.example/video/path").unwrap_err();
        assert!(!error.contains("secret-host.example"), "{error}");
        assert!(!error.contains("path"), "{error}");
    }
}
