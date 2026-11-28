use std::{fmt, sync::LazyLock};

use regex::Regex;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde::Deserialize;
use url::Url;

static FILE_LIST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)\bconst\s+fileList\s*=\s*JSON\.parse\(\s*'((?:\\.|[^'\\])*)'\s*\)")
        .expect("fileList pattern")
});
static TAGS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<(meta|script)\b(?:[^>"']|"[^"]*"|'[^']*')*>"#).expect("tag pattern")
});
static ATTRIBUTES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\s+([a-zA-Z][a-zA-Z0-9_:-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')"#)
        .expect("attribute pattern")
});

#[derive(Deserialize)]
struct ActiveFile {
    id: u64,
}

struct FindActive<'a>(&'a mut Option<u64>);

impl<'de> Visitor<'de> for FindActive<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the player file list")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
        while let Some(key) = map.next_key::<String>()? {
            if key == "active" {
                *self.0 = Some(map.next_value::<ActiveFile>()?.id);
                // Leave as soon as the top-level active file is known. The
                // following catalog can contain thousands of unrelated rows.
                return Err(de::Error::custom("active file found"));
            }
            map.next_value::<IgnoredAny>()?;
        }
        Ok(())
    }
}

pub(super) struct PlayerPage {
    pub file_id: u64,
    pub seed: String,
    pub script: Url,
}

fn file_id(html: &str) -> Result<u64, String> {
    let raw = FILE_LIST
        .captures(html)
        .and_then(|parts| parts.get(1))
        .ok_or("alloha: fileList missing")?;
    let mut json = String::with_capacity(raw.len() + 2);
    json.push('"');
    let mut chars = raw.as_str().chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => match chars.next() {
                Some('\'') => json.push('\''),
                Some(escaped) => {
                    json.push('\\');
                    json.push(escaped);
                }
                None => return Err("alloha: invalid fileList escape".into()),
            },
            '"' => json.push_str("\\\""),
            _ => json.push(ch),
        }
    }
    json.push('"');
    let inner: String =
        serde_json::from_str(&json).map_err(|_| "alloha: invalid fileList string")?;
    let mut id = None;
    let _ = serde_json::Deserializer::from_str(&inner).deserialize_map(FindActive(&mut id));
    id.ok_or_else(|| "alloha: invalid active file".into())
}

pub(super) fn parse(html: &str, embed: &Url) -> Result<PlayerPage, String> {
    let mut seed = None;
    let mut script = None;
    for tag in TAGS.captures_iter(html) {
        let attributes = ATTRIBUTES.captures_iter(&tag[0]).map(|parts| {
            (
                parts.get(1).unwrap().as_str(),
                parts.get(2).or_else(|| parts.get(3)).unwrap().as_str(),
            )
        });
        if tag[1].eq_ignore_ascii_case("meta") {
            let mut viewport = false;
            let mut content = None;
            for (key, value) in attributes {
                if key.eq_ignore_ascii_case("name") {
                    viewport = value == "viewporti";
                }
                if key.eq_ignore_ascii_case("content") {
                    content = Some(value);
                }
            }
            if viewport {
                seed = content
                    .map(super::common::unescape)
                    .filter(|value| !value.is_empty() && value.len() <= 4096 && value.is_ascii());
            }
        } else if let Some((_, src)) = attributes
            .into_iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("src"))
        {
            if let Ok(url) = embed.join(&super::common::unescape(src)) {
                let filename = url.path().rsplit('/').next().unwrap_or_default();
                let same_origin = url.origin() == embed.origin()
                    && url.username().is_empty()
                    && url.password().is_none();
                if same_origin && filename.starts_with("app.") && filename.ends_with(".js") {
                    script.get_or_insert(url);
                }
            }
        }
    }
    Ok(PlayerPage {
        file_id: file_id(html)?,
        seed: seed.ok_or("alloha: player seed missing or invalid")?,
        script: script.ok_or("alloha: same-origin player script missing")?,
    })
}

pub(super) fn decode_seed(seed: &str) -> String {
    if seed.len() < 2 {
        return seed.into();
    }
    let input = unbucket(&unbucket(seed.as_bytes(), true), false);
    let modulus = (input.len() + 1..)
        .find(|&n| (2..).take_while(|&i| i * i <= n).all(|i| n % i != 0))
        .expect("next prime");
    let mut index = 0;
    let mut output = vec![0; input.len()];
    for byte in input {
        loop {
            index = (index + 2) % modulus;
            if index < output.len() {
                break;
            }
        }
        output[index] = byte;
    }
    String::from_utf8(output).expect("seed parser accepts only ASCII")
}

fn unbucket(input: &[u8], by_length: bool) -> Vec<u8> {
    let bits = (input.len() - 1).ilog2() as usize + 1;
    let bucket = |index: usize| {
        if by_length {
            index.checked_ilog2().map_or(0, |value| value as usize + 1)
        } else if index == 0 {
            bits
        } else {
            index.trailing_zeros() as usize
        }
    };
    let mut counts = vec![0; bits + 1];
    for index in 0..input.len() {
        counts[bucket(index)] += 1;
    }
    let mut positions = vec![0; bits + 1];
    let mut offset = 0;
    for index in 0..=bits {
        let part = if by_length { bits - index } else { index };
        positions[part] = offset;
        offset += counts[part];
    }
    (0..input.len())
        .map(|index| {
            let pos = &mut positions[bucket(index)];
            let value = input[*pos];
            *pos += 1;
            value
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_same_origin_assets_and_decodes_json_without_evaluation() {
        let embed = Url::parse("https://alloha.yani.tv/?token=fixture").unwrap();
        let page = r#"<meta content='abc' name='viewporti'><script src='https://example.org/app.bad.js'></script><script src='/build/app.ok.js'></script><script>const fileList = JSON.parse('{"active":{"id":42},"label":"L\'ami \\"show\\""}');</script>"#;
        let parsed = parse(page, &embed).unwrap();
        assert_eq!(parsed.file_id, 42);
        assert_eq!(parsed.script.path(), "/build/app.ok.js");
        assert_eq!(parsed.seed, "abc");
    }
}
