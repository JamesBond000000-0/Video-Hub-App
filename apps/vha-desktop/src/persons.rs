//! Persons / face view-model helpers (Phase 3 Slice 2, Task 2):
//! pure conversions from the core slim face-index payload
//! (`{index:{persons[],videos{hash:{groups[]}}}, modelMismatch, stats}`)
//! into view models, orderings, labels, crop-kind selection, and
//! face-settings defaults; plus the Persons screen view (Task 4)
//! consuming them and the detected-faces viewer panel (Task 5).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use dioxus::prelude::*;
use serde_json::{json, Value};
use vha_core::state::VhaState;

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

fn str_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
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
    match result.get("mode").and_then(Value::as_str).unwrap_or_default() {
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
                        result.get("threshold").and_then(Value::as_f64).unwrap_or(0.0)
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
            similarity: entry.get("similarity").and_then(Value::as_f64).unwrap_or(0.0),
        });
    }
    out
}

/// `Arc<dyn EventSink>` prop wrapper: Dioxus component props must
/// implement `PartialEq` (memoization compare), which the trait
/// object does not. Equality is pointer identity — the same shared
/// instance across renders compares equal (mirrors
/// `settings::SharedState`).
#[derive(Clone)]
pub(crate) struct SharedSink(pub Arc<dyn vha_core::EventSink>);

impl PartialEq for SharedSink {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for SharedSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SharedSink")
    }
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
fn earliest_time_by_person(payload: &Value) -> HashMap<String, f64> {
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

/// Whether a click carries Ctrl or Meta (Angular merge-select):
/// Dioxus 0.7.10 desktop events serialize `ctrl_key`/`meta_key`
/// through `SerializedPointInteraction` and `ModifiersInteraction`
/// exposes them here (compile-probed; explicit merge checkboxes
/// also exist in merge mode as the fallback path).
fn ctrl_or_meta(event: &MouseEvent) -> bool {
    let modifiers = event.modifiers();
    modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META)
}

/// `face-rename-person(state, sink, [personId, name])` (handlers.rs).
fn rename_person(state: &Arc<VhaState>, sink: &Arc<dyn vha_core::EventSink>, id: &str, name: &str) {
    let _ = vha_core::handlers::face_rename_person(
        state,
        sink,
        vec![Value::String(id.to_string()), Value::String(name.to_string())],
    );
}

/// `face-set-person-hidden(state, sink, [personId, flag])`.
fn set_person_hidden(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    id: &str,
    hidden: bool,
) {
    let _ = vha_core::handlers::face_set_person_hidden(
        state,
        sink,
        vec![Value::String(id.to_string()), Value::Bool(hidden)],
    );
}

/// `face-merge-persons(state, sink, [ids])`.
fn merge_persons(state: &Arc<VhaState>, sink: &Arc<dyn vha_core::EventSink>, ids: &[String]) {
    let _ = vha_core::handlers::face_merge_persons(
        state,
        sink,
        vec![Value::Array(
            ids.iter().cloned().map(Value::String).collect(),
        )],
    );
}

/// `face-split-person(state, sink, [personId, groupKeys])`.
fn split_person(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    id: &str,
    group_keys: &[String],
) {
    let _ = vha_core::handlers::face_split_person(
        state,
        sink,
        vec![
            Value::String(id.to_string()),
            Value::Array(group_keys.iter().cloned().map(Value::String).collect()),
        ],
    );
}

/// `face-move-groups(state, sink, [groupKeys, targetId|null])`:
/// `None` target is the unassigned move (null arg).
fn move_groups(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    group_keys: &[String],
    target: Option<&str>,
) {
    let _ = vha_core::handlers::face_move_groups(
        state,
        sink,
        vec![
            Value::Array(group_keys.iter().cloned().map(Value::String).collect()),
            target.map(|t| Value::String(t.to_string())).unwrap_or(Value::Null),
        ],
    );
}

/// `face-set-person-representative(state, sink, [personId, faceId])`.
fn set_person_representative(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    id: &str,
    face_id: &str,
) {
    let _ = vha_core::handlers::face_set_person_representative(
        state,
        sink,
        vec![
            Value::String(id.to_string()),
            Value::String(face_id.to_string()),
        ],
    );
}

/// `face-set-face-excluded(state, sink, [faceId, excluded])`:
/// mark a face as a false detection (`true`) or restore it
/// (`false`); the core worker refreshes both the index and the
/// person-faces list afterwards.
fn set_face_excluded(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    face_id: &str,
    excluded: bool,
) {
    let _ = vha_core::handlers::face_set_face_excluded(
        state,
        sink,
        vec![
            Value::String(face_id.to_string()),
            Value::Bool(excluded),
        ],
    );
}

/// `face-batch-learn(state, sink)`: prepare matching references.
fn batch_learn(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
) -> Result<(), String> {
    vha_core::handlers::face_batch_learn(state, sink)
}

/// `face-batch-assign(state, sink, [threshold])`: auto-assign matched
/// unassigned groups.
fn batch_assign(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    threshold: f64,
) -> Result<(), String> {
    vha_core::handlers::face_batch_assign(state, sink, vec![json!(threshold)])
}

/// `face-batch-delete-unfaced-thumbnails(state, sink)`: sweep hub
/// thumbnails of videos without faces.
fn batch_delete_unfaced_thumbnails(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
) -> Result<(), String> {
    vha_core::handlers::face_batch_delete_unfaced_thumbnails(state, sink)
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

/// `face-get-person-faces(state, sink, [personId])` for the
/// detected-faces viewer; the reply lands on
/// `face-person-faces-returning` in app.rs.
fn request_person_faces(state: &Arc<VhaState>, sink: &Arc<dyn vha_core::EventSink>, id: &str) {
    let _ = vha_core::handlers::face_get_person_faces(
        state,
        sink,
        vec![Value::String(id.to_string())],
    );
}

/// Scan-family calls all pass `hub_object["images"]` verbatim
/// (spec amendment; the caller supplies that cloned value).
fn scan_now(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    images: &Value,
) -> Result<(), String> {
    vha_core::handlers::face_scan_request(state, sink, vec![images.clone()])
}

/// Note under the Scan now button while a scan runs. Cleared when the
/// next `face-index-returning` bumps `face_index_version`.
const SCAN_PENDING_KEY: &str = "persons.scanPending";

/// Note when the completion signal never arrives (worker died, index
/// request failed): the pending state is released after this timeout.
const SCAN_TIMEOUT_KEY: &str = "persons.scanTimeout";
const SCAN_TIMEOUT_SECS: u64 = 600;

/// Batch counterpart of the scan timeout note.
const BATCH_TIMEOUT_KEY: &str = "persons.batchTimeout";

/// Failsafe for background passes: if no completion event arrives,
/// release the pending state after the timeout with an explanatory note.
fn release_pending_after_timeout(
    mut pending: Signal<bool>,
    mut note: Signal<String>,
    timeout_note: String,
) {
    spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(SCAN_TIMEOUT_SECS)).await;
        if *pending.read() {
            pending.set(false);
            note.set(timeout_note);
        }
    });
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

fn recluster(state: &Arc<VhaState>, sink: &Arc<dyn vha_core::EventSink>, images: &Value) {
    let _ = vha_core::handlers::face_recluster(state, sink, vec![images.clone()]);
}

fn recalculate_attributes(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    images: &Value,
) {
    let _ = vha_core::handlers::face_attributes_request(state, sink, vec![images.clone()]);
}

/// Time-chip playback: find the element by hash in the hub images,
/// resolve its full path, and launch through the existing core open
/// paths carrying the seek args — `open_media_at_timestamp(sink,
/// [player, fullPath, argsString])` for a preferred player (core
/// re-splits the string quote-aware), else `open_media_file(sink,
/// [fullPath])` (the OS default, no seek possible). This is
/// navigation, not a Play: `timesPlayed` is deliberately NOT
/// incremented and the hub object is not saved.
fn play_group_at(
    hub_object: &Value,
    video_hash: &str,
    t_secs: f64,
    preferred_player: &str,
    player_args_template: &str,
    sink: &Arc<dyn vha_core::EventSink>,
    settings: &Value,
) {
    let items = crate::home::map_images(hub_object);
    let Some(item) = items.iter().find(|item| item.hash == video_hash) else {
        return;
    };
    let Some(full_path) = crate::home::full_path_for(hub_object, item) else {
        return;
    };
    let full_path = crate::path_resolve::resolve_playback_path(
        settings,
        &full_path.to_string_lossy(),
    );
    if preferred_player.is_empty() {
        let _ = vha_core::handlers::open_media_file(sink, vec![Value::String(full_path)]);
    } else {
        let args = join_player_args(&seek_args_for_player(
            preferred_player,
            player_args_template,
            t_secs,
        ));
        let _ = vha_core::handlers::open_media_at_timestamp(
            sink,
            vec![
                Value::String(preferred_player.to_string()),
                Value::String(full_path),
                Value::String(args),
            ],
        );
    }
}

/// Persons screen (Phase 3 Slice 2, Task 4): person cards with
/// inline rename / hide, per-person groups panel (time-chip seek
/// playback, representative pinning, split/move with two-click
/// arms), unassigned panel, and merge mode. Task 5 adds the
/// detected-faces viewer panel (below the cards): the per-card
/// button sets `face_faces_person`, clears the cached faces and
/// the viewer selection, and requests the faces; the panel grids
/// the aligned crops with badges/rings recomputed from the current
/// slim index on every render (an index receipt never clears the
/// faces cache — spec amendment). Plain click selects a face and
/// pins it as the person's representative when non-excluded;
/// Ctrl/Meta+click toggles multi-selection for the toolbar
/// actions (Mark false detection / Restore / Use as thumbnail).
/// Closing the panel or switching hub/person clears the local
/// viewer selection (hub switch also unmounts this view).
///
/// Two-click arms (merge / group split-move) reset on selection
/// change (every toggle handler clears the arm), on panel close,
/// on screen leave (this component unmounts, dropping its local
/// Signals), and on any new `face_index` payload (the
/// `face_index_version` effect below, bumped by app.rs in the
/// `face-index-returning` arm — merge selection resets there too).
///
/// Model mismatch is read from the RAW payload
/// (`face_index["modelMismatch"] == true`), never inferred from the
/// (mismatch-zeroed) helpers: while mismatched, the scan-family
/// header/empty-state buttons are disabled with an explanatory
/// note, because a core scan on mismatch would reset face data
/// (the UI gate is the protection); likewise the viewer's
/// pin/exclude/restore actions are disabled (core writers no-op
/// on mismatch internally, so selection still works).
#[component]
pub fn PersonsView(
    face_index: Signal<Value>,
    face_person_filter: Signal<String>,
    /// App-owned detected-faces target person id (Task 5 viewer).
    face_faces_person: Signal<String>,
    /// App-owned detected-faces cache (`faces[]` of the last
    /// `face-person-faces-returning`); NOT cleared on index
    /// receipt (spec amendment) — only on viewer (re)open.
    face_faces: Signal<Value>,
    /// Last `face-batch-result` summary (learn / assign / cleanup).
    face_batch_result: Signal<Value>,
    /// Bumped by app.rs on every `face-index-returning` (and hub
    /// open); drives the arm/selection resets above.
    face_index_version: Signal<u64>,
    hub_object: Option<Value>,
    settings: Value,
    state: crate::settings::SharedState,
    sink: SharedSink,
    on_navigate_home: EventHandler<()>,
    on_apply_filter: EventHandler<String>,
    /// Persist the batch matching confidence (appState
    /// `faceMatchThreshold`).
    on_face_match_threshold: EventHandler<f64>,
    /// Open the hub file picker (the same handler as the header's
    /// 「ハブを開く」 button); used by the no-hub empty state.
    on_open_hub: EventHandler<()>,
) -> Element {
    let mut face_faces_person = face_faces_person;
    let mut face_faces = face_faces;
    let mut visible_count = use_signal(|| 200usize);
    let mut editing_person_id = use_signal(String::new);
    let mut editing_name = use_signal(String::new);
    let mut merge_mode = use_signal(|| false);
    let mut merge_selection = use_signal(Vec::<String>::new);
    let mut merge_armed = use_signal(|| false);
    let mut expanded_person_id = use_signal(String::new);
    let mut group_selection = use_signal(Vec::<String>::new);
    let mut move_target = use_signal(String::new);
    let mut group_armed = use_signal(|| false);
    let mut expanded_group_limit = use_signal(|| 100usize);
    let mut unassigned_move_target = use_signal(String::new);
    let mut unassigned_group_limit = use_signal(|| 100usize);
    // Viewer multi-selection (face ids). Local state: resets when
    // the panel closes, when another person's viewer opens, and
    // on unmount (hub switch / screen leave).
    let mut viewer_selection = use_signal(Vec::<String>::new);
    let last_seen_version = use_signal(|| *face_index_version.read());
    // Batch panel: selected mode, the two-click confirm for the
    // destructive cleanup, the pending flag (released by the next
    // face-batch-result or the timeout), and its note.
    let mut batch_mode = use_signal(|| BatchMode::Learn);
    let mut batch_armed = use_signal(|| false);
    let mut batch_pending = use_signal(|| false);
    let mut batch_note_text = use_signal(String::new);
    let last_batch_result = use_signal(|| face_batch_result.read().clone());

    // Payload-change reset: a new face_index bumps the version in
    // app.rs; clear both arms and the merge selection so a stale
    // arm can never execute against a different selection.
    // Scan feedback (persons Scan now): pending while the background
    // pass runs, cleared by the next face_index version bump, which
    // also carries the settled note when nothing was found.
    let mut scan_pending = use_signal(|| false);
    let mut scan_note = use_signal(String::new);
    let mut last_for_effect = last_seen_version;
    let mut merge_selection_for_effect = merge_selection;
    let mut merge_armed_for_effect = merge_armed;
    let mut group_armed_for_effect = group_armed;
    let mut scan_pending_for_effect = scan_pending;
    let mut scan_note_for_effect = scan_note;
    let face_index_for_effect = face_index;
    use_effect(move || {
        let version = *face_index_version.read();
        if version != *last_for_effect.read() {
            last_for_effect.set(version);
            merge_selection_for_effect.set(Vec::new());
            merge_armed_for_effect.set(false);
            group_armed_for_effect.set(false);
            if *scan_pending_for_effect.read() {
                scan_pending_for_effect.set(false);
                let persons = persons_from_payload(&face_index_for_effect.read()).len();
                scan_note_for_effect
                    .set(scan_settled_note(persons).unwrap_or_default());
            }
        }
    });
    // Batch result change: release the pending state, disarm the
    // cleanup confirm, and show the summary note.
    let mut last_batch_for_effect = last_batch_result;
    let mut batch_pending_for_effect = batch_pending;
    let mut batch_armed_for_effect = batch_armed;
    let mut batch_note_for_effect = batch_note_text;
    use_effect(move || {
        let result = face_batch_result.read().clone();
        if result != *last_batch_for_effect.read() {
            last_batch_for_effect.set(result.clone());
            batch_pending_for_effect.set(false);
            batch_armed_for_effect.set(false);
            let note = batch_note(&result);
            if !note.is_empty() {
                batch_note_for_effect.set(note);
            }
        }
    });

    let payload = face_index.read().clone();
    // RAW mismatch flag (binding carry-forward): the helpers below
    // read a mismatch payload as empty, so this must come straight
    // from the payload, never from their emptiness.
    let mismatch = payload.get("modelMismatch").and_then(Value::as_bool) == Some(true);
    let persons_all = persons_from_payload(&payload);
    let ordered_ids = screen_person_ids(&persons_all);
    let ordered_persons: Vec<PersonVm> = ordered_ids
        .iter()
        .filter_map(|id| persons_all.iter().find(|p| &p.person_id == id).cloned())
        .collect();
    let total_persons = ordered_persons.len();
    let display_crops = display_crop_face_ids(&payload);
    let earliest = earliest_time_by_person(&payload);
    let filter_now = face_person_filter.read().clone();
    let faces_person_now = face_faces_person.read().clone();

    let hub_present = hub_object.is_some();
    // Scan-family arg: hub images verbatim ([] when no hub).
    let images_verbatim: Value = hub_object
        .as_ref()
        .and_then(|hub| hub.get("images"))
        .cloned()
        .unwrap_or_else(|| json!([]));
    let face_settings = with_face_defaults(
        hub_object
            .as_ref()
            .and_then(|hub| hub.get("faceSettings"))
            .unwrap_or(&Value::Null),
    );
    let attributes_enabled = face_settings
        .get("attributesEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // Same settings pointers app.rs uses for the preferred player.
    let preferred_player = settings
        .pointer("/appState/preferredVideoPlayer")
        .or_else(|| settings.get("preferredVideoPlayer"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let player_args_template = settings
        .pointer("/appState/videoPlayerArgs")
        .or_else(|| settings.get("videoPlayerArgs"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    // Scan/Recluster (and attributes recalculation) are gated on
    // mismatch in addition to the Angular rules; with no hub open
    // there is nothing to scan either.
    let scan_family_disabled = mismatch || !hub_present;

    let merge_mode_now = *merge_mode.read();
    let merge_armed_now = *merge_armed.read();
    let merge_selection_now = merge_selection.read().clone();
    let group_selection_now = group_selection.read().clone();
    let move_target_now = move_target.read().clone();
    let group_armed_now = *group_armed.read();
    let unassigned_target_now = unassigned_move_target.read().clone();
    let editing_now = editing_person_id.read().clone();
    let editing_name_now = editing_name.read().clone();
    let visible_now = *visible_count.read();
    let expanded_limit_now = *expanded_group_limit.read();
    let unassigned_limit_now = *unassigned_group_limit.read();
    let batch_mode_now = *batch_mode.read();
    let batch_armed_now = *batch_armed.read();
    let batch_pending_now = *batch_pending.read();
    let batch_note_now = batch_note_text.read().clone();
    let match_threshold = match_threshold_from_settings(&settings);

    let visible_persons: Vec<PersonVm> =
        ordered_persons.iter().take(visible_now).cloned().collect();
    let expanded_id_now = expanded_person_id.read().clone();
    let expanded_person: Option<PersonVm> = if expanded_id_now.is_empty() {
        None
    } else {
        ordered_persons
            .iter()
            .find(|p| p.person_id == expanded_id_now)
            .cloned()
    };
    let expanded_groups: Vec<GroupVm> = match &expanded_person {
        Some(person) => groups_for_person(&payload, &person.person_id),
        None => Vec::new(),
    };
    let expanded_groups_total = expanded_groups.len();
    let visible_expanded_groups: Vec<GroupVm> = expanded_groups
        .iter()
        .take(expanded_limit_now)
        .cloned()
        .collect();
    let can_split_selected =
        !group_selection_now.is_empty() && group_selection_now.len() < expanded_groups_total;
    let group_action_possible = !group_selection_now.is_empty()
        && !move_target_now.is_empty()
        && (move_target_now != "__new__" || can_split_selected);
    let unassigned = unassigned_groups(&payload);
    let unassigned_total = unassigned.len();
    let visible_unassigned: Vec<GroupVm> =
        unassigned.iter().take(unassigned_limit_now).cloned().collect();
    let faces_person_name = persons_all
        .iter()
        .find(|p| p.person_id == faces_person_now)
        .map(|p| p.display_name.clone())
        .unwrap_or_else(|| faces_person_now.clone());
    // Detected-faces viewer derivation: the faces list comes from
    // the App-owned cache (survives index receipts untouched),
    // while ★/ring flags are recomputed from the CURRENT slim
    // index payload on every render (spec amendment).
    let faces_now = face_faces.read().clone();
    let viewer_faces: Vec<PersonFaceVm> = if faces_person_now.is_empty() {
        Vec::new()
    } else {
        person_faces_view(&payload, &faces_person_now, &faces_now)
    };
    let viewer_selection_now = viewer_selection.read().clone();
    let selected_viewer_faces: Vec<PersonFaceVm> = viewer_faces
        .iter()
        .filter(|face| viewer_selection_now.contains(&face.face_id))
        .cloned()
        .collect();
    let excludable_count = selected_viewer_faces
        .iter()
        .filter(|face| !face.excluded)
        .count();
    let restorable_count = selected_viewer_faces
        .iter()
        .filter(|face| face.excluded)
        .count();
    // "Use as thumbnail" eligibility (Angular menu rule): exactly
    // one selected face and it is not excluded.
    let thumbnail_face_id: Option<String> =
        if selected_viewer_faces.len() == 1 && !selected_viewer_faces[0].excluded {
            Some(selected_viewer_faces[0].face_id.clone())
        } else {
            None
        };

    let state_arc = state.0.clone();
    let sink_arc = sink.0.clone();

    rsx! {
        div {
            style: "width: 100%; flex: 1; min-height: 0; overflow-y: auto; text-align: left; box-sizing: border-box;",
            onkeydown: move |e: KeyboardEvent| {
                if e.key() == Key::Escape && editing_person_id.read().is_empty() {
                    on_navigate_home.call(());
                }
            },
            onscroll: move |e: ScrollEvent| {
                let remaining = e.scroll_height() as f64 - e.scroll_top() - e.client_height() as f64;
                if remaining < 600.0 && visible_count.read().clone() < total_persons {
                    let mut count = visible_count.write();
                    *count += 200;
                }
            },
            div { style: "display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin-bottom: 8px;",
                span { class: "title-lg", {t("persons.title")} }
                button {
                    class: "btn",
                    onclick: move |_| on_navigate_home.call(()),
                    {t("persons.backHome")}
                }
                button {
                    class: "btn",
                    disabled: scan_family_disabled,
                    onclick: {
                        let s = state_arc.clone();
                        let k = sink_arc.clone();
                        let images = images_verbatim.clone();
                        move |_| recluster(&s, &k, &images)
                    },
                    {t("persons.recluster")}
                }
                if attributes_enabled {
                    button {
                        class: "btn",
                        disabled: scan_family_disabled,
                        onclick: {
                            let s = state_arc.clone();
                            let k = sink_arc.clone();
                            let images = images_verbatim.clone();
                            move |_| recalculate_attributes(&s, &k, &images)
                        },
                        {t("persons.recalculateAttributes")}
                    }
                }
                if total_persons > 1 {
                    button {
                        class: if merge_mode_now { "btn btn-primary" } else { "btn" },
                        onclick: move |_| {
                            merge_mode.set(!merge_mode_now);
                            merge_selection.set(Vec::new());
                            merge_armed.set(false);
                        },
                        {t("persons.mergeMode")}
                    }
                }
            }
            if mismatch {
                p { class: "meta text-danger",
                    {t("persons.modelMismatch")}
                }
            }
            if hub_present {
                div { class: "panel",
                    div { class: "panel-title", {t("persons.batch.title")} }
                    div { style: "display: flex; align-items: center; gap: 8px; flex-wrap: wrap;",
                        select {
                            class: "field",
                            style: "width: auto;",
                            "aria-label": t("persons.batch.modeAria"),
                            onchange: move |e: FormEvent| {
                                batch_mode.set(BatchMode::from_id(&e.value()));
                                batch_armed.set(false);
                            },
                            for mode in BatchMode::ALL {
                                option {
                                    value: "{mode.id()}",
                                    selected: batch_mode_now == mode,
                                    "{mode.label()}"
                                }
                            }
                        }
                        if batch_mode_now == BatchMode::Assign {
                            label { style: "display: flex; align-items: center; gap: 4px;",
                                {t("persons.batch.threshold")}
                                input {
                                    r#type: "number",
                                    min: "0",
                                    max: "1",
                                    step: "0.05",
                                    class: "field",
                                    style: "width: 90px;",
                                    value: "{match_threshold:.2}",
                                    onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                                    onchange: move |e: FormEvent| {
                                        if let Ok(value) = e.value().parse::<f64>() {
                                            on_face_match_threshold.call(
                                                vha_core::face_batch::normalize_match_threshold(value),
                                            );
                                        }
                                    },
                                }
                            }
                        }
                        button {
                            class: if batch_armed_now { "btn btn-danger is-armed" } else { "btn" },
                            // Learn/assign write the face index, which a
                            // mismatched index refuses; the cleanup only
                            // reads it.
                            disabled: batch_pending_now
                                || (mismatch && batch_mode_now != BatchMode::Cleanup),
                            onclick: {
                                let s = state_arc.clone();
                                let k = sink_arc.clone();
                                move |_| {
                                    if batch_pending_now {
                                        return;
                                    }
                                    // Destructive cleanup needs the
                                    // second click (the app's confirm
                                    // pattern; no modal infra).
                                    if batch_mode_now == BatchMode::Cleanup && !batch_armed_now {
                                        batch_armed.set(true);
                                        return;
                                    }
                                    batch_armed.set(false);
                                    batch_pending.set(true);
                                    batch_note_text.set(String::new());
                                    let result = match batch_mode_now {
                                        BatchMode::Learn => batch_learn(&s, &k),
                                        BatchMode::Assign => batch_assign(&s, &k, match_threshold),
                                        BatchMode::Cleanup => batch_delete_unfaced_thumbnails(&s, &k),
                                    };
                                    match result {
                                        Ok(()) => release_pending_after_timeout(
                                            batch_pending,
                                            batch_note_text,
                                            t(BATCH_TIMEOUT_KEY),
                                        ),
                                        Err(error) => {
                                            batch_pending.set(false);
                                            batch_note_text.set(t_args(
                                                "persons.batch.startFailed",
                                                &[("error", &error)],
                                            ));
                                        }
                                    }
                                }
                            },
                            {if batch_pending_now {
                                t("persons.batch.running")
                            } else if batch_mode_now == BatchMode::Cleanup {
                                if batch_armed_now { t("persons.batch.confirmDelete") } else { t("persons.batch.delete") }
                            } else {
                                t("persons.batch.run")
                            }}
                        }
                    }
                    p { class: "meta", "{batch_mode_now.help()}" }
                    if !batch_note_now.is_empty() {
                        p { class: "meta", "{batch_note_now}" }
                    }
                }
            }
            if merge_mode_now {
                div { class: "merge-bar",
                    span { {t("persons.mergeHint")} }
                    button {
                        class: if merge_armed_now { "btn btn-danger is-armed" } else { "btn" },
                        disabled: merge_selection_now.len() < 2,
                        onclick: {
                            let s = state_arc.clone();
                            let k = sink_arc.clone();
                            let ids = merge_selection_now.clone();
                            move |_| {
                                if !merge_armed_now {
                                    merge_armed.set(true);
                                    return;
                                }
                                merge_persons(&s, &k, &ids);
                                merge_mode.set(false);
                                merge_selection.set(Vec::new());
                                merge_armed.set(false);
                            }
                        },
                        {if merge_armed_now { t("persons.mergeConfirm") } else { t("persons.merge") }}
                        " ({merge_selection_now.len()})"
                    }
                    button {
                        class: "btn",
                        onclick: move |_| {
                            merge_mode.set(false);
                            merge_selection.set(Vec::new());
                            merge_armed.set(false);
                        },
                        {t("common.cancel")}
                    }
                }
            }
            if ordered_persons.is_empty() {
                div { class: "panel", style: "padding: var(--sp-7); text-align: center;",
                    if !hub_present {
                        div { class: "toolbar-row",
                            p { {t("persons.noHub")} }
                            button {
                                class: "btn",
                                onclick: move |_| on_open_hub.call(()),
                                {t("header.openHub")}
                            }
                        }
                    } else if mismatch {
                        p { {t("persons.emptyMismatch")} }
                    } else {
                        p { {t("persons.empty")} }
                    }
                    button {
                        class: "btn",
                        disabled: scan_family_disabled || *scan_pending.read(),
                        onclick: {
                            let s = state_arc.clone();
                            let k = sink_arc.clone();
                            let images = images_verbatim.clone();
                            move |_| {
                                scan_pending.set(true);
                                scan_note.set(t(SCAN_PENDING_KEY));
                                match scan_now(&s, &k, &images) {
                                    Ok(()) => {
                                        // Failsafe: no completion signal
                                        // (worker died, index request
                                        // failed) means the pending
                                        // state would never clear.
                                        release_pending_after_timeout(
                                            scan_pending,
                                            scan_note,
                                            t(SCAN_TIMEOUT_KEY),
                                        );
                                    }
                                    Err(error) => {
                                        scan_pending.set(false);
                                        scan_note.set(scan_start_error_note(&error));
                                    }
                                }
                            }
                        },
                        {if *scan_pending.read() { t("persons.scanPending") } else { t("persons.scanNow") }}
                    }
                    if !scan_note.read().is_empty() {
                        p { class: "meta", "{scan_note}" }
                    }
                    if mismatch {
                        p { class: "meta text-danger",
                            {t("persons.scanBlockedMismatch")}
                        }
                    }
                }
            } else {
                div { style: "display: grid; grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); gap: 12px;",
                    for person in visible_persons {
                        {
                            let pid_for_card = person.person_id.clone();
                            let pid_for_checkbox = person.person_id.clone();
                            let pid_for_name = person.person_id.clone();
                            let pid_for_rename_input = person.person_id.clone();
                            let pid_for_rename_blur = person.person_id.clone();
                            let pid_for_hide = person.person_id.clone();
                            let pid_for_groups = person.person_id.clone();
                            let pid_for_faces = person.person_id.clone();
                            // Per-iteration clones: handlers inside
                            // this loop closure must clone from these
                            // locals, never capture the outer Arcs.
                            let state_card = state_arc.clone();
                            let sink_card = sink_arc.clone();
                            let person_name = person.name.clone();
                            let person_name_for_blur = person.name.clone();
                            let display_name = person.display_name.clone();
                            let is_editing = editing_now == person.person_id;
                            let is_expanded = expanded_id_now == person.person_id;
                            let is_merge_selected = merge_selection_now.contains(&person.person_id);
                            let is_filter_active = filter_now == person.person_id;
                            let thumb_url = if person.representative_face_id.is_empty() {
                                None
                            } else {
                                Some(crate::protocol::face_crop_url(
                                    &person.representative_face_id,
                                    crop_kind_for(&person.representative_face_id, &display_crops),
                                ))
                            };
                            let mut card_classes = String::from("person-card");
                            if is_merge_selected || is_filter_active {
                                card_classes.push_str(" is-selected");
                            }
                            if person.hidden {
                                card_classes.push_str(" is-hidden");
                            }
                            let earliest_label = earliest
                                .get(&person.person_id)
                                .map(|secs| t_args("persons.firstSeen", &[("time", &format_time(*secs))]));
                            let videos_count = person.video_hashes.len();
                            let faces_count = person.face_count;
                            let counts_label = t_args(
                                "persons.cardCounts",
                                &[
                                    ("videos", &videos_count.to_string()),
                                    ("faces", &faces_count.to_string()),
                                ],
                            );
                            let attributes_text = person.attributes_label.clone();
                            let hidden_now = person.hidden;
                            // Keyboard path (WCAG 2.1.1): the "filter gallery"
                            // button below applies the same filter as a card
                            // click. The card div keeps its click for pointer
                            // users but carries no button role, so the rename
                            // input and the action buttons inside it stay their
                            // own controls (WCAG 4.1.2).
                            let gallery_pid = person.person_id.clone();
                            rsx! {
                                div {
                                    key: "{person.person_id}",
                                    title: t("persons.cardTitle"),
                                    class: "{card_classes}",
                                    onclick: move |e: MouseEvent| {
                                        if ctrl_or_meta(&e) {
                                            merge_mode.set(true);
                                            let mut selection = merge_selection.write();
                                            if let Some(pos) = selection.iter().position(|id| *id == pid_for_card) {
                                                selection.remove(pos);
                                            } else {
                                                selection.push(pid_for_card.clone());
                                            }
                                            merge_armed.set(false);
                                        } else {
                                            on_apply_filter.call(pid_for_card.clone());
                                        }
                                    },
                                    if merge_mode_now {
                                        label { style: "display: block; margin-bottom: 4px;",
                                            input {
                                                r#type: "checkbox",
                                                checked: is_merge_selected,
                                                onclick: move |e: MouseEvent| {
                                                    e.stop_propagation();
                                                    let mut selection = merge_selection.write();
                                                    if let Some(pos) = selection.iter().position(|id| *id == pid_for_checkbox) {
                                                        selection.remove(pos);
                                                    } else {
                                                        selection.push(pid_for_checkbox.clone());
                                                    }
                                                    merge_armed.set(false);
                                                },
                                            }
                                            " "
                                            {t("persons.selectForMerge")}
                                        }
                                    }
                                    // The image is content; the card's filter action is
                                    // the explicit button in the action row below
                                    // (WCAG 2.1.1 without a duplicate control).
                                    match thumb_url {
                                        Some(url) => rsx! {
                                            img {
                                                src: "{url}",
                                                class: "thumb-lg",
                                            }
                                        },
                                        None => rsx! {
                                            div { class: "thumb-lg" }
                                        },
                                    }
                                    if is_editing {
                                        input {
                                            r#type: "text",
                                            value: "{editing_name_now}",
                                            placeholder: "{display_name}",
                                            class: "field",
                                            style: "margin-top: 6px;",
                                            onclick: move |e: MouseEvent| e.stop_propagation(),
                                            oninput: move |e: FormEvent| editing_name.set(e.value()),
                                            onkeydown: {
                                                let s = state_card.clone();
                                                let k = sink_card.clone();
                                                move |e: KeyboardEvent| {
                                                    // Typing must not reach the root shortcut
                                                    // dispatcher (plain digit/letter chords).
                                                    e.stop_propagation();
                                                    match e.key() {
                                                        Key::Enter => {
                                                            e.stop_propagation();
                                                            if *editing_person_id.read() == pid_for_rename_input {
                                                                editing_person_id.set(String::new());
                                                                let typed = editing_name.read().clone();
                                                                let trimmed = typed.trim();
                                                                if !trimmed.is_empty() && trimmed != person_name {
                                                                    rename_person(&s, &k, &pid_for_rename_input, trimmed);
                                                                }
                                                                editing_name.set(String::new());
                                                            }
                                                        }
                                                        Key::Escape => {
                                                            e.stop_propagation();
                                                            editing_person_id.set(String::new());
                                                            editing_name.set(String::new());
                                                        }
                                                        _ => {}
                                                    }
                                                }
                                            },
                                            onblur: {
                                                let s = state_card.clone();
                                                let k = sink_card.clone();
                                                move |_| {
                                                    if *editing_person_id.read() == pid_for_rename_blur {
                                                        editing_person_id.set(String::new());
                                                        let typed = editing_name.read().clone();
                                                        let trimmed = typed.trim().to_string();
                                                        if !trimmed.is_empty() && trimmed != person_name_for_blur {
                                                            rename_person(&s, &k, &pid_for_rename_blur, &trimmed);
                                                        }
                                                        editing_name.set(String::new());
                                                    }
                                                }
                                            },
                                        }
                                    } else {
                                        div {
                                            style: "font-weight: bold; margin-top: 6px; word-break: break-all;",
                                            title: t("persons.renameTitle"),
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                editing_person_id.set(pid_for_name.clone());
                                                editing_name.set(String::new());
                                            },
                                            "{display_name}"
                                        }
                                    }
                                    div { class: "meta", style: "margin-top: 2px;",
                                        "{counts_label}"
                                    }
                                    if let Some(label) = earliest_label.as_ref() {
                                        div { class: "meta",
                                            "{label}"
                                        }
                                    }
                                    if let Some(label) = attributes_text.as_ref() {
                                        div { class: "meta", "{label}" }
                                    }
                                    div { style: "display: flex; gap: 6px; flex-wrap: wrap; margin-top: 6px;",
                                        // Keyboard path for "filter the gallery by this
                                        // person" (WCAG 2.1.1): the card's own click
                                        // stays pointer-only because the card also
                                        // holds the rename input and these buttons,
                                        // and a button role would flatten them
                                        // (WCAG 4.1.2).
                                        button {
                                            class: "btn",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                on_apply_filter.call(gallery_pid.clone());
                                            },
                                            {t("persons.filterGallery")}
                                        }
                                        button {
                                            class: "btn",
                                            onclick: {
                                                let s = state_card.clone();
                                                let k = sink_card.clone();
                                                let pid_hide = pid_for_hide.clone();
                                                move |e: MouseEvent| {
                                                    e.stop_propagation();
                                                    set_person_hidden(&s, &k, &pid_hide, !hidden_now);
                                                }
                                            },
                                            {if hidden_now { t("persons.unhide") } else { t("persons.hide") }}
                                        }
                                        button {
                                            class: "btn",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                if expanded_person_id.read().clone() == pid_for_groups {
                                                    expanded_person_id.set(String::new());
                                                } else {
                                                    expanded_person_id.set(pid_for_groups.clone());
                                                }
                                                // Panel open/close resets the group action.
                                                group_selection.set(Vec::new());
                                                move_target.set(String::new());
                                                group_armed.set(false);
                                                expanded_group_limit.set(100);
                                            },
                                            {if is_expanded { t("persons.closeGroups") } else { t("persons.groups") }}
                                        }
                                        button {
                                            class: "btn",
                                            onclick: {
                                                let s = state_card.clone();
                                                let k = sink_card.clone();
                                                let pid_faces = pid_for_faces.clone();
                                                move |e: MouseEvent| {
                                                    e.stop_propagation();
                                                    // (Re)opening the viewer for a person:
                                                    // drop the previous person's cached
                                                    // faces and any viewer selection, then
                                                    // request this person's faces. (Index
                                                    // receipts never clear the cache —
                                                    // only this explicit reopen does.)
                                                    face_faces_person.set(pid_faces.clone());
                                                    face_faces.set(Value::Null);
                                                    viewer_selection.set(Vec::new());
                                                    request_person_faces(&s, &k, &pid_faces);
                                                }
                                            },
                                            {t("persons.detectedFaces")}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if visible_now < total_persons {
                    p { class: "meta", style: "text-align: center;", "…" }
                }
                if let Some(expanded) = expanded_person.as_ref() {
                    {
                        let expanded_id = expanded.person_id.clone();
                        let expanded_label = expanded.display_name.clone();
                        let expanded_rep = expanded.representative_face_id.clone();
                        let state_panel = state_arc.clone();
                        let sink_panel = sink_arc.clone();
                        rsx! {
                            div { class: "panel",
                                div { class: "panel-title",
                                    {t_args("persons.groupsTitle", &[("name", &expanded_label)])}
                                }
                                for group in visible_expanded_groups {
                                    {
                                        let key = group_key(&group);
                                        let key_for_check = key.clone();
                                        let checked = group_selection_now.contains(&key);
                                        let is_rep = !group.representative_face_id.is_empty()
                                            && group.representative_face_id == expanded_rep;
                                        let thumb_url = if group.representative_face_id.is_empty() {
                                            None
                                        } else {
                                            Some(crate::protocol::face_crop_url(
                                                &group.representative_face_id,
                                                crop_kind_for(&group.representative_face_id, &display_crops),
                                            ))
                                        };
                                        let hash8: String = group.video_hash.chars().take(8).collect();
                                        let first_time = group.times.first().copied().map(format_time);
                                        let chips: Vec<f64> = group.times.iter().take(20).copied().collect();
                                        let overflow = group.times.len().saturating_sub(20);
                                        let group_hash = group.video_hash.clone();
                                        let group_rep = group.representative_face_id.clone();
                                        let faces_n = group.face_count;
                                        let group_row_label = t_args(
                                            "persons.groupRow",
                                            &[("hash", &hash8), ("faces", &faces_n.to_string())],
                                        );
                                        rsx! {
                                            div {
                                                key: "{key}",
                                                class: "group-row",
                                                input {
                                                    r#type: "checkbox",
                                                    checked: checked,
                                                    onclick: move |_| {
                                                        let mut selection = group_selection.write();
                                                        if let Some(pos) = selection.iter().position(|k| *k == key_for_check) {
                                                            selection.remove(pos);
                                                        } else {
                                                            selection.push(key_for_check.clone());
                                                        }
                                                        group_armed.set(false);
                                                    },
                                                }
                                                match thumb_url {
                                                    Some(url) => rsx! {
                                                        img { src: "{url}", class: "thumb-sm" }
                                                    },
                                                    None => rsx! {
                                                        span { class: "thumb-sm" }
                                                    },
                                                }
                                                span {
                                                    "{group_row_label}"
                                                    if let Some(t) = first_time.as_ref() {
                                                        ", {t}"
                                                    }
                                                }
                                                span { class: "tray",
                                                    for chip_time in chips {
                                                        {
                                                            let chip_t = chip_time;
                                                            let chip_hash = group_hash.clone();
                                                            let chip_hub = hub_object.clone();
                                                            let chip_pref = preferred_player.clone();
                                                            let chip_template = player_args_template.clone();
                                                            let chip_sink = sink_arc.clone();
                                                            let chip_settings = settings.clone();
                                                            rsx! {
                                                                button {
                                                                    class: "btn",
                                                                    title: t("persons.playFromHere"),
                                                                    onclick: move |_| {
                                                                        if let Some(hub) = chip_hub.as_ref() {
                                                                            play_group_at(hub, &chip_hash, chip_t, &chip_pref, &chip_template, &chip_sink, &chip_settings);
                                                                        }
                                                                    },
                                                                    "{format_time(chip_t)}"
                                                                }
                                                            }
                                                        }
                                                    }
                                                    if overflow > 0 {
                                                        span { "+{overflow}" }
                                                    }
                                                }
                                                if is_rep {
                                                    strong { {t("persons.representative")} }
                                                } else {
                                                    button {
                                                        class: "btn",
                                                        disabled: group_rep.is_empty(),
                                                        onclick: {
                                                            let s = state_panel.clone();
                                                            let k = sink_panel.clone();
                                                            let eid = expanded_id.clone();
                                                            let rep = group_rep.clone();
                                                            move |_| set_person_representative(&s, &k, &eid, &rep)
                                                        },
                                                        {t("persons.setRepresentative")}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                if expanded_groups_total > expanded_limit_now {
                                    button {
                                        class: "btn",
                                        onclick: move |_| {
                                            let mut limit = expanded_group_limit.write();
                                            *limit += 100;
                                        },
                                        {t("persons.showMoreGroups")}
                                    }
                                }
                                if !group_selection_now.is_empty() {
                                    div { style: "display: flex; align-items: center; gap: 8px; margin-top: 8px; flex-wrap: wrap;",
                                        label {
                                            {t("persons.moveTarget")} " "
                                            select {
                                                class: "field",
                                                style: "width: auto;",
                                                "aria-label": t("persons.moveTargetAria"),
                                                onchange: move |e: FormEvent| {
                                                    move_target.set(e.value());
                                                    group_armed.set(false);
                                                },
                                                option { value: "", selected: move_target_now.is_empty(), "" }
                                                option { value: "__new__", selected: move_target_now == "__new__", {t("persons.newPersonSplit")} }
                                                option { value: "__none__", selected: move_target_now == "__none__", {t("persons.unassigned")} }
                                                for target in persons_all.iter().filter(|p| p.person_id != expanded_id) {
                                                    option {
                                                        value: "{target.person_id}",
                                                        selected: move_target_now == target.person_id,
                                                        "{target.display_name}"
                                                    }
                                                }
                                            }
                                        }
                                        button {
                                            class: if group_armed_now { "btn btn-danger is-armed" } else { "btn" },
                                            disabled: !group_action_possible,
                                            onclick: {
                                                let s = state_panel.clone();
                                                let k = sink_panel.clone();
                                                let eid = expanded_id.clone();
                                                let keys = group_selection_now.clone();
                                                let target = move_target_now.clone();
                                                move |_| {
                                                    if !group_armed_now {
                                                        group_armed.set(true);
                                                        return;
                                                    }
                                                    if target == "__new__" {
                                                        split_person(&s, &k, &eid, &keys);
                                                    } else if target == "__none__" {
                                                        move_groups(&s, &k, &keys, None);
                                                    } else {
                                                        move_groups(&s, &k, &keys, Some(&target));
                                                    }
                                                    group_selection.set(Vec::new());
                                                    move_target.set(String::new());
                                                    group_armed.set(false);
                                                }
                                            },
                                            {if group_armed_now {
                                                t("persons.confirmMove")
                                            } else if move_target_now == "__new__" {
                                                t("persons.split")
                                            } else {
                                                t("persons.move")
                                            }}
                                        }
                                        if move_target_now == "__new__" && !can_split_selected {
                                            span { class: "meta",
                                                {t("persons.splitHint")}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !unassigned.is_empty() {
                    div { class: "panel",
                        div { class: "panel-title",
                            {t("persons.unassignedTitle")}
                        }
                        div { style: "margin-bottom: 8px;",
                            label {
                                {t("persons.moveTarget")} " "
                                select {
                                    class: "field",
                                    style: "width: auto;",
                                    "aria-label": t("persons.unassignedTargetAria"),
                                    onchange: move |e: FormEvent| unassigned_move_target.set(e.value()),
                                    option { value: "", selected: unassigned_target_now.is_empty(), "" }
                                    for target in persons_all.iter() {
                                        option {
                                            value: "{target.person_id}",
                                            selected: unassigned_target_now == target.person_id,
                                            "{target.display_name}"
                                        }
                                    }
                                }
                            }
                        }
                        for group in visible_unassigned {
                            {
                                let key = group_key(&group);
                                let thumb_url = if group.representative_face_id.is_empty() {
                                    None
                                } else {
                                    Some(crate::protocol::face_crop_url(
                                        &group.representative_face_id,
                                        crop_kind_for(&group.representative_face_id, &display_crops),
                                    ))
                                };
                                let hash8: String = group.video_hash.chars().take(8).collect();
                                let first_time = group.times.first().copied().map(format_time);
                                let chips: Vec<f64> = group.times.iter().take(20).copied().collect();
                                let overflow = group.times.len().saturating_sub(20);
                                let group_hash = group.video_hash.clone();
                                let faces_n = group.face_count;
                                let group_row_label = t_args(
                                    "persons.groupRow",
                                    &[("hash", &hash8), ("faces", &faces_n.to_string())],
                                );
                                let look_alikes = looks_like_for_group(&payload, &key, &persons_all);
                                rsx! {
                                    div {
                                        key: "unassigned-{key}",
                                        class: "group-row",
                                        match thumb_url {
                                            Some(url) => rsx! {
                                                img { src: "{url}", class: "thumb-sm" }
                                            },
                                            None => rsx! {
                                                span { class: "thumb-sm" }
                                            },
                                        }
                                        span {
                                            "{group_row_label}"
                                            if let Some(t) = first_time.as_ref() {
                                                ", {t}"
                                            }
                                        }
                                        span { class: "tray",
                                            for chip_time in chips {
                                                {
                                                    let chip_t = chip_time;
                                                    let chip_hash = group_hash.clone();
                                                    let chip_hub = hub_object.clone();
                                                    let chip_pref = preferred_player.clone();
                                                    let chip_template = player_args_template.clone();
                                                    let chip_sink = sink_arc.clone();
                                                    let chip_settings = settings.clone();
                                                    rsx! {
                                                        button {
                                                            class: "btn",
                                                            title: t("persons.playFromHere"),
                                                            onclick: move |_| {
                                                                if let Some(hub) = chip_hub.as_ref() {
                                                                    play_group_at(hub, &chip_hash, chip_t, &chip_pref, &chip_template, &chip_sink, &chip_settings);
                                                                }
                                                            },
                                                            "{format_time(chip_t)}"
                                                        }
                                                    }
                                                }
                                            }
                                            if overflow > 0 {
                                                span { "+{overflow}" }
                                            }
                                        }
                                        button {
                                            class: "btn",
                                            disabled: unassigned_target_now.is_empty(),
                                            onclick: {
                                                let s = state_arc.clone();
                                                let k = sink_arc.clone();
                                                let gkey = key.clone();
                                                let target = unassigned_target_now.clone();
                                                move |_| move_groups(&s, &k, std::slice::from_ref(&gkey), Some(&target))
                                            },
                                            {t("persons.move")}
                                        }
                                        if !look_alikes.is_empty() {
                                            span { class: "tray",
                                                for candidate in look_alikes {
                                                    {
                                                        let s = state_arc.clone();
                                                        let k = sink_arc.clone();
                                                        let gkey = key.clone();
                                                        let target = candidate.person_id.clone();
                                                        let label = t_args("persons.looksLike", &[("name", &candidate.display_name)]);
                                                        let percent = (candidate.similarity * 100.0).round() as i64;
                                                        rsx! {
                                                            button {
                                                                class: "btn",
                                                                title: t_args("persons.similarity", &[("percent", &percent.to_string())]),
                                                                onclick: move |_| move_groups(&s, &k, std::slice::from_ref(&gkey), Some(&target)),
                                                                "{label}"
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if unassigned_total > unassigned_limit_now {
                            button {
                                class: "btn",
                                onclick: move |_| {
                                    let mut limit = unassigned_group_limit.write();
                                    *limit += 100;
                                },
                                {t("persons.showMoreGroups")}
                            }
                        }
                    }
                }
            }
            if !faces_person_now.is_empty() {
                // Detected-faces viewer (Task 5): aligned crops from
                // the cached faces list; ★/ring recomputed from the
                // current slim index above (`viewer_faces`).
                {
                    let viewer_pid = faces_person_now.clone();
                    let state_viewer = state_arc.clone();
                    let sink_viewer = sink_arc.clone();
                    let viewer_title =
                        t_args("persons.viewerTitle", &[("name", &faces_person_name)]);
                    let selected_label = t_args(
                        "persons.selected",
                        &[("count", &selected_viewer_faces.len().to_string())],
                    );
                    rsx! {
                        div { class: "panel",
                            div { style: "display: flex; align-items: center; gap: 8px; flex-wrap: wrap;",
                                strong { "{viewer_title}" }
                                span { class: "meta",
                                    {t("persons.viewerHint")}
                                }
                                button {
                                    class: "btn btn-icon",
                                    "aria-label": t("persons.closeViewerAria"),
                                    title: t("persons.close"),
                                    onclick: move |_| {
                                        face_faces_person.set(String::new());
                                        viewer_selection.set(Vec::new());
                                    },
                                    "×"
                                }
                            }
                            if mismatch {
                                p { class: "meta text-danger",
                                    {t("persons.viewerMismatch")}
                                }
                            }
                            div { style: "display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin: 8px 0;",
                                span { class: "meta",
                                    "{selected_label}"
                                }
                                button {
                                    class: "btn",
                                    disabled: mismatch || excludable_count == 0,
                                    onclick: {
                                        let s = state_viewer.clone();
                                        let k = sink_viewer.clone();
                                        let ids: Vec<String> = selected_viewer_faces
                                            .iter()
                                            .filter(|f| !f.excluded)
                                            .map(|f| f.face_id.clone())
                                            .collect();
                                        move |_| {
                                            // One core call per selected
                                            // (non-excluded) face, like
                                            // Angular's menu action.
                                            for id in &ids {
                                                set_face_excluded(&s, &k, id, true);
                                            }
                                            viewer_selection.set(Vec::new());
                                        }
                                    },
                                    {t_args("persons.exclude", &[("count", &excludable_count.to_string())])}
                                }
                                button {
                                    class: "btn",
                                    disabled: mismatch || restorable_count == 0,
                                    onclick: {
                                        let s = state_viewer.clone();
                                        let k = sink_viewer.clone();
                                        let ids: Vec<String> = selected_viewer_faces
                                            .iter()
                                            .filter(|f| f.excluded)
                                            .map(|f| f.face_id.clone())
                                            .collect();
                                        move |_| {
                                            for id in &ids {
                                                set_face_excluded(&s, &k, id, false);
                                            }
                                            viewer_selection.set(Vec::new());
                                        }
                                    },
                                    {t_args("persons.restore", &[("count", &restorable_count.to_string())])}
                                }
                                button {
                                    class: "btn",
                                    disabled: mismatch || thumbnail_face_id.is_none(),
                                    onclick: {
                                        let s = state_viewer.clone();
                                        let k = sink_viewer.clone();
                                        let pid_thumb = viewer_pid.clone();
                                        let fid_thumb = thumbnail_face_id.clone();
                                        move |_| {
                                            if let Some(fid) = fid_thumb.as_ref() {
                                                set_person_representative(&s, &k, &pid_thumb, fid);
                                            }
                                        }
                                    },
                                    {t("persons.setThumbnail")}
                                }
                            }
                            if faces_now.is_null() {
                                p { class: "meta", {t("persons.facesLoading")} }
                            } else if viewer_faces.is_empty() {
                                p { class: "meta", {t("persons.facesEmpty")} }
                            } else {
                                div { style: "display: flex; flex-wrap: wrap; gap: 8px;",
                                    for face in viewer_faces {
                                        {
                                            let fid = face.face_id.clone();
                                            let fid_for_pin = face.face_id.clone();
                                            let pid_for_pin = viewer_pid.clone();
                                            let face_excluded = face.excluded;
                                            let face_mismatch = mismatch;
                                            let is_selected = viewer_selection_now.contains(&face.face_id);
                                            let crop_url = crate::protocol::face_crop_url(&face.face_id, true);
                                            let time_label = format_time(face.t);
                                            let is_group_rep = face.is_group_representative;
                                            let mut face_classes = String::from("face-tile");
                                            if face.is_person_representative {
                                                face_classes.push_str(" is-representative");
                                            }
                                            if is_selected {
                                                face_classes.push_str(" is-selected");
                                            }
                                            if face.excluded {
                                                face_classes.push_str(" is-excluded");
                                            }
                                            let state_face = state_viewer.clone();
                                            let sink_face = sink_viewer.clone();
                                            rsx! {
                                                button {
                                                    key: "{fid}",
                                                    title: t("persons.setThumbnail"),
                                                    class: "{face_classes}",
                                                    onclick: {
                                                        let s = state_face.clone();
                                                        let k = sink_face.clone();
                                                        move |e: MouseEvent| {
                                                            if ctrl_or_meta(&e) {
                                                                // Multi-select toggle (no pin).
                                                                let mut selection = viewer_selection.write();
                                                                if let Some(pos) = selection.iter().position(|id| *id == fid) {
                                                                    selection.remove(pos);
                                                                } else {
                                                                    selection.push(fid.clone());
                                                                }
                                                            } else {
                                                                // Plain click: select this face
                                                                // alone and pin it as the person's
                                                                // representative (non-excluded only).
                                                                viewer_selection.set(vec![fid_for_pin.clone()]);
                                                                if !face_excluded && !face_mismatch {
                                                                    set_person_representative(&s, &k, &pid_for_pin, &fid_for_pin);
                                                                }
                                                            }
                                                        }
                                                    },
                                                    img {
                                                        src: "{crop_url}",
                                                        class: "thumb-md",
                                                    }
                                                    if face.excluded {
                                                        span { class: "meta text-danger", style: "display: block;",
                                                            {t("persons.falseDetection")}
                                                        }
                                                    }
                                                    span { class: "meta", style: "display: block;",
                                                        "{time_label}"
                                                        if is_group_rep {
                                                            " ★"
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn scan_notes_guide_when_nothing_found_or_start_fails() {
        assert_eq!(scan_settled_note(3), None);
        assert!(scan_settled_note(0).unwrap().contains("モデル"));
        let err = scan_start_error_note("no hub");
        assert!(err.contains("no hub"));
        assert!(err.contains("確認してください"));
        assert!(t(SCAN_TIMEOUT_KEY).contains("再起動"));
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
        assert!(person_faces_view(&Value::Null, "p000001", &json!([
            { "faceId": "faceA1", "videoHash": "hashA", "groupId": 2, "t": 12.0 }
        ]))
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
        let view = person_faces_view(&mismatch, "p000001", &json!([
            { "faceId": "faceA1", "videoHash": "hashA", "groupId": 2, "t": 12.0, "excluded": true }
        ]));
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
        let assign =
            batch_note(&json!({ "mode": "assign", "assigned": 4, "persons": 2, "threshold": 0.55 }));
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
