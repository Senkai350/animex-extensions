const MIN_TOKEN_LENGTH: usize = 340;
const MAX_TOKEN_LENGTH: usize = 420;

/// Extracts the public client token from the current Alloha `app.[hash].js` format.
/// Returns a slice of the bundle, and fails if the signature is missing or ambiguous.
pub fn client_authorization(script: &str) -> Result<&str, &'static str> {
    let bytes = script.as_bytes();
    let mut token = None;

    for (index, _) in script.match_indices(['\'', '"']) {
        let start = index + 1;
        let Some(length) = bytes[start..]
            .iter()
            .take(MAX_TOKEN_LENGTH + 1)
            .position(|byte| !byte.is_ascii_alphanumeric())
        else {
            continue;
        };
        if length < MIN_TOKEN_LENGTH || bytes[start + length] != bytes[index] {
            continue;
        }

        let escapes = bytes[..index]
            .iter()
            .rev()
            .take_while(|&&byte| byte == b'\\')
            .count();
        if escapes % 2 != 0 {
            continue;
        }

        let candidate = &script[start..start + length];
        if token.is_some_and(|previous| previous != candidate) {
            return Err("alloha: ambiguous client authorization in player script");
        }
        token = Some(candidate);
    }

    token.ok_or("alloha: client authorization signature missing from player script")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_either_quote_style_and_both_length_limits() {
        for (quote, length) in [('"', MIN_TOKEN_LENGTH), ('\'', MAX_TOKEN_LENGTH)] {
            let token = "Z0a".repeat(length.div_ceil(3));
            let token = &token[..length];
            let script = format!("const title='Аллоха',auth={quote}{token}{quote};");
            assert_eq!(client_authorization(&script), Ok(token));
        }
    }

    #[test]
    fn rejects_bad_boundaries_and_characters() {
        let token = "A".repeat(MIN_TOKEN_LENGTH);
        for script in [
            format!("const auth='{}';", &token[1..]),
            format!("const auth=\"{}\";", "A".repeat(MAX_TOKEN_LENGTH + 1)),
            format!("const auth='{token}\";"),
            format!(r#"const auth="\'{token}\'";"#),
            format!("const auth='{}-';", &token[1..]),
            format!("const auth='{token}é';"),
        ] {
            assert!(client_authorization(&script).is_err());
        }
    }

    #[test]
    fn accepts_repetition_and_reports_distinct_candidates_without_echoing_them() {
        let first = "a".repeat(MIN_TOKEN_LENGTH);
        let second = "b".repeat(MIN_TOKEN_LENGTH);
        let repeated = format!("let a='{first}', b=\"{first}\";");
        assert_eq!(client_authorization(&repeated), Ok(first.as_str()));
        let ambiguous = format!("let a='{first}', b=\"{second}\";");
        assert_eq!(
            client_authorization(&ambiguous),
            Err("alloha: ambiguous client authorization in player script")
        );
    }
}
