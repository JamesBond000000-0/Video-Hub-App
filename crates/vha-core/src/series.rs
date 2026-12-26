//! Series hierarchy: the serde model for `series.json` (series ->
//! season -> episode), the store helpers and the pure ordering and
//! identity helpers. Storage lives beside `settings.json` in the
//! resolved settings directory (see [`series_path`]), is written
//! atomically with a `.bak` of the previous file, and is never
//! overwritten after a failed load (the caller keeps saving blocked in
//! that state).
//! Moved here from the desktop shell (Task 20); the desktop
//! series.rs is a thin shim. Localized error text stays with the
//! shell: load returns the raw underlying error and save takes an
//! error formatter, so the file bytes and failure behavior match the
//! desktop store exactly while this module stays i18n-free.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// External catalogue identity of a series: `provider` names the
/// catalogue and `id` is the record id within it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesRef {
    pub provider: String,
    pub id: String,
}

/// One episode file in a season. `hash` is the item identity;
/// `hub_path` + `file_name` locate the file without re-reading the hub.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeRef {
    pub hash: String,
    pub hub_path: String,
    pub file_name: String,
    /// Episode number inside the season; `None` when unknown (sorted
    /// last).
    #[serde(default)]
    pub number: Option<i64>,
    /// Unix seconds when the episode was added; the sort tiebreak.
    #[serde(default)]
    pub added_at: u64,
}

/// One season of a series: `number` is the season number (0 for
/// specials), `name` an optional display override.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Season {
    pub number: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub episodes: Vec<EpisodeRef>,
}

/// One series: `id` is stable across renames (see [`new_series_id`]),
/// `external` links it to a catalogue entry when known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub external: Option<SeriesRef>,
    #[serde(default)]
    pub seasons: Vec<Season>,
}

/// The whole `series.json` document. Missing fields read as their
/// defaults, so a file written by an older build still loads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SeriesFile {
    pub version: u32,
    pub series: Vec<Series>,
}

impl Default for SeriesFile {
    fn default() -> Self {
        Self {
            version: 1,
            series: Vec::new(),
        }
    }
}

/// `series.json` beside `settings.json` in the resolved settings
/// directory (portable mode included, since the caller passes the same
/// directory `VhaState` used).
pub fn series_path(settings_dir: &Path) -> PathBuf {
    settings_dir.join("series.json")
}

/// Read `series.json`: a missing file is the empty default, an
/// unreadable or malformed file is an error (the caller must block
/// saving so a malformed file is never overwritten).
pub fn load_series(path: &Path) -> Result<SeriesFile, String> {
    if !path.exists() {
        return Ok(SeriesFile::default());
    }
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// Save `series.json` atomically (pretty JSON, `.bak` of the previous
/// file, `.tmp` renamed over the destination), with the localized
/// error text supplied by the caller as
/// `format_error("series.json", underlying_error)`.
pub fn save_series(
    path: &Path,
    data: &SeriesFile,
    format_error: impl Fn(&str, &str) -> String,
) -> Result<(), String> {
    crate::json_util::save_json_store_like(path, data, "series.json", format_error)
}

/// Index of the series whose external reference equals `reference`
/// (provider and id both match), if any.
pub fn find_by_external(series: &[Series], reference: &SeriesRef) -> Option<usize> {
    series.iter().position(|series| {
        series
            .external
            .as_ref()
            .is_some_and(|external| external == reference)
    })
}

/// Insert `episode` into `season` (created when missing) or replace the
/// episode with the same `hash` there. Returns whether a new episode
/// was inserted (`false` when an existing one was replaced).
pub fn upsert_episode(series: &mut Series, season: i64, episode: EpisodeRef) -> bool {
    let index = match series
        .seasons
        .iter()
        .position(|entry| entry.number == season)
    {
        Some(index) => index,
        None => {
            series.seasons.push(Season {
                number: season,
                name: None,
                episodes: Vec::new(),
            });
            series.seasons.len() - 1
        }
    };
    let episodes = &mut series.seasons[index].episodes;
    match episodes.iter_mut().find(|entry| entry.hash == episode.hash) {
        Some(existing) => {
            *existing = episode;
            false
        }
        None => {
            episodes.push(episode);
            true
        }
    }
}

/// Seasons in display order: `number` ascending. The sort is stable,
/// so equal numbers keep the saved order.
pub fn sorted_seasons(series: &Series) -> Vec<&Season> {
    let mut seasons: Vec<&Season> = series.seasons.iter().collect();
    seasons.sort_by_key(|season| season.number);
    seasons
}

/// Episodes in display order: `number` ascending with unknown numbers
/// last, ties broken by `added_at` ascending. The sort is stable, so
/// equal keys keep the saved order.
pub fn sorted_episodes(season: &Season) -> Vec<&EpisodeRef> {
    let mut episodes: Vec<&EpisodeRef> = season.episodes.iter().collect();
    episodes.sort_by_key(|episode| {
        (
            episode.number.is_none(),
            episode.number.unwrap_or(i64::MAX),
            episode.added_at,
        )
    });
    episodes
}

/// A trimmed, non-empty name that does not collide with `existing`:
/// blank input becomes "シリーズ", duplicates get a " (2)" suffix
/// (then " (3)", ...).
pub fn unique_name(wanted: &str, existing: &[&str]) -> String {
    crate::json_util::unique_name_with_default(wanted, "シリーズ", existing)
}

/// Fresh series id: `series-<n>` starting after the current count and
/// skipping ids already taken (collision-checked, deterministic).
pub fn new_series_id(existing: &[Series]) -> String {
    let mut number = existing.len() + 1;
    loop {
        let candidate = format!("series-{number}");
        if !existing.iter().any(|series| series.id == candidate) {
            return candidate;
        }
        number += 1;
    }
}

/// Compact episode label: `S1E5`, or `S1` when the episode number is
/// unknown.
pub fn episode_label(season: i64, episode: Option<i64>) -> String {
    match episode {
        Some(number) => format!("S{season}E{number}"),
        None => format!("S{season}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn test_error(label: &str, error: &str) -> String {
        format!("{label}: {error}")
    }

    fn episode(hash: &str, number: Option<i64>, added_at: u64) -> EpisodeRef {
        EpisodeRef {
            hash: hash.into(),
            hub_path: "C:\\hub".into(),
            file_name: format!("{hash}.mp4"),
            number,
            added_at,
        }
    }

    fn series(id: &str, name: &str) -> Series {
        Series {
            id: id.into(),
            name: name.into(),
            external: None,
            seasons: Vec::new(),
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-series-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_and_load_roundtrip_a_japanese_name() {
        let dir = temp_dir("roundtrip");
        let path = series_path(&dir);
        let mut file = SeriesFile::default();
        let mut entry = series("series-1", "冬のアニメ");
        entry.external = Some(SeriesRef {
            provider: "tmdb".into(),
            id: "42".into(),
        });
        assert!(upsert_episode(&mut entry, 1, episode("h1", Some(1), 10)));
        file.series.push(entry);
        save_series(&path, &file, test_error).unwrap();
        let loaded = load_series(&path).unwrap();
        assert_eq!(loaded, file);
        assert_eq!(loaded.series[0].name, "冬のアニメ");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_is_default_and_malformed_is_err() {
        let dir = temp_dir("load");
        let path = dir.join("series.json");
        let _ = std::fs::remove_file(&path);
        assert_eq!(load_series(&path).unwrap(), SeriesFile::default());
        std::fs::write(&path, "{not json").unwrap();
        assert!(load_series(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_json_with_missing_fields_still_loads() {
        let value = json!({
            "series": [{
                "id": "s",
                "name": "N",
                "seasons": [{
                    "number": 1,
                    "episodes": [
                        { "hash": "h", "hubPath": "p", "fileName": "f.mp4" }
                    ]
                }]
            }]
        });
        let file: SeriesFile = serde_json::from_value(value).unwrap();
        assert_eq!(file.version, 1);
        assert_eq!(file.series[0].external, None);
        assert_eq!(file.series[0].seasons[0].name, None);
        assert_eq!(file.series[0].seasons[0].episodes[0].number, None);
        assert_eq!(file.series[0].seasons[0].episodes[0].added_at, 0);
    }

    #[test]
    fn serde_uses_camel_case_field_names() {
        let file = SeriesFile {
            version: 1,
            series: vec![Series {
                id: "s".into(),
                name: "n".into(),
                external: Some(SeriesRef {
                    provider: "tmdb".into(),
                    id: "42".into(),
                }),
                seasons: vec![Season {
                    number: 1,
                    name: Some("S".into()),
                    episodes: vec![episode("h", Some(2), 3)],
                }],
            }],
        };
        let value = serde_json::to_value(&file).unwrap();
        assert_eq!(value["series"][0]["external"]["provider"], "tmdb");
        assert_eq!(
            value["series"][0]["seasons"][0]["episodes"][0]["hubPath"],
            "C:\\hub"
        );
        assert_eq!(
            value["series"][0]["seasons"][0]["episodes"][0]["addedAt"],
            3
        );
        assert_eq!(serde_json::from_value::<SeriesFile>(value).unwrap(), file);
    }

    #[test]
    fn finds_a_series_by_external_reference() {
        let mut a = series("series-1", "A");
        a.external = Some(SeriesRef {
            provider: "tmdb".into(),
            id: "42".into(),
        });
        let all = [a, series("series-2", "B")];
        let reference = |provider: &str, id: &str| SeriesRef {
            provider: provider.into(),
            id: id.into(),
        };
        assert_eq!(find_by_external(&all, &reference("tmdb", "42")), Some(0));
        assert_eq!(find_by_external(&all, &reference("tmdb", "43")), None);
        assert_eq!(find_by_external(&all, &reference("tvdb", "42")), None);
    }

    #[test]
    fn upsert_replaces_the_same_hash_and_creates_the_season() {
        let mut entry = series("s", "S");
        assert!(upsert_episode(&mut entry, 2, episode("h", Some(1), 10)));
        assert!(!upsert_episode(&mut entry, 2, episode("h", Some(5), 20)));
        assert_eq!(entry.seasons.len(), 1);
        assert_eq!(entry.seasons[0].number, 2);
        assert_eq!(entry.seasons[0].episodes.len(), 1);
        assert_eq!(entry.seasons[0].episodes[0].number, Some(5));
        assert_eq!(entry.seasons[0].episodes[0].added_at, 20);
        assert!(upsert_episode(&mut entry, 1, episode("other", None, 0)));
        assert_eq!(entry.seasons.len(), 2);
        assert_eq!(entry.seasons[1].number, 1);
        assert_eq!(entry.seasons[1].episodes.len(), 1);
    }

    #[test]
    fn sorted_seasons_is_numeric_order() {
        let mut entry = series("s", "S");
        for number in [3, 1, 2] {
            upsert_episode(&mut entry, number, episode(&format!("h{number}"), None, 0));
        }
        let numbers: Vec<i64> = sorted_seasons(&entry)
            .iter()
            .map(|season| season.number)
            .collect();
        assert_eq!(numbers, vec![1, 2, 3]);
    }

    #[test]
    fn sorted_episodes_puts_unknown_numbers_last_and_breaks_ties_by_added_at() {
        let season = Season {
            number: 1,
            name: None,
            episodes: vec![
                episode("c", None, 1),
                episode("b", Some(2), 30),
                episode("a", Some(2), 10),
                episode("d", None, 0),
                episode("e", Some(1), 99),
            ],
        };
        let hashes: Vec<&str> = sorted_episodes(&season)
            .iter()
            .map(|entry| entry.hash.as_str())
            .collect();
        assert_eq!(hashes, vec!["e", "a", "b", "d", "c"]);
    }

    #[test]
    fn unique_name_defaults_to_series_and_suffixes_duplicates() {
        assert_eq!(unique_name("  ", &[]), "シリーズ");
        assert_eq!(unique_name(" 冬 ", &[]), "冬");
        assert_eq!(unique_name("冬", &["冬"]), "冬 (2)");
        assert_eq!(unique_name("冬", &["冬", "冬 (2)"]), "冬 (3)");
    }

    #[test]
    fn new_series_id_skips_existing_ids() {
        assert_eq!(new_series_id(&[]), "series-1");
        let all = vec![series("series-1", "A"), series("series-2", "B")];
        assert_eq!(new_series_id(&all), "series-3");
        // A gap-free count alone is not enough: an already taken id is skipped.
        let taken = vec![series("series-2", "B")];
        assert_eq!(new_series_id(&taken), "series-3");
    }

    #[test]
    fn episode_label_is_compact() {
        assert_eq!(episode_label(1, Some(5)), "S1E5");
        assert_eq!(episode_label(2, None), "S2");
    }

    #[test]
    fn series_path_sits_beside_settings() {
        let dir = PathBuf::from("C:\\config");
        assert_eq!(series_path(&dir), dir.join("series.json"));
    }
}
