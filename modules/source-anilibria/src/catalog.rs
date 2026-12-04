use serde::Deserialize;
use url::Url;

use crate::animex::module::types::{
    CatalogParams, FilterField, FilterMultiselect, FilterRange, OptionPair,
};
use crate::exports::animex::module::{
    catalog_sorting_api::SortingConfig,
    filter_ui_api::{ChoicePresentation, FilterPresentation},
};
use crate::{RawGenre, API_BASE, PAGE_SIZE};

// Values and query parameter names from AniLiberty API v1 /anime/catalog.
const TYPES: &[(&str, &str)] = &[
    ("TV", "ТВ-сериал"),
    ("ONA", "ONA"),
    ("WEB", "WEB"),
    ("OVA", "OVA"),
    ("OAD", "OAD"),
    ("MOVIE", "Фильм"),
    ("DORAMA", "Дорама"),
    ("SPECIAL", "Спешл"),
];
const SEASONS: &[(&str, &str)] = &[
    ("winter", "Зима"),
    ("spring", "Весна"),
    ("summer", "Лето"),
    ("autumn", "Осень"),
];
const AGE_RATINGS: &[(&str, &str)] = &[
    ("R0_PLUS", "0+"),
    ("R6_PLUS", "6+"),
    ("R12_PLUS", "12+"),
    ("R16_PLUS", "16+"),
    ("R18_PLUS", "18+"),
];
const PUBLISH_STATUSES: &[(&str, &str)] =
    &[("IS_ONGOING", "Онгоинг"), ("IS_NOT_ONGOING", "Не онгоинг")];
const PRODUCTION_STATUSES: &[(&str, &str)] = &[
    ("IS_IN_PRODUCTION", "Сейчас в озвучке"),
    ("IS_NOT_IN_PRODUCTION", "Озвучка завершена"),
];

struct ChoiceFilter {
    id: &'static str,
    label: &'static str,
    parameter: &'static str,
    options: &'static [(&'static str, &'static str)],
}

const CHOICE_FILTERS: &[ChoiceFilter] = &[
    ChoiceFilter {
        id: "type",
        label: "Тип аниме",
        parameter: "f[types]",
        options: TYPES,
    },
    ChoiceFilter {
        id: "publish_statuses",
        label: "Статус выхода аниме",
        parameter: "f[publish_statuses]",
        options: PUBLISH_STATUSES,
    },
    ChoiceFilter {
        id: "production_statuses",
        label: "Статус озвучки",
        parameter: "f[production_statuses]",
        options: PRODUCTION_STATUSES,
    },
    ChoiceFilter {
        id: "season",
        label: "Сезон",
        parameter: "f[seasons]",
        options: SEASONS,
    },
    ChoiceFilter {
        id: "age_ratings",
        label: "Возрастной рейтинг",
        parameter: "f[age_ratings]",
        options: AGE_RATINGS,
    },
];
const SORTS: &[(&str, &str, &str)] = &[
    ("updated", "По дате обновления", "FRESH_AT"),
    ("year", "По году выпуска", "YEAR"),
    ("rating", "По рейтингу", "RATING"),
];

#[derive(Deserialize)]
#[serde(untagged)]
enum SortSelection {
    Key(String),
    WithDirection {
        value: String,
        #[serde(default)]
        direction: String,
    },
}

pub(super) fn filters() -> Result<Vec<FilterField>, String> {
    let genres: Vec<RawGenre> =
        anm_sdk::get_json(&format!("{API_BASE}/anime/catalog/references/genres"))?;
    let years: Vec<u32> = anm_sdk::get_json(&format!("{API_BASE}/anime/catalog/references/years"))?;

    let genre_options = genres
        .into_iter()
        .filter_map(|genre| {
            let value = genre.id?.as_string();
            let label = genre.name?;
            let label = label.trim();
            (!label.is_empty()).then(|| OptionPair {
                value,
                label: label.to_string(),
            })
        })
        .collect();
    let mut fields = vec![multiselect("genre", "Жанры", genre_options)];
    if let Some((min, max)) = years.iter().min().zip(years.iter().max()) {
        fields.push(FilterField::Range(FilterRange {
            id: "year".into(),
            label: "Год".into(),
            min: *min as f32,
            max: *max as f32,
            step: Some(1.0),
            default: None,
        }));
    }
    fields.extend(CHOICE_FILTERS.iter().map(|field| {
        let options = field
            .options
            .iter()
            .map(|&(value, label)| option(value, label))
            .collect();
        multiselect(field.id, field.label, options)
    }));
    Ok(fields)
}

pub(super) fn filter_ui() -> Vec<FilterPresentation> {
    CHOICE_FILTERS
        .iter()
        .map(|field| FilterPresentation {
            id: field.id.into(),
            presentation: ChoicePresentation::CheckboxSelect,
        })
        .collect()
}

pub(super) fn sorting() -> SortingConfig {
    SortingConfig {
        id: "sort".into(),
        label: "Сортировка".into(),
        options: SORTS
            .iter()
            .map(|&(key, label, _)| option(key, label))
            .collect(),
        default: Some("updated".into()),
        directions: vec![
            option("asc", "По возрастанию"),
            option("desc", "По убыванию"),
        ],
        default_direction: Some("desc".into()),
    }
}

pub(super) fn url(explicit_search: Option<&str>, params: &CatalogParams) -> Result<String, String> {
    let mut url = Url::parse(&format!("{API_BASE}/anime/catalog/releases"))
        .map_err(|error| format!("build catalog url: {error}"))?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("limit", &PAGE_SIZE.to_string());
        query.append_pair("page", &params.page.max(1).to_string());

        if let Some(term) = search_term(explicit_search, params) {
            query.append_pair("f[search]", &term);
        }
        if let Some(sort) = sort_value(params.sort.as_deref())? {
            query.append_pair("f[sorting]", &sort);
        }

        let genres = choices(params, &["genre", "genres"])?
            .into_iter()
            .map(|id| {
                id.parse::<u32>()
                    .ok()
                    .filter(|&id| id > 0)
                    .map(|id| id.to_string())
            })
            .collect::<Option<Vec<_>>>()
            .ok_or("anilibria: invalid genre filter")?;
        if !genres.is_empty() {
            query.append_pair("f[genres]", &genres.join(","));
        }

        for field in CHOICE_FILTERS {
            let ids = match field.id {
                "type" => &["type", "types"][..],
                "season" => &["season", "seasons"][..],
                id => &[id][..],
            };
            let mut selected = Vec::new();
            for choice in choices(params, ids)? {
                // Older clients used "Movie" and "Special" for these API values.
                let value = field
                    .options
                    .iter()
                    .find(|&&(value, _)| value.eq_ignore_ascii_case(&choice))
                    .map(|&(value, _)| value)
                    .ok_or_else(|| format!("anilibria: unsupported {} filter", field.id))?;
                if !selected.contains(&value) {
                    selected.push(value);
                }
            }
            if !selected.is_empty() {
                query.append_pair(field.parameter, &selected.join(","));
            }
        }

        if let Some((_, raw)) = params.filters.iter().find(|(id, _)| id == "year") {
            let bounds: Option<[Option<u32>; 2]> =
                serde_json::from_str(raw).map_err(|_| "anilibria: invalid year range")?;
            if let Some(bounds) = bounds {
                for (key, bound) in ["f[years][from_year]", "f[years][to_year]"]
                    .into_iter()
                    .zip(bounds)
                {
                    if let Some(bound) = bound {
                        query.append_pair(key, &bound.to_string());
                    }
                }
            }
        }
    }
    Ok(url.into())
}

fn option(value: &str, label: &str) -> OptionPair {
    OptionPair {
        value: value.into(),
        label: label.into(),
    }
}

fn multiselect(id: &str, label: &str, options: Vec<OptionPair>) -> FilterField {
    FilterField::Multiselect(FilterMultiselect {
        id: id.into(),
        label: label.into(),
        options,
        default: Vec::new(),
    })
}

fn search_term(explicit: Option<&str>, params: &CatalogParams) -> Option<String> {
    [explicit, params.search.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|term| !term.is_empty())
        .map(str::to_string)
        .or_else(|| {
            params
                .filters
                .iter()
                .filter(|(key, _)| key == "q" || key == "search")
                .filter_map(|(_, raw)| {
                    let raw = raw.trim();
                    if raw.is_empty() || raw == "null" {
                        return None;
                    }
                    let term = serde_json::from_str::<String>(raw).unwrap_or_else(|_| raw.into());
                    let term = term.trim();
                    (!term.is_empty()).then(|| term.to_string())
                })
                .next()
        })
}

fn choices(params: &CatalogParams, ids: &[&str]) -> Result<Vec<String>, String> {
    let mut values = Vec::new();
    for (id, raw) in params
        .filters
        .iter()
        .filter(|(id, _)| ids.contains(&id.as_str()))
    {
        let raw = raw.trim();
        if raw.is_empty() || raw == "null" {
            continue;
        }
        if raw.starts_with('[') {
            values.extend(
                serde_json::from_str::<Vec<String>>(raw)
                    .map_err(|_| format!("anilibria: invalid {id} filter"))?,
            );
        } else {
            // Previous clients sent either a scalar or one tuple per selected value.
            let value = serde_json::from_str::<String>(raw).unwrap_or_else(|_| raw.into());
            values.extend(
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string),
            );
        }
    }
    Ok(values)
}

fn sort_value(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw
        .map(str::trim)
        .filter(|raw| !raw.is_empty() && *raw != "null")
    else {
        return Ok(None);
    };
    let selection = serde_json::from_str(raw).unwrap_or_else(|_| SortSelection::Key(raw.into()));
    let (value, direction) = match selection {
        SortSelection::Key(value) => (value, String::new()),
        SortSelection::WithDirection { value, direction } => (value, direction),
    };
    let prefix = SORTS
        .iter()
        .find(|&&(key, _, _)| key == value)
        .map(|&(_, _, prefix)| prefix)
        .ok_or("anilibria: unsupported sort value")?;
    let suffix = match direction.as_str() {
        "asc" => "ASC",
        "" | "desc" => "DESC",
        _ => return Err("anilibria: unsupported sort direction".into()),
    };
    Ok(Some(format!("{prefix}_{suffix}")))
}

#[cfg(test)]
mod tests;
