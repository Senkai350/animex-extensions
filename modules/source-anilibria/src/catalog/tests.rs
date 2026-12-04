use std::collections::BTreeMap;

use super::*;

fn params(filters: &[(&str, &str)]) -> CatalogParams {
    CatalogParams {
        page: 2,
        search: None,
        sort: None,
        filters: filters
            .iter()
            .map(|&(id, raw)| (id.into(), raw.into()))
            .collect(),
    }
}

fn pairs(explicit_search: Option<&str>, params: &CatalogParams) -> BTreeMap<String, String> {
    let url = Url::parse(&url(explicit_search, params).unwrap()).unwrap();
    let pairs: Vec<_> = url.query_pairs().into_owned().collect();
    let unique: BTreeMap<_, _> = pairs.iter().cloned().collect();
    assert_eq!(pairs.len(), unique.len());
    unique
}

#[test]
fn combines_catalog_filters_sort_search_and_pagination() {
    let mut params = params(&[
        ("genre", r#"["8","15"]"#),
        ("type", r#"["MOVIE","SPECIAL"]"#),
        ("season", r#"["winter","autumn"]"#),
        ("year", "[2000,2026]"),
        ("age_ratings", r#"["R12_PLUS","R16_PLUS"]"#),
        ("publish_statuses", r#"["IS_NOT_ONGOING"]"#),
        ("production_statuses", r#"["IS_NOT_IN_PRODUCTION"]"#),
    ]);
    params.search = Some("запасной запрос".into());
    params.sort = Some(r#"{"value":"year","direction":"asc"}"#.into());

    let expected = [
        ("page", "2"),
        ("limit", "25"),
        ("f[search]", "Аниме + фильм"),
        ("f[sorting]", "YEAR_ASC"),
        ("f[genres]", "8,15"),
        ("f[types]", "MOVIE,SPECIAL"),
        ("f[seasons]", "winter,autumn"),
        ("f[years][from_year]", "2000"),
        ("f[years][to_year]", "2026"),
        ("f[age_ratings]", "R12_PLUS,R16_PLUS"),
        ("f[publish_statuses]", "IS_NOT_ONGOING"),
        ("f[production_statuses]", "IS_NOT_IN_PRODUCTION"),
    ];
    assert_eq!(
        pairs(Some(" Аниме + фильм "), &params),
        expected
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect()
    );
    assert_eq!(pairs(Some(" "), &params)["f[search]"], "запасной запрос");
}

#[test]
fn accepts_legacy_choices_and_open_year_bounds() {
    let query = pairs(
        None,
        &params(&[
            ("genre", "8"),
            ("genres", "15"),
            ("type", r#""Movie""#),
            ("types", "Special"),
            ("season", "winter"),
            ("year", "[null,2020]"),
            ("q", r#""песня""#),
        ]),
    );
    assert_eq!(query["f[genres]"], "8,15");
    assert_eq!(query["f[types]"], "MOVIE,SPECIAL");
    assert_eq!(query["f[seasons]"], "winter");
    assert_eq!(query["f[years][to_year]"], "2020");
    assert!(!query.contains_key("f[years][from_year]"));
    assert_eq!(query["f[search]"], "песня");
    let query = pairs(None, &params(&[("year", "[2000,null]")]));
    assert_eq!(query["f[years][from_year]"], "2000");
    assert!(!query.contains_key("f[years][to_year]"));
}

#[test]
fn omits_unset_filters_and_keeps_api_defaults() {
    let params = params(&[
        ("genre", "[]"),
        ("type", "null"),
        ("season", ""),
        ("year", "[null,null]"),
        ("q", r#"" ""#),
    ]);
    let query = pairs(None, &params);
    assert_eq!(
        query.keys().map(String::as_str).collect::<Vec<_>>(),
        ["limit", "page"]
    );
}

#[test]
fn maps_every_advertised_sort_to_the_api_enum() {
    let expected = [
        ("updated", "FRESH_AT_ASC", "FRESH_AT_DESC"),
        ("year", "YEAR_ASC", "YEAR_DESC"),
        ("rating", "RATING_ASC", "RATING_DESC"),
    ];
    assert_eq!(sorting().options.len(), expected.len());
    for (option, (key, ascending, descending)) in sorting().options.iter().zip(expected) {
        assert_eq!(option.value, key);
        for (direction, expected) in [("asc", ascending), ("desc", descending), ("", descending)] {
            let raw = serde_json::json!({ "value": key, "direction": direction }).to_string();
            assert_eq!(sort_value(Some(&raw)).unwrap().as_deref(), Some(expected));
        }
    }
}

#[test]
fn rejects_malformed_years_and_unknown_enum_values() {
    for filters in [
        [("year", "[2020]")],
        [("type", r#"["unsupported"]"#)],
        [("age_ratings", r#"["R21_PLUS"]"#)],
        [("genre", r#"["not an id"]"#)],
    ] {
        assert!(url(None, &params(&filters)).is_err(), "{filters:?}");
    }
}
