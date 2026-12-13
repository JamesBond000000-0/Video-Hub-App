//! Persons / face view-model helpers (Phase 3 Slice 2, Task 2):
//! pure conversions from the core slim face-index payload
//! (`{index:{persons[],videos{hash:{groups[]}}}, modelMismatch, stats}`)
//! into view models, orderings, labels, crop-kind selection, and
//! face-settings defaults. Views consuming these arrive in Tasks 3–5;
//! this module is intentionally helpers + tests only for now.

use std::collections::HashSet;

use serde_json::{json, Value};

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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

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
}
