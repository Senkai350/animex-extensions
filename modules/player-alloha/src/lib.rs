//! Alloha player module (`org.alloha.player`).
//!
//! Resolves native HLS from a validated `alloha.embed.v1` episode and dub.

wit_bindgen::generate!({ path: "../../vendor/sdk/wit", world: "player-module" });
mod authorization;
#[path = "../../player-embed-common/mod.rs"]
mod common;
mod iframe;
mod resolve;
mod session;

use animex::module::types::{Dub, PlayerCapabilities, StreamData};
use exports::animex::module::player_api::Guest;
use url::Url;

const HOST: &str = "alloha.yani.tv";
const REQUIRED_PARAMS: &[&str] = &["token_movie", "translation", "season", "episode", "token"];

fn embed_url(url: &str) -> Result<Url, String> {
    let url = common::https_url(url)?;
    if url.host_str() != Some(HOST) {
        // Never echo the raw host or path in errors.
        return Err("alloha: unexpected host".into());
    }
    if url.port().is_some() {
        return Err("alloha: non-default ports are not allowed".into());
    }
    if url.path() != "/" {
        return Err("alloha: unexpected path".into());
    }
    let mut present: Vec<String> = Vec::new();
    for (name, value) in url.query_pairs() {
        let name = name.into_owned();
        if !REQUIRED_PARAMS.contains(&name.as_str()) {
            continue;
        }
        // Required parameters appear exactly once and are never blank.
        if present.contains(&name) || value.trim().is_empty() {
            return Err("alloha: malformed required parameter".into());
        }
        present.push(name);
    }
    for required in REQUIRED_PARAMS {
        if !present.iter().any(|name| name == required) {
            return Err(format!("alloha: missing '{required}' parameter"));
        }
    }
    Ok(url)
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
        resolve::stream(
            &embed_url(&variant.url)?,
            payload.referer.as_deref(),
            quality.as_deref(),
        )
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
    fn rejects_foreign_hosts_paths_schemes_and_incomplete_urls() {
        for url in [
            "https://player.aksor.tv/video/0123456789abcdef0123456789abcdef",
            "https://alloha.yani.tv/video/1",
            "https://alloha.yani.tv/embed",
            // No query parameters at all.
            "https://alloha.yani.tv/",
            // Missing `token_movie`.
            "https://alloha.yani.tv/?translation=1&season=1&episode=1&token=1",
            // Blank required parameter.
            "https://alloha.yani.tv/?token_movie=&translation=1&season=1&episode=1&token=1",
            // Duplicate required parameter.
            "https://alloha.yani.tv/?token_movie=0&translation=1&season=1&episode=1&token=1&token=2",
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
