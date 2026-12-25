//! Persons view-model conversions (Phase 5 Task 17):
//! payload -> VM conversions split out of `persons.rs`;
//! the `PersonsView` component stays in `persons.rs` and
//! re-exports these items as `crate::persons::...`.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

// shortcut: BatchMode::label/help, batch_note and the scan notes read the global i18n catalog via t/t_args, so these helpers are not strictly pure; revisit when the VM layer moves to core or i18n is injected.
use crate::i18n::{t, t_args};

/// View model for one person card / sidebar row, derived from a
/// `index.persons[]` record of the slim `face-index-returning`
/// payload. `display_name` is the person's name when non-empty,
/// otherwise `Person {num}` (see [`persons_from_payload`]).
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PersonVm {
    pub person_id: String,
    pub name: String,
    pub display_name: String,
    pub video_hashes: Vec<String>,
    pub face_count: u64,
    pub hidden: bool,
    pub representative_face_id: String,
    pub attributes_label: Option<String>,
}

/// View model for one slim-index group summary
/// (`videos{hash}.groups[]`): one (video, within-video group) unit
/// for the groups / unassigned panels. `times` are deduped and
/// sorted ascending. Groups with an empty `representative_face_id`
/// are kept (they render a row without a thumbnail so move/split
/// remain possible — spec builder amendment, diverging from
/// Angular's `rebuildDerivedCache`, which drops them).
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GroupVm {
    pub video_hash: String,
    pub group_id: i64,
    pub person_id: String,
    pub representative_face_id: String,
    pub face_count: u64,
    pub times: Vec<f64>,
}

/// The `index` object of a slim payload, or `None` for shapes with
/// no usable index: Null payload, missing/`null` index, or a
/// model-mismatch payload (mismatch-zeroed shapes read as empty
/// everywhere — pinned by the Task 2 brief).
#[allow(dead_code)]
fn index_of(payload: &Value) -> Option<&Value> {
    if payload.get("modelMismatch").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let index = payload.get("index")?;
    if index.is_null() {
        None
    } else {
        Some(index)
    }
}

/// Alias of [`crate::helpers::string_field`] under this module's
/// local name.
fn str_field(value: &Value, key: &str) -> String {
    crate::helpers::string_field(value, key)
}

fn u64_field(value: &Value, key: &str) -> u64 {
    match value.get(key) {
        Some(number) => number
            .as_u64()
            .unwrap_or_else(|| number.as_f64().map(|f| f as u64).unwrap_or(0)),
        None => 0,
    }
}

/// Unnamed-person number: `personId.strip_prefix('p').parse::<u64>()
/// .unwrap_or(0)` (brief-pinned; note this differs from Angular's
/// `parseInt(personId.substring(1))` for odd ids like `p12abc`).
#[allow(dead_code)]
fn display_name_for(person_id: &str, name: &str) -> String {
    if !name.is_empty() {
        return name.to_string();
    }
    let num = person_id
        .strip_prefix('p')
        .and_then(|rest| rest.parse::<u64>().ok())
        .unwrap_or(0);
    format!("Person {num}")
}

/// Persons of the slim payload, in payload order. Empty for Null /
/// missing-index / `index:null` / model-mismatch payloads.
#[allow(dead_code)]
pub(crate) fn persons_from_payload(payload: &Value) -> Vec<PersonVm> {
    let Some(persons) = index_of(payload)
        .and_then(|index| index.get("persons"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for person in persons {
        if person.as_object().is_none() {
            continue;
        }
        let person_id = str_field(person, "personId");
        let name = str_field(person, "name");
        let video_hashes = person
            .get("videoHashes")
            .and_then(Value::as_array)
            .map(|hashes| {
                hashes
                    .iter()
                    .filter_map(|hash| hash.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        out.push(PersonVm {
            display_name: display_name_for(&person_id, &name),
            person_id,
            name,
            video_hashes,
            face_count: u64_field(person, "faceCount"),
            hidden: person
                .get("hidden")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            representative_face_id: str_field(person, "representativeFaceId"),
            attributes_label: attributes_label(person),
        });
    }
    out
}

/// Sidebar order (Angular `sidebarPersons`): hidden persons
/// excluded, `video_hashes.len()` desc then `face_count` desc
/// (stable for remaining ties), capped at 10.
#[allow(dead_code)]
pub(crate) fn sidebar_person_ids(persons: &[PersonVm]) -> Vec<String> {
    let mut visible: Vec<&PersonVm> = persons.iter().filter(|p| !p.hidden).collect();
    visible.sort_by(|a, b| {
        b.video_hashes
            .len()
            .cmp(&a.video_hashes.len())
            .then_with(|| b.face_count.cmp(&a.face_count))
    });
    visible
        .iter()
        .take(10)
        .map(|p| p.person_id.clone())
        .collect()
}

/// Persons-screen order (Angular `persons()`): visible first, then
/// hidden; within each block `video_hashes.len()` desc then
/// `face_count` desc (stable for remaining ties).
#[allow(dead_code)]
pub(crate) fn screen_person_ids(persons: &[PersonVm]) -> Vec<String> {
    let mut sorted: Vec<&PersonVm> = persons.iter().collect();
    sorted.sort_by(|a, b| {
        a.hidden
            .cmp(&b.hidden)
            .then_with(|| b.video_hashes.len().cmp(&a.video_hashes.len()))
            .then_with(|| b.face_count.cmp(&a.face_count))
    });
    sorted.iter().map(|p| p.person_id.clone()).collect()
}

/// All slim groups of the payload (any owner, including unassigned
/// and empty-representative groups), ordered face-count desc, then
/// video hash asc, then group id asc (Angular groups-panel order).
#[allow(dead_code)]
fn all_groups(payload: &Value) -> Vec<GroupVm> {
    let Some(videos) = index_of(payload)
        .and_then(|index| index.get("videos"))
        .and_then(Value::as_object)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (hash, entry) in videos {
        let Some(groups) = entry.get("groups").and_then(Value::as_array) else {
            continue;
        };
        for group in groups {
            if group.as_object().is_none() {
                continue;
            }
            let mut times: Vec<f64> = group
                .get("times")
                .and_then(Value::as_array)
                .map(|times| times.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            times.dedup();
            out.push(GroupVm {
                video_hash: hash.clone(),
                group_id: group.get("groupId").and_then(Value::as_i64).unwrap_or(0),
                person_id: str_field(group, "personId"),
                representative_face_id: str_field(group, "representativeFaceId"),
                face_count: u64_field(group, "faceCount"),
                times,
            });
        }
    }
    out.sort_by(|a, b| {
        b.face_count
            .cmp(&a.face_count)
            .then_with(|| a.video_hash.cmp(&b.video_hash))
            .then_with(|| a.group_id.cmp(&b.group_id))
    });
    out
}

/// Groups owned by `person_id` (`""` = unassigned), from the slim
/// payload's per-video `groups[]`.
#[allow(dead_code)]
pub(crate) fn groups_for_person(payload: &Value, person_id: &str) -> Vec<GroupVm> {
    all_groups(payload)
        .into_iter()
        .filter(|group| group.person_id == person_id)
        .collect()
}

/// Groups with no owning person (`personId == ""` in the slim
/// payload), e.g. after a move-to-unassigned.
#[allow(dead_code)]
pub(crate) fn unassigned_groups(payload: &Value) -> Vec<GroupVm> {
    groups_for_person(payload, "")
}

/// Face ids that have a 256px display crop: the union of all
/// groups' non-empty `representativeFaceId` (only group
/// representatives got a display crop at scan time).
#[allow(dead_code)]
pub(crate) fn display_crop_face_ids(payload: &Value) -> HashSet<String> {
    all_groups(payload)
        .into_iter()
        .map(|group| group.representative_face_id)
        .filter(|face_id| !face_id.is_empty())
        .collect()
}

/// Crop-kind selection: `use_aligned` is true (aligned crop) when
/// `face_id` has no display crop, false (display crop) when it is
/// in `display_crops`.
#[allow(dead_code)]
pub(crate) fn crop_kind_for(face_id: &str, display_crops: &HashSet<String>) -> bool {
    let use_aligned = !display_crops.contains(face_id);
    use_aligned
}

/// Attributes label for one person record, mirroring Angular
/// `attributeLabel` (persons.component.ts) plus the template's
/// estimated marker (`PERSONS.estimated` = "est.", rendered as a
/// separate span after the label in persons.component.html):
/// `♂` when sex is "M", else `♀`, then the age decade band and the
/// rounded majority agreement. `None` when the person carries no
/// `attributes` object.
#[allow(dead_code)]
pub(crate) fn attributes_label(person: &Value) -> Option<String> {
    let attributes = person.get("attributes")?;
    if attributes.as_object().is_none() {
        return None;
    }
    let symbol = if attributes.get("sex").and_then(Value::as_str) == Some("M") {
        "♂"
    } else {
        "♀"
    };
    let age_median = attributes
        .get("ageMedian")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let band = (age_median / 10.0).floor() * 10.0;
    let agreement = attributes
        .get("sexAgreement")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let percent = (agreement * 100.0).round() as i64;
    Some(format!("{symbol} · {band:.0}s · {percent}% est."))
}

/// Face settings with missing keys filled from the core defaults
/// (mirrors core `face_settings_with_defaults`: defaults object
/// overlaid with the saved object's keys, extra keys preserved;
/// a non-object `settings` yields the defaults object itself).
/// Note `autoScanNew` defaults to true.
#[allow(dead_code)]
pub(crate) fn with_face_defaults(settings: &Value) -> Value {
    let mut filled = json!({
        "enabled": false,
        "modelPack": "quality",
        "maxFramesPerVideo": 60,
        "sampleIntervalSec": 30,
        "minFaceSizePx": 40,
        "clusterThreshold": 0.5,
        "autoScanNew": true,
        "attributesEnabled": false,
        "attributeSamplesPerGroup": 5,
        "provider": "auto"
    });
    if let (Some(target), Some(source)) = (filled.as_object_mut(), settings.as_object()) {
        for (key, value) in source {
            target.insert(key.clone(), value.clone());
        }
    }
    filled
}

/// The three batch modes of the persons screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BatchMode {
    Learn,
    Assign,
    Cleanup,
}

impl BatchMode {
    pub const ALL: [BatchMode; 3] = [BatchMode::Learn, BatchMode::Assign, BatchMode::Cleanup];

    pub fn id(self) -> &'static str {
        match self {
            BatchMode::Learn => "learn",
            BatchMode::Assign => "assign",
            BatchMode::Cleanup => "cleanup",
        }
    }

    pub fn from_id(id: &str) -> BatchMode {
        match id {
            "assign" => BatchMode::Assign,
            "cleanup" => BatchMode::Cleanup,
            _ => BatchMode::Learn,
        }
    }

    pub fn label(self) -> String {
        match self {
            BatchMode::Learn => t("persons.batch.learnLabel"),
            BatchMode::Assign => t("persons.batch.assignLabel"),
            BatchMode::Cleanup => t("persons.batch.cleanupLabel"),
        }
    }

    pub fn help(self) -> String {
        match self {
            BatchMode::Learn => t("persons.batch.learnHelp"),
            BatchMode::Assign => t("persons.batch.assignHelp"),
            BatchMode::Cleanup => t("persons.batch.cleanupHelp"),
        }
    }
}

/// Saved confidence from appState (`faceMatchThreshold`), clamped to
/// [0, 1].
pub(crate) fn match_threshold_from_settings(settings: &Value) -> f64 {
    crate::settings::app_state_f64(settings, "faceMatchThreshold")
        .map(vha_core::face_batch::normalize_match_threshold)
        .unwrap_or(vha_core::face_batch::DEFAULT_MATCH_THRESHOLD)
}

/// Human note for one `face-batch-result` summary ("" for Null).
pub(crate) fn batch_note(result: &Value) -> String {
    if result.is_null() {
        return String::new();
    }
    if let Some(error) = result.get("error").and_then(Value::as_str) {
        return t_args("persons.batch.failed", &[("error", error)]);
    }
    match result
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or_default()
    {
        "learn" => t_args(
            "persons.batch.learnNote",
            &[
                ("learned", &u64_field(result, "learned").to_string()),
                ("repaired", &u64_field(result, "repaired").to_string()),
            ],
        ),
        "assign" => t_args(
            "persons.batch.assignNote",
            &[
                ("assigned", &u64_field(result, "assigned").to_string()),
                ("persons", &u64_field(result, "persons").to_string()),
                (
                    "threshold",
                    &format!(
                        "{:.2}",
                        result
                            .get("threshold")
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0)
                    ),
                ),
            ],
        ),
        "cleanup" => t_args(
            "persons.batch.cleanupNote",
            &[
                ("deleted", &u64_field(result, "deleted").to_string()),
                ("targets", &u64_field(result, "targets").to_string()),
                ("failed", &u64_field(result, "failed").to_string()),
            ],
        ),
        _ => String::new(),
    }
}

/// One "looks like" candidate chip for an unassigned group.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LookAlikeVm {
    pub person_id: String,
    pub display_name: String,
    pub similarity: f64,
}

/// Candidates core attached to one unassigned group key
/// (`payload.looksLike[key]`, best first), with display names resolved
/// from the persons list. Malformed entries are skipped.
pub(crate) fn looks_like_for_group(
    payload: &Value,
    group_key: &str,
    persons: &[PersonVm],
) -> Vec<LookAlikeVm> {
    let Some(entries) = payload
        .get("looksLike")
        .and_then(|map| map.get(group_key))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries {
        let person_id = str_field(entry, "personId");
        if person_id.is_empty() {
            continue;
        }
        let display_name = persons
            .iter()
            .find(|person| person.person_id == person_id)
            .map(|person| person.display_name.clone())
            .unwrap_or_else(|| person_id.clone());
        out.push(LookAlikeVm {
            person_id,
            display_name,
            similarity: entry
                .get("similarity")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
        });
    }
    out
}

/// JS `Number#toString`-style spelling for seek values: integral
/// values print without a fraction (`42`, `42000`), others trim to
/// six decimal places (`42.5`).
fn seek_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        let text = format!("{value:.6}");
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        if trimmed.is_empty() || trimmed == "-" {
            "0".to_string()
        } else {
            trimmed.to_string()
        }
    }
}

/// Split a free-form player-args template on whitespace, honoring
/// single/double quotes (mirrors core `split_player_args`, which
/// re-splits the joined string at launch time).
fn split_template_args(template: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for character in template.chars() {
        if escaped {
            current.push(character);
            escaped = false;
        } else if character == '\\' && quote == Some('"') {
            escaped = true;
        } else if let Some(active) = quote {
            if character == active {
                quote = None;
            } else {
                current.push(character);
            }
        } else if character == '"' || character == '\'' {
            quote = Some(character);
        } else if character.is_whitespace() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Seek arguments for `player` at `t_secs`, plus the user's args
/// template — a pure port of Angular `FaceService.playVideoAt`
/// (face.service.ts:412-430): VLC `--start-time=` (seconds), MPC
/// `/start ` (milliseconds, two tokens), PotPlayer `/seek=`
/// (seconds, matched by the `pot` substring), mpv `--start=`
/// (seconds). Unrecognised and empty players get no seek token
/// (Angular leaves `timestampArgs` empty; for an empty player the
/// caller uses the OS-default open path instead). The returned
/// tokens feed [`join_player_args`] for core
/// `open_media_at_timestamp`, whose single string arg is re-split
/// quote-aware by core.
pub(crate) fn seek_args_for_player(player: &str, args_template: &str, t_secs: f64) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let lowered = player.to_lowercase();
    if lowered.contains("vlc") {
        out.push(format!("--start-time={}", seek_number(t_secs)));
    } else if lowered.contains("mpc") {
        out.push("/start".to_string());
        out.push(seek_number(1000.0 * t_secs));
    } else if lowered.contains("pot") {
        out.push(format!("/seek={}", seek_number(t_secs)));
    } else if lowered.contains("mpv") {
        out.push(format!("--start={}", seek_number(t_secs)));
    }
    out.extend(split_template_args(args_template));
    out
}

/// Join argv tokens into the single args string core
/// `open_media_at_timestamp` expects (it re-splits quote-aware):
/// tokens containing whitespace or quotes are double-quoted with
/// backslash escapes so they survive the round trip as one token.
pub(crate) fn join_player_args(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            if arg.is_empty()
                || arg
                    .chars()
                    .any(|c| c.is_whitespace() || c == '"' || c == '\'')
            {
                let escaped = arg.replace('\\', "\\\\").replace('"', "\\\"");
                format!("\"{escaped}\"")
            } else {
                arg.clone()
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// Angular persons `formatTime`: floored seconds as `m:ss` with no
/// hours rollover (3661s -> `"61:01"`), negatives clamped to 0.
/// Kept separate from the details-pane formatter, which rounds and
/// rolls into hours.
pub(crate) fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "0:00".to_string();
    }
    let total = seconds.floor() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

/// Core group-edit key for a slim group: `"<videoHash>#<groupId>"`
/// (the unit `face_split_person` / `face_move_groups` accept).
pub(crate) fn group_key(group: &GroupVm) -> String {
    format!("{}#{}", group.video_hash, group.group_id)
}

/// Earliest sampled second per person (from that person's groups'
/// times), for the card "first at" line. Unassigned groups and
/// persons without times are absent from the map.
pub(super) fn earliest_time_by_person(payload: &Value) -> HashMap<String, f64> {
    let mut earliest: HashMap<String, f64> = HashMap::new();
    for group in all_groups(payload) {
        if group.person_id.is_empty() {
            continue;
        }
        if let Some(first) = group.times.first() {
            let entry = earliest.entry(group.person_id).or_insert(*first);
            if *first < *entry {
                *entry = *first;
            }
        }
    }
    earliest
}

/// View model for one detected face in the viewer panel, from a
/// `face-get-person-faces` record (`{faceId, videoHash, t, groupId,
/// excluded?}`). The two representative flags are derived from the
/// CURRENT slim index payload (spec amendment: the viewer does not
/// clear its faces cache on index receipt; only badges/rings
/// refresh): `is_group_representative` is the ★ (the face's
/// `videoHash`+`groupId` slim group names it as
/// `representativeFaceId`); `is_person_representative` is the ring
/// (the face is the viewed person's `representativeFaceId`).
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PersonFaceVm {
    pub face_id: String,
    pub video_hash: String,
    pub group_id: i64,
    pub t: f64,
    pub excluded: bool,
    pub is_group_representative: bool,
    pub is_person_representative: bool,
}

/// Viewer faces for `person_id` from the cached `face_faces` value
/// (the `faces[]` array of `face-person-faces-returning`; anything
/// non-array reads as no faces yet), with ★/ring flags recomputed
/// from the slim `payload`. Records without a `faceId` are skipped.
/// On a model-mismatch payload the slim helpers read empty, so both
/// flags come out false while the face records themselves survive.
pub(crate) fn person_faces_view(
    payload: &Value,
    person_id: &str,
    faces: &Value,
) -> Vec<PersonFaceVm> {
    let Some(records) = faces.as_array() else {
        return Vec::new();
    };
    let group_reps: HashMap<(String, i64), String> = all_groups(payload)
        .into_iter()
        .map(|group| {
            (
                (group.video_hash, group.group_id),
                group.representative_face_id,
            )
        })
        .collect();
    let person_rep = persons_from_payload(payload)
        .iter()
        .find(|person| person.person_id == person_id)
        .map(|person| person.representative_face_id.clone())
        .unwrap_or_default();
    let mut out = Vec::new();
    for record in records {
        if record.as_object().is_none() {
            continue;
        }
        let face_id = str_field(record, "faceId");
        if face_id.is_empty() {
            continue;
        }
        let video_hash = str_field(record, "videoHash");
        let group_id = record.get("groupId").and_then(Value::as_i64).unwrap_or(-1);
        let is_group_representative = group_reps
            .get(&(video_hash.clone(), group_id))
            .map(|rep| rep == &face_id)
            .unwrap_or(false);
        out.push(PersonFaceVm {
            is_person_representative: !person_rep.is_empty() && person_rep == face_id,
            face_id,
            video_hash,
            group_id,
            t: record.get("t").and_then(Value::as_f64).unwrap_or(0.0),
            excluded: record
                .get("excluded")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            is_group_representative,
        });
    }
    out
}

/// Note after a scan settles with no persons: the most likely cause is
/// missing model files, so point at the settings section.
pub(crate) fn scan_settled_note(persons: usize) -> Option<String> {
    if persons == 0 {
        Some(t("persons.scanSettledEmpty"))
    } else {
        None
    }
}

/// Actionable note when the scan request itself fails.
pub(crate) fn scan_start_error_note(error: &str) -> String {
    t_args("persons.scanStartError", &[("error", error)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn scan_notes_guide_when_nothing_found_or_start_fails() {
        assert_eq!(scan_settled_note(3), None);
        assert!(scan_settled_note(0).unwrap().contains("モデル"));
        let err = scan_start_error_note("no hub");
        assert!(err.contains("no hub"));
        assert!(err.contains("確認してください"));
        assert!(t("persons.scanTimeout").contains("再起動"));
    }

    /// Slim-payload fixture mirroring core `face::payload()`:
    /// p000001 unnamed (1 video, 10 faces), p000004 named "Bob"
    /// (3 videos, 11 faces, attributes), p000002 hidden (2 videos,
    /// 99 faces). Groups include an empty-representative unassigned
    /// group (must still render, per spec builder amendments) and
    /// unsorted/duplicated times.
    fn sample_payload() -> Value {
        json!({
            "index": {
                "version": 1,
                "modelId": "buffalo_l-r50",
                "clusterThreshold": 0.5,
                "persons": [
                    { "personId": "p000001", "name": "", "representativeFaceId": "faceA1",
                      "videoHashes": ["hashA"], "faceCount": 10, "hidden": false },
                    { "personId": "p000004", "name": "Bob", "representativeFaceId": "faceB1",
                      "videoHashes": ["hashA", "hashB", "hashC"], "faceCount": 11, "hidden": false,
                      "attributes": { "sex": "M", "sexAgreement": 0.93, "ageMedian": 34.5, "sampleCount": 5 } },
                    { "personId": "p000002", "name": "", "representativeFaceId": "",
                      "videoHashes": ["hashA", "hashB"], "faceCount": 99, "hidden": true }
                ],
                "videos": {
                    "hashB": { "status": "done", "groups": [
                        { "groupId": 0, "personId": "p000004", "representativeFaceId": "faceB1",
                          "faceCount": 3, "times": [30.0, 10.0, 10.0] },
                        { "groupId": 1, "personId": "", "representativeFaceId": "",
                          "faceCount": 2, "times": [5.0] }
                    ]},
                    "hashA": { "status": "done", "groups": [
                        { "groupId": 2, "personId": "p000001", "representativeFaceId": "faceA1",
                          "faceCount": 4, "times": [44.0, 3.0, 44.0, 12.0] },
                        { "groupId": 0, "personId": "p000004", "representativeFaceId": "faceA0",
                          "faceCount": 7, "times": [1.0] }
                    ]}
                }
            },
            "modelMismatch": false,
            "stats": { "scannedVideos": 2, "videosWithFaces": 2, "totalFaces": 21, "totalGroups": 4, "totalPersons": 3 }
        })
    }

    fn vm(person_id: &str, videos: usize, faces: u64, hidden: bool) -> PersonVm {
        PersonVm {
            person_id: person_id.to_string(),
            name: String::new(),
            display_name: format!("Person {}", person_id),
            video_hashes: vec!["h".to_string(); videos],
            face_count: faces,
            hidden,
            representative_face_id: String::new(),
            attributes_label: None,
        }
    }

    #[test]
    fn persons_from_payload_maps_fields_and_display_names() {
        let persons = persons_from_payload(&sample_payload());
        assert_eq!(persons.len(), 3);
        let first = &persons[0];
        assert_eq!(first.person_id, "p000001");
        assert_eq!(first.name, "");
        assert_eq!(first.display_name, "Person 1");
        assert_eq!(first.video_hashes, vec!["hashA".to_string()]);
        assert_eq!(first.face_count, 10);
        assert!(!first.hidden);
        assert_eq!(first.representative_face_id, "faceA1");
        assert_eq!(first.attributes_label, None);
        let bob = &persons[1];
        assert_eq!(bob.display_name, "Bob");
        assert_eq!(bob.video_hashes.len(), 3);
        assert_eq!(bob.attributes_label.as_deref(), Some("♂ · 30s · 93% est."));
        let hidden = &persons[2];
        assert_eq!(hidden.display_name, "Person 2");
        assert!(hidden.hidden);
        assert_eq!(hidden.representative_face_id, "");
    }

    #[test]
    fn persons_from_payload_unnamed_numbering_for_odd_ids() {
        let payload = json!({
            "index": { "persons": [
                { "personId": "p000123", "name": "" },
                { "personId": "x999", "name": "" },
                { "personId": "p12abc", "name": "" },
                { "personId": "P000005", "name": "" },
                { "personId": "p", "name": "" },
                { "personId": "", "name": "" }
            ]},
            "modelMismatch": false
        });
        let persons = persons_from_payload(&payload);
        let names: Vec<&str> = persons.iter().map(|p| p.display_name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "Person 123",
                "Person 0",
                "Person 0",
                "Person 0",
                "Person 0",
                "Person 0"
            ]
        );
    }

    #[test]
    fn persons_from_payload_empty_for_null_missing_and_mismatch() {
        assert!(persons_from_payload(&Value::Null).is_empty());
        assert!(persons_from_payload(&json!({})).is_empty());
        assert!(persons_from_payload(&json!({ "index": null, "modelMismatch": false })).is_empty());
        assert!(persons_from_payload(&json!({ "index": { "persons": null } })).is_empty());
        // Model mismatch zeroed/empty shape (index present but flagged).
        let mismatch = json!({
            "index": { "persons": [{ "personId": "p000001", "name": "Bob" }] },
            "modelMismatch": true,
            "stats": { "totalPersons": 0 }
        });
        assert!(persons_from_payload(&mismatch).is_empty());
        // Garbage entries are skipped, well-formed ones kept.
        let mixed = json!({
            "index": { "persons": [42, "junk", { "personId": "p000007", "name": "Zed" }] }
        });
        let persons = persons_from_payload(&mixed);
        assert_eq!(persons.len(), 1);
        assert_eq!(persons[0].display_name, "Zed");
    }

    #[test]
    fn sidebar_person_ids_excludes_hidden_orders_and_caps_at_ten() {
        let persons = persons_from_payload(&sample_payload());
        // p000004 (3 videos) before p000001 (1 video); hidden p000002
        // excluded despite the highest face count.
        assert_eq!(sidebar_person_ids(&persons), vec!["p000004", "p000001"]);
        // Ties: videos desc, then faces desc, then input order (stable).
        let tied = vec![
            vm("p000001", 1, 5, false),
            vm("p000002", 1, 9, false),
            vm("p000003", 2, 0, false),
            vm("p000004", 1, 5, false),
        ];
        assert_eq!(
            sidebar_person_ids(&tied),
            vec!["p000003", "p000002", "p000001", "p000004"]
        );
        // Cap: 12 visible persons -> top 10 by videos desc.
        let many: Vec<PersonVm> = (0..12)
            .map(|i| vm(&format!("p{i:06}"), i, 0, false))
            .collect();
        let top = sidebar_person_ids(&many);
        assert_eq!(top.len(), 10);
        assert_eq!(top[0], "p000011");
        assert_eq!(top[9], "p000002");
    }

    #[test]
    fn screen_person_ids_visible_first_then_hidden_within_each_ordered() {
        let persons = persons_from_payload(&sample_payload());
        assert_eq!(
            screen_person_ids(&persons),
            vec!["p000004", "p000001", "p000002"]
        );
        // Hidden block keeps its own videos/faces ordering; visible
        // block likewise, independent of the other block's counts.
        let mixed = vec![
            vm("h-small", 1, 1, true),
            vm("v-small", 1, 50, false),
            vm("h-big", 5, 0, true),
            vm("v-big", 3, 1, false),
        ];
        assert_eq!(
            screen_person_ids(&mixed),
            vec!["v-big", "v-small", "h-big", "h-small"]
        );
        assert!(screen_person_ids(&[]).is_empty());
    }

    #[test]
    fn groups_for_person_maps_slim_groups_and_sorts_times() {
        let payload = sample_payload();
        let bob_groups = groups_for_person(&payload, "p000004");
        assert_eq!(bob_groups.len(), 2);
        // Face-count desc order: hashA#0 (7) before hashB#0 (3).
        assert_eq!(bob_groups[0].video_hash, "hashA");
        assert_eq!(bob_groups[0].group_id, 0);
        assert_eq!(bob_groups[0].person_id, "p000004");
        assert_eq!(bob_groups[0].representative_face_id, "faceA0");
        assert_eq!(bob_groups[0].face_count, 7);
        assert_eq!(bob_groups[0].times, vec![1.0]);
        assert_eq!(bob_groups[1].video_hash, "hashB");
        assert_eq!(bob_groups[1].times, vec![10.0, 30.0]);
        // Deduped + sorted ascending.
        let first_groups = groups_for_person(&payload, "p000001");
        assert_eq!(first_groups.len(), 1);
        assert_eq!(first_groups[0].times, vec![3.0, 12.0, 44.0]);
        assert!(groups_for_person(&payload, "p999999").is_empty());
        assert!(groups_for_person(&Value::Null, "p000001").is_empty());
    }

    #[test]
    fn unassigned_groups_includes_empty_representative_rows() {
        let payload = sample_payload();
        let unassigned = unassigned_groups(&payload);
        assert_eq!(unassigned.len(), 1);
        assert_eq!(unassigned[0].video_hash, "hashB");
        assert_eq!(unassigned[0].group_id, 1);
        assert_eq!(unassigned[0].person_id, "");
        // Empty representative still renders a row (move/split stay
        // possible) — no thumb is a view concern.
        assert_eq!(unassigned[0].representative_face_id, "");
        assert_eq!(unassigned[0].face_count, 2);
        // groups_for_person("") is the unassigned set.
        assert_eq!(groups_for_person(&payload, ""), unassigned);
        // Mismatch-zeroed payloads yield no groups anywhere.
        let mismatch = json!({
            "index": { "videos": { "h": { "groups": [
                { "groupId": 0, "personId": "p000001", "representativeFaceId": "f1", "faceCount": 1, "times": [0.0] }
            ]}}},
            "modelMismatch": true
        });
        assert!(unassigned_groups(&mismatch).is_empty());
        assert!(groups_for_person(&mismatch, "p000001").is_empty());
    }

    #[test]
    fn display_crop_face_ids_unions_nonempty_representatives() {
        let ids = display_crop_face_ids(&sample_payload());
        let expected: HashSet<String> = ["faceA1", "faceB1", "faceA0"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(ids, expected);
        assert!(!ids.contains(""));
        assert!(display_crop_face_ids(&Value::Null).is_empty());
        assert!(display_crop_face_ids(&json!({ "index": null })).is_empty());
    }

    #[test]
    fn crop_kind_for_aligned_when_not_a_display_crop() {
        let display: HashSet<String> = ["faceA1".to_string()].into_iter().collect();
        // In the display set -> display crop (use_aligned = false).
        assert!(!crop_kind_for("faceA1", &display));
        // Not in the set -> aligned crop (use_aligned = true).
        assert!(crop_kind_for("faceOther", &display));
        assert!(crop_kind_for("", &display));
        assert!(crop_kind_for("faceA1", &HashSet::new()));
    }

    #[test]
    fn attributes_label_matches_angular_wording() {
        let person = json!({
            "attributes": { "sex": "M", "sexAgreement": 0.93, "ageMedian": 34.5, "sampleCount": 5 }
        });
        assert_eq!(
            attributes_label(&person).as_deref(),
            Some("♂ · 30s · 93% est.")
        );
        let female = json!({
            "attributes": { "sex": "F", "sexAgreement": 0.5, "ageMedian": 9.9, "sampleCount": 2 }
        });
        assert_eq!(
            attributes_label(&female).as_deref(),
            Some("♀ · 0s · 50% est.")
        );
        // JS Math.round(92.5) == 93; band floors to the decade.
        let rounding = json!({
            "attributes": { "sex": "M", "sexAgreement": 0.925, "ageMedian": 40.0 }
        });
        assert_eq!(
            attributes_label(&rounding).as_deref(),
            Some("♂ · 40s · 93% est.")
        );
        // Any sex other than "M" takes the female symbol (Angular ternary).
        let other = json!({
            "attributes": { "sex": "?", "sexAgreement": 1.0, "ageMedian": 29.9 }
        });
        assert_eq!(
            attributes_label(&other).as_deref(),
            Some("♀ · 20s · 100% est.")
        );
    }

    #[test]
    fn attributes_label_none_without_attributes() {
        assert_eq!(attributes_label(&json!({})), None);
        assert_eq!(attributes_label(&json!({ "attributes": null })), None);
        assert_eq!(attributes_label(&Value::Null), None);
        assert_eq!(attributes_label(&json!({ "name": "Bob" })), None);
    }

    #[test]
    fn with_face_defaults_fills_missing_and_defaults_for_non_objects() {
        let expected_defaults = json!({
            "enabled": false,
            "modelPack": "quality",
            "maxFramesPerVideo": 60,
            "sampleIntervalSec": 30,
            "minFaceSizePx": 40,
            "clusterThreshold": 0.5,
            "autoScanNew": true,
            "attributesEnabled": false,
            "attributeSamplesPerGroup": 5,
            "provider": "auto"
        });
        assert_eq!(with_face_defaults(&json!({})), expected_defaults);
        assert_eq!(with_face_defaults(&Value::Null), expected_defaults);
        assert_eq!(with_face_defaults(&json!(42)), expected_defaults);
        assert_eq!(with_face_defaults(&json!("sparse")), expected_defaults);
        assert_eq!(with_face_defaults(&json!([])), expected_defaults);
        // autoScanNew defaults true even when the key is absent (spec
        // amendment) — explicitly pinned above via expected_defaults,
        // and saved values always win.
        let sparse = json!({ "enabled": true, "modelPack": "lvface", "clusterThreshold": 0.7 });
        let filled = with_face_defaults(&sparse);
        assert_eq!(filled["enabled"], Value::Bool(true));
        assert_eq!(filled["modelPack"], "lvface");
        assert_eq!(filled["clusterThreshold"], 0.7);
        assert_eq!(filled["autoScanNew"], Value::Bool(true));
        assert_eq!(filled["provider"], "auto");
        assert_eq!(filled["maxFramesPerVideo"], 60);
        // Explicit false autoScanNew is preserved, not re-defaulted.
        let off = with_face_defaults(&json!({ "autoScanNew": false }));
        assert_eq!(off["autoScanNew"], Value::Bool(false));
    }

    #[test]
    fn seek_args_for_player_vlc_seconds_form() {
        assert_eq!(
            seek_args_for_player("C:\\Program Files\\VideoLAN\\VLC\\vlc.exe", "", 42.0),
            vec!["--start-time=42".to_string()]
        );
        // Case-insensitive player match; template tokens follow the
        // seek token (Angular finalArgs order).
        assert_eq!(
            seek_args_for_player("VLC.EXE", "--fullscreen", 42.5),
            vec!["--start-time=42.5".to_string(), "--fullscreen".to_string()]
        );
    }

    #[test]
    fn seek_args_for_player_mpc_milliseconds_form() {
        assert_eq!(
            seek_args_for_player("mpc-hc64.exe", "", 42.0),
            vec!["/start".to_string(), "42000".to_string()]
        );
        assert_eq!(
            seek_args_for_player("MPC", "/play", 1.5),
            vec![
                "/start".to_string(),
                "1500".to_string(),
                "/play".to_string()
            ]
        );
    }

    #[test]
    fn seek_args_for_player_potplayer_and_mpv_forms() {
        assert_eq!(
            seek_args_for_player("PotPlayerMini64.exe", "", 3.0),
            vec!["/seek=3".to_string()]
        );
        assert_eq!(
            seek_args_for_player("mpv.exe", "--keep-open", 90.0),
            vec!["--start=90".to_string(), "--keep-open".to_string()]
        );
    }

    #[test]
    fn seek_args_for_player_unknown_and_empty_have_no_seek_token() {
        // Angular leaves timestampArgs empty for unrecognised players;
        // the caller falls back to the default app for an empty player.
        assert_eq!(
            seek_args_for_player("wmplayer.exe", "--x", 10.0),
            vec!["--x".to_string()]
        );
        assert_eq!(
            seek_args_for_player("", "--x", 10.0),
            vec!["--x".to_string()]
        );
        assert!(seek_args_for_player("", "", 10.0).is_empty());
    }

    #[test]
    fn seek_args_template_splitting_honours_quotes() {
        assert_eq!(
            seek_args_for_player("vlc", "--sub-file=\"a b.srt\" --fullscreen", 1.0),
            vec![
                "--start-time=1".to_string(),
                "--sub-file=a b.srt".to_string(),
                "--fullscreen".to_string()
            ]
        );
    }

    #[test]
    fn join_player_args_requotes_tokens_with_spaces() {
        // Core `open_media_at_timestamp` takes one args string and
        // re-splits it (quote-aware), so a token containing a space
        // must be re-quoted here to survive the round trip.
        let joined = join_player_args(&[
            "--start-time=1".to_string(),
            "--sub-file=a b.srt".to_string(),
        ]);
        assert_eq!(joined, "--start-time=1 \"--sub-file=a b.srt\"");
        assert_eq!(join_player_args(&[]), "");
    }

    #[test]
    fn format_time_is_angular_m_ss_floored() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(44.9), "0:44");
        assert_eq!(format_time(65.0), "1:05");
        // No hours rollover in Angular's persons formatTime.
        assert_eq!(format_time(3661.0), "61:01");
        assert_eq!(format_time(-5.0), "0:00");
    }

    #[test]
    fn person_faces_view_derives_group_star_and_person_ring() {
        // Slim payload: p000001's representative is faceA1 (also the
        // hashA#2 group representative); hashB#0's representative is
        // faceB1 (= p000004's person representative).
        let payload = sample_payload();
        let faces = json!([
            { "faceId": "faceA1", "videoHash": "hashA", "groupId": 2, "t": 12.0, "excluded": true },
            { "faceId": "faceA9", "videoHash": "hashA", "groupId": 2, "t": 44.0 },
            { "faceId": "faceB1", "videoHash": "hashB", "groupId": 0, "t": 10.5 },
            { "faceId": "faceX", "videoHash": "hashZ", "groupId": 9, "t": 1.0 },
            { "videoHash": "hashA", "groupId": 2, "t": 3.0 },
            42,
            "junk"
        ]);
        let view = person_faces_view(&payload, "p000001", &faces);
        // FaceId-less / non-object records are skipped.
        assert_eq!(view.len(), 4);
        // faceA1: group representative (★) AND p000001's pinned
        // representative (ring); excluded passes through.
        assert_eq!(view[0].face_id, "faceA1");
        assert_eq!(view[0].video_hash, "hashA");
        assert_eq!(view[0].group_id, 2);
        assert_eq!(view[0].t, 12.0);
        assert!(view[0].excluded);
        assert!(view[0].is_group_representative);
        assert!(view[0].is_person_representative);
        // faceA9: same group, not its representative; excluded
        // defaults to false when absent.
        assert!(!view[1].excluded);
        assert!(!view[1].is_group_representative);
        assert!(!view[1].is_person_representative);
        // faceB1: its own group's representative (★ derivation is
        // group-based regardless of owner) but not p000001's ring.
        assert!(view[2].is_group_representative);
        assert!(!view[2].is_person_representative);
        // faceX: unknown group -> neither flag.
        assert!(!view[3].is_group_representative);
        assert!(!view[3].is_person_representative);
        // Viewing p000004 instead: the ring moves to faceB1.
        let bobs = person_faces_view(&payload, "p000004", &faces);
        assert!(bobs[2].is_person_representative);
        assert!(!bobs[0].is_person_representative);
        // Unknown person: no ring anywhere.
        let nobody = person_faces_view(&payload, "p999999", &faces);
        assert!(nobody.iter().all(|f| !f.is_person_representative));
    }

    #[test]
    fn person_faces_view_empty_shapes_and_mismatch_zeroed_flags() {
        let payload = sample_payload();
        assert!(person_faces_view(&payload, "p000001", &Value::Null).is_empty());
        assert!(person_faces_view(&payload, "p000001", &json!({})).is_empty());
        assert!(person_faces_view(&payload, "p000001", &json!([])).is_empty());
        assert!(person_faces_view(
            &Value::Null,
            "p000001",
            &json!([
                { "faceId": "faceA1", "videoHash": "hashA", "groupId": 2, "t": 12.0 }
            ])
        )
        .iter()
        .all(|f| !f.is_group_representative && !f.is_person_representative));
        // Model mismatch: slim helpers read empty, so flags clear,
        // but the face records themselves (incl. excluded) survive.
        let mismatch = json!({
            "index": { "persons": [
                { "personId": "p000001", "name": "", "representativeFaceId": "faceA1",
                  "videoHashes": ["hashA"], "faceCount": 10, "hidden": false }
            ], "videos": {
                "hashA": { "status": "done", "groups": [
                    { "groupId": 2, "personId": "p000001", "representativeFaceId": "faceA1",
                      "faceCount": 4, "times": [12.0] }
                ]}
            }},
            "modelMismatch": true
        });
        let view = person_faces_view(
            &mismatch,
            "p000001",
            &json!([
                { "faceId": "faceA1", "videoHash": "hashA", "groupId": 2, "t": 12.0, "excluded": true }
            ]),
        );
        assert_eq!(view.len(), 1);
        assert!(view[0].excluded);
        assert!(!view[0].is_group_representative);
        assert!(!view[0].is_person_representative);
    }

    #[test]
    fn group_key_is_hash_sharp_group_id() {
        let group = GroupVm {
            video_hash: "hashA".to_string(),
            group_id: 2,
            person_id: "p000001".to_string(),
            representative_face_id: "faceA1".to_string(),
            face_count: 4,
            times: vec![3.0],
        };
        assert_eq!(group_key(&group), "hashA#2");
    }

    #[test]
    fn batch_mode_round_trips_ids_and_has_labels() {
        for mode in BatchMode::ALL {
            assert_eq!(BatchMode::from_id(mode.id()), mode);
            assert!(!mode.label().is_empty());
            assert!(!mode.help().is_empty());
        }
        // Unknown ids fall back to the first mode.
        assert_eq!(BatchMode::from_id(""), BatchMode::Learn);
        assert_eq!(BatchMode::from_id("future"), BatchMode::Learn);
    }

    #[test]
    fn match_threshold_reads_app_state_and_clamps() {
        assert_eq!(
            match_threshold_from_settings(&json!({})),
            vha_core::face_batch::DEFAULT_MATCH_THRESHOLD
        );
        assert_eq!(
            match_threshold_from_settings(&json!({ "appState": { "faceMatchThreshold": 0.7 } })),
            0.7
        );
        assert_eq!(
            match_threshold_from_settings(&json!({ "appState": { "faceMatchThreshold": 3.0 } })),
            1.0
        );
        assert_eq!(
            match_threshold_from_settings(&json!({ "appState": { "faceMatchThreshold": -1 } })),
            0.0
        );
        assert_eq!(
            match_threshold_from_settings(&json!({ "appState": { "faceMatchThreshold": "x" } })),
            vha_core::face_batch::DEFAULT_MATCH_THRESHOLD
        );
    }

    #[test]
    fn batch_note_describes_each_mode_and_errors() {
        assert_eq!(batch_note(&Value::Null), "");
        let learn = batch_note(&json!({ "mode": "learn", "learned": 5, "repaired": 2 }));
        assert!(learn.contains("5人"));
        assert!(learn.contains("2 人"));
        let assign = batch_note(
            &json!({ "mode": "assign", "assigned": 4, "persons": 2, "threshold": 0.55 }),
        );
        assert!(assign.contains("4 グループ"));
        assert!(assign.contains("0.55"));
        let cleanup =
            batch_note(&json!({ "mode": "cleanup", "deleted": 3, "targets": 5, "failed": 1 }));
        assert!(cleanup.contains("3 枚"));
        assert!(cleanup.contains("5 件"));
        let error = batch_note(&json!({ "mode": "assign", "error": "no embeddings" }));
        assert!(error.contains("no embeddings"));
        assert_eq!(batch_note(&json!({ "mode": "other" })), "");
    }

    #[test]
    fn looks_like_for_group_resolves_names_and_skips_junk() {
        let persons = persons_from_payload(&sample_payload());
        let payload = json!({
            "looksLike": {
                "hashB#1": [
                    { "personId": "p000004", "similarity": 0.72 },
                    { "personId": "p999999", "similarity": 0.55 },
                    { "personId": "", "similarity": 0.9 },
                    42,
                    { "similarity": 0.4 }
                ]
            }
        });
        let candidates = looks_like_for_group(&payload, "hashB#1", &persons);
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].person_id, "p000004");
        assert_eq!(candidates[0].display_name, "Bob");
        assert_eq!(candidates[0].similarity, 0.72);
        // Unknown person: the id is the fallback label.
        assert_eq!(candidates[1].display_name, "p999999");
        assert!(looks_like_for_group(&payload, "hashZ#0", &persons).is_empty());
        assert!(looks_like_for_group(&Value::Null, "hashB#1", &persons).is_empty());
    }
}
