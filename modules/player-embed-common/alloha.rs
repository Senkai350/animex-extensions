//! Validation shared by the Alloha player and sources that supply its embeds.
use std::borrow::Cow;
use url::Url;

pub fn validate(url: &Url) -> Result<Option<Cow<'_, str>>, &'static str> {
    if url.scheme() != "https"
        || url.host_str() != Some("alloha.yani.tv")
        || url.path() != "/"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("alloha: invalid embed URL");
    }

    let (mut movie, mut translation, mut token, mut season, mut episode) =
        (None, None, None, None, None);
    for (name, value) in url.query_pairs() {
        let slot = match name.as_ref() {
            "token_movie" | "kp" | "world_art" => &mut movie,
            "translation" => &mut translation,
            "token" => &mut token,
            "season" => &mut season,
            "episode" => &mut episode,
            _ => continue,
        };
        if value.trim().is_empty() || slot.replace(value).is_some() {
            return Err("alloha: blank or ambiguous embed parameter");
        }
    }
    if movie.is_none() || translation.is_none() || token.is_none() {
        return Err("alloha: missing movie selector, translation or token");
    }
    if season.is_some() != episode.is_some() {
        return Err("alloha: season and episode must appear together");
    }
    Ok(episode)
}
