//! Batch person matching over the stored face index: matching references
//! built from existing persons, automatic assignment of unassigned
//! groups, "looks like" candidates, and the no-face thumbnail sweep.
//! Pure index/embedding logic (unit-testable without models); the
//! handlers in handlers.rs own the store and filesystem orchestration.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::face_cluster::{
    collect_stored_groups, dot, set_person_representative_in_index,
};

/// Default confidence for automatic assignment: the same 0.50 the
/// clustering decided on for "same person".
pub const DEFAULT_MATCH_THRESHOLD: f64 = 0.5;
/// "Looks like" chips shown per unassigned group.
pub const MAX_LOOKS_LIKE: usize = 3;
/// Below this similarity a chip would be noise, not a resemblance.
pub const MIN_LOOKS_LIKE_SIMILARITY: f64 = 0.3;

/// One matching reference: a person's representative embedding.
#[derive(Clone, Debug, PartialEq)]
pub struct PersonRef {
    pub person_id: String,
    pub name: String,
    pub embedding: Vec<f32>,
}

/// One planned automatic assignment of an unassigned group.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupAssignment {
    pub group_key: String,
    pub person_id: String,
    pub similarity: f64,
}

/// Outcome of the no-face thumbnail sweep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThumbnailSweep {
    pub targets: usize,
    pub deleted: u64,
    pub failed: u64,
}

/// Clamp a confidence into [0, 1]; non-finite input falls back to the
/// default.
pub fn normalize_match_threshold(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        DEFAULT_MATCH_THRESHOLD
    }
}

fn persons(index: &Value) -> &[Value] {
    index
        .get("persons")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn person_str(person: &Value, key: &str) -> String {
    person
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// faceId -> embeddingIdx for every stored face (one pass, so matching
/// never scans all faces per person).
fn face_embedding_indices(index: &Value) -> HashMap<String, i64> {
    let mut out = HashMap::new();
    if let Some(videos) = index.get("videos").and_then(Value::as_object) {
        for entry in videos.values() {
            if let Some(faces) = entry.get("faces").and_then(Value::as_array) {
                for face in faces {
                    if let (Some(id), Some(idx)) = (
                        face.get("faceId").and_then(Value::as_str),
                        face.get("embeddingIdx").and_then(Value::as_i64),
                    ) {
                        out.insert(id.to_string(), idx);
                    }
                }
            }
        }
    }
    out
}

fn push_unique(out: &mut Vec<i64>, value: i64) {
    if !out.contains(&value) {
        out.push(value);
    }
}

fn usable_representative(
    person: &Value,
    excluded: &HashSet<String>,
    by_face: &HashMap<String, i64>,
) -> Option<String> {
    let rep = person_str(person, "representativeFaceId");
    if rep.is_empty() || excluded.contains(&rep) || !by_face.contains_key(&rep) {
        return None;
    }
    Some(rep)
}

/// Embedding indices needed to build every person reference.
pub fn person_reference_indices(index: &Value) -> Vec<i64> {
    let excluded = crate::face::excluded_face_ids(index);
    let by_face = face_embedding_indices(index);
    let mut out = Vec::new();
    for person in persons(index) {
        if let Some(rep) = usable_representative(person, &excluded, &by_face) {
            push_unique(&mut out, by_face[&rep]);
        }
    }
    out
}

/// Groups with no owning person (`personId` absent on every member),
/// including groups the user explicitly moved to unassigned.
pub fn unassigned_groups(index: &Value) -> Vec<crate::face_cluster::StoredGroup> {
    collect_stored_groups(index)
        .into_iter()
        .filter(|group| group.person_id.is_empty())
        .collect()
}

/// Embedding indices needed for matching: person references plus every
/// unassigned group's representative.
pub fn matching_embedding_indices(index: &Value) -> Vec<i64> {
    let mut out = person_reference_indices(index);
    for group in unassigned_groups(index) {
        push_unique(&mut out, group.rep_embedding_idx);
    }
    out
}

/// The matching reference set: one normalized embedding per person whose
/// representative face has a readable embedding. Persons with no
/// representative, an excluded representative, or an unreadable one are
/// skipped so matching never runs on fabricated vectors. Payload order is
/// kept (it is the deterministic tie-break of the ranking).
pub fn person_references(
    index: &Value,
    embeddings: &HashMap<i64, Vec<f32>>,
) -> Vec<PersonRef> {
    let excluded = crate::face::excluded_face_ids(index);
    let by_face = face_embedding_indices(index);
    let mut out = Vec::new();
    for person in persons(index) {
        let person_id = person_str(person, "personId");
        if person_id.is_empty() {
            continue;
        }
        let Some(rep) = usable_representative(person, &excluded, &by_face) else {
            continue;
        };
        let Some(embedding) = embeddings.get(&by_face[&rep]) else {
            continue;
        };
        if embedding.is_empty() {
            continue;
        }
        out.push(PersonRef {
            person_id,
            name: person_str(person, "name"),
            embedding: embedding.clone(),
        });
    }
    out
}

/// The best reference at or above `threshold` (ties keep the earlier
/// reference, i.e. payload order).
pub fn best_match<'a>(
    embedding: &[f32],
    references: &'a [PersonRef],
    threshold: f64,
) -> Option<(&'a PersonRef, f64)> {
    let mut best: Option<(&PersonRef, f64)> = None;
    for reference in references {
        let similarity = dot(embedding, &reference.embedding);
        if !similarity.is_finite() || similarity < threshold {
            continue;
        }
        if best.map(|(_, score)| similarity > score).unwrap_or(true) {
            best = Some((reference, similarity));
        }
    }
    best
}

/// References ranked by similarity, keeping only `>= min_similarity`,
/// best first, at most `limit` (stable for ties: payload order).
pub fn rank_candidates<'a>(
    embedding: &[f32],
    references: &'a [PersonRef],
    limit: usize,
    min_similarity: f64,
) -> Vec<(&'a PersonRef, f64)> {
    let mut scored: Vec<(&PersonRef, f64)> = references
        .iter()
        .map(|reference| (reference, dot(embedding, &reference.embedding)))
        .filter(|(_, similarity)| similarity.is_finite() && *similarity >= min_similarity)
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.truncate(limit);
    scored
}

/// Groups pinned to unassigned by the user: automatic assignment must not
/// undo an explicit choice.
fn manual_unassigned_keys(index: &Value) -> HashSet<String> {
    index
        .get("manualUnassigned")
        .and_then(Value::as_array)
        .map(|keys| {
            keys.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Plan the automatic assignment pass: every unassigned group whose
/// representative embedding matches a person at or above `threshold`
/// moves to that person. Read-only; `FaceStore::assign_groups` applies it.
pub fn plan_assignments(
    index: &Value,
    embeddings: &HashMap<i64, Vec<f32>>,
    threshold: f64,
) -> Vec<GroupAssignment> {
    let references = person_references(index, embeddings);
    if references.is_empty() {
        return Vec::new();
    }
    let threshold = normalize_match_threshold(threshold);
    let pinned = manual_unassigned_keys(index);
    let mut out = Vec::new();
    for group in unassigned_groups(index) {
        if pinned.contains(&group.key) {
            continue;
        }
        let Some(embedding) = embeddings.get(&group.rep_embedding_idx) else {
            continue;
        };
        if let Some((reference, similarity)) = best_match(embedding, &references, threshold) {
            out.push(GroupAssignment {
                group_key: group.key,
                person_id: reference.person_id.clone(),
                similarity,
            });
        }
    }
    out
}

/// "Looks like {actor}" candidates per unassigned group key, best first.
/// Each entry is `{personId, similarity}`; the UI resolves the display
/// name from the persons list it already has.
pub fn looks_like_map(
    index: &Value,
    embeddings: &HashMap<i64, Vec<f32>>,
    limit: usize,
) -> Map<String, Value> {
    let mut out = Map::new();
    let references = person_references(index, embeddings);
    if references.is_empty() {
        return out;
    }
    for group in unassigned_groups(index) {
        let Some(embedding) = embeddings.get(&group.rep_embedding_idx) else {
            continue;
        };
        let ranked = rank_candidates(embedding, &references, limit, MIN_LOOKS_LIKE_SIMILARITY);
        if ranked.is_empty() {
            continue;
        }
        let candidates: Vec<Value> = ranked
            .iter()
            .map(|(reference, similarity)| {
                json!({
                    "personId": reference.person_id,
                    "similarity": (similarity * 10000.0).round() / 10000.0,
                })
            })
            .collect();
        out.insert(group.key.clone(), Value::Array(candidates));
    }
    out
}

/// Best usable face of one person: highest quality, first wins ties.
fn best_face_for_person(
    index: &Value,
    person_id: &str,
    excluded: &HashSet<String>,
    by_face: &HashMap<String, i64>,
) -> Option<String> {
    let mut best: Option<(String, f64)> = None;
    let videos = index.get("videos").and_then(Value::as_object)?;
    for entry in videos.values() {
        let Some(faces) = entry.get("faces").and_then(Value::as_array) else {
            continue;
        };
        for face in faces {
            if face.get("personId").and_then(Value::as_str) != Some(person_id) {
                continue;
            }
            let Some(face_id) = face.get("faceId").and_then(Value::as_str) else {
                continue;
            };
            if excluded.contains(face_id) || !by_face.contains_key(face_id) {
                continue;
            }
            let quality = face.get("quality").and_then(Value::as_f64).unwrap_or(0.0);
            if best.as_ref().map(|(_, q)| quality > *q).unwrap_or(true) {
                best = Some((face_id.to_string(), quality));
            }
        }
    }
    best.map(|(face_id, _)| face_id)
}

/// Batch "learn from cast": give every person without a usable
/// representative the pin of its best face. Returns how many persons were
/// repaired. Matching itself derives its references from the index, so
/// this is the only persistent state the learn step needs.
pub fn repair_missing_representatives(index: &mut Value) -> usize {
    let excluded = crate::face::excluded_face_ids(index);
    let by_face = face_embedding_indices(index);
    let candidates: Vec<(String, Option<String>)> = persons(index)
        .iter()
        .map(|person| {
            (
                person_str(person, "personId"),
                usable_representative(person, &excluded, &by_face),
            )
        })
        .collect();
    let mut repaired = 0;
    for (person_id, usable) in candidates {
        if person_id.is_empty() || usable.is_some() {
            continue;
        }
        let Some(face_id) = best_face_for_person(index, &person_id, &excluded, &by_face) else {
            continue;
        };
        if set_person_representative_in_index(index, &person_id, &face_id) {
            repaired += 1;
        }
    }
    repaired
}

/// Videos whose scan found no faces: `none` entries and `done` entries
/// where every face is excluded. Unscanned (`error`) entries are never
/// included — a failed detection is not "no face".
pub fn videos_without_faces(index: &Value) -> Vec<String> {
    let excluded = crate::face::excluded_face_ids(index);
    let mut out = Vec::new();
    let Some(videos) = index.get("videos").and_then(Value::as_object) else {
        return out;
    };
    for (hash, entry) in videos {
        let status = entry.get("status").and_then(Value::as_str).unwrap_or_default();
        let live_faces = entry
            .get("faces")
            .and_then(Value::as_array)
            .map(|faces| {
                faces
                    .iter()
                    .filter(|face| {
                        !excluded.contains(
                            face.get("faceId").and_then(Value::as_str).unwrap_or_default(),
                        )
                    })
                    .count()
            })
            .unwrap_or(0);
        if status == "none" || (status == "done" && live_faces == 0) {
            out.push(hash.clone());
        }
    }
    out.sort();
    out
}

/// Delete `<asset_folder>/thumbnails/<hash>.jpg` for every video whose
/// scan found no faces. Only the thumbnails folder is touched; the faces
/// data (aligned crops, display crops, index, embeddings) is never
/// deleted.
pub fn delete_unfaced_thumbnails(asset_folder: &Path, index: &Value) -> ThumbnailSweep {
    let hashes = videos_without_faces(index);
    let mut sweep = ThumbnailSweep {
        targets: hashes.len(),
        ..ThumbnailSweep::default()
    };
    let thumbnails = asset_folder.join("thumbnails");
    for hash in hashes {
        // The hash becomes a file name: reject anything that could
        // escape the thumbnails folder.
        if crate::face_infer::validate_hash(&hash).is_err() {
            continue;
        }
        let path = thumbnails.join(format!("{hash}.jpg"));
        if !path.is_file() {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => sweep.deleted += 1,
            Err(_) => sweep.failed += 1,
        }
    }
    sweep
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn embedding(values: &[f32]) -> Vec<f32> {
        let norm = values.iter().map(|v| v * v).sum::<f32>().sqrt();
        values.iter().map(|v| v / norm).collect()
    }

    /// bob/larry references pointing at faces b0 / l0.
    fn sample_index() -> Value {
        json!({
            "version": 1,
            "modelId": "m",
            "clusterThreshold": 0.5,
            "videos": {
                "vidA": { "status": "done", "faces": [
                    { "faceId": "a-0001", "groupId": 0, "personId": "p000001",
                      "embeddingIdx": 0, "quality": 0.9, "representative": true },
                    { "faceId": "a-0002", "groupId": 1,
                      "embeddingIdx": 1, "quality": 0.8, "representative": true },
                    { "faceId": "a-0003", "groupId": 2,
                      "embeddingIdx": 2, "quality": 0.7, "representative": true }
                ]},
                "vidB": { "status": "none", "faces": [] }
            },
            "persons": [
                { "personId": "p000001", "name": "Bob",
                  "representativeFaceId": "a-0001", "videoHashes": ["vidA"],
                  "faceCount": 1, "hidden": false },
                { "personId": "p000002", "name": "",
                  "representativeFaceId": "a-0002", "videoHashes": ["vidA"],
                  "faceCount": 1, "hidden": false }
            ]
        })
    }

    fn embeddings(values: &[(i64, Vec<f32>)]) -> HashMap<i64, Vec<f32>> {
        values.iter().cloned().collect()
    }

    #[test]
    fn threshold_is_clamped_and_non_finite_falls_back() {
        assert_eq!(normalize_match_threshold(0.62), 0.62);
        assert_eq!(normalize_match_threshold(-1.0), 0.0);
        assert_eq!(normalize_match_threshold(7.0), 1.0);
        assert_eq!(normalize_match_threshold(f64::NAN), DEFAULT_MATCH_THRESHOLD);
        assert_eq!(
            normalize_match_threshold(f64::INFINITY),
            DEFAULT_MATCH_THRESHOLD
        );
    }

    #[test]
    fn person_references_read_representatives_and_skip_unusable() {
        let index = sample_index();
        let map = embeddings(&[(0, embedding(&[1.0, 0.0])), (1, embedding(&[0.0, 1.0]))]);
        let refs = person_references(&index, &map);
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].person_id, "p000001");
        assert_eq!(refs[0].name, "Bob");
        assert_eq!(refs[0].embedding, embedding(&[1.0, 0.0]));
        // Unnamed persons still match; the UI labels them by number.
        assert_eq!(refs[1].person_id, "p000002");
        assert_eq!(refs[1].name, "");

        // Excluded representative, missing face, and unreadable
        // embedding all drop the person instead of fabricating one.
        let mut excluded = sample_index();
        excluded["excludedFaces"] = json!(["a-0001"]);
        assert_eq!(person_references(&excluded, &map).len(), 1);
        let mut missing = sample_index();
        missing["persons"][0]["representativeFaceId"] = json!("nope");
        assert_eq!(person_references(&missing, &map).len(), 1);
        assert!(person_references(&index, &embeddings(&[])).is_empty());
        // Empty vectors never become references.
        assert!(person_references(&index, &embeddings(&[(0, vec![]), (1, vec![])])).is_empty());
    }

    #[test]
    fn unassigned_groups_keep_owner_and_skip_excluded_faces() {
        let index = sample_index();
        let groups = unassigned_groups(&index);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].key, "vidA#1");
        assert_eq!(groups[1].key, "vidA#2");
        assert!(groups.iter().all(|group| group.person_id.is_empty()));
        // An excluded face drops out of its group; a group left with
        // no live faces disappears from the unassigned list.
        let mut excluded = sample_index();
        excluded["excludedFaces"] = json!(["a-0002"]);
        let keys: Vec<String> = unassigned_groups(&excluded)
            .into_iter()
            .map(|group| group.key)
            .collect();
        assert_eq!(keys, vec!["vidA#2"]);
        // matching indices = person reps (0, 1) + unassigned reps (1, 2).
        let mut indices = matching_embedding_indices(&sample_index());
        indices.sort();
        assert_eq!(indices, vec![0, 1, 2]);
    }

    #[test]
    fn best_match_and_ranking_prefer_the_closest_reference() {
        let refs = vec![
            PersonRef { person_id: "p1".into(), name: "A".into(), embedding: embedding(&[1.0, 0.0]) },
            PersonRef { person_id: "p2".into(), name: "B".into(), embedding: embedding(&[0.9, 0.1]) },
            PersonRef { person_id: "p3".into(), name: "C".into(), embedding: embedding(&[0.0, 1.0]) },
        ];
        let probe = embedding(&[1.0, 0.0]);
        let (best, score) = best_match(&probe, &refs, 0.5).expect("match");
        assert_eq!(best.person_id, "p1");
        assert!(score > 0.99);
        assert!(best_match(&probe, &refs, 1.01).is_none());
        let ranked = rank_candidates(&probe, &refs, 2, 0.0);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].0.person_id, "p1");
        assert_eq!(ranked[1].0.person_id, "p2");
        // The 0.3 floor drops the orthogonal reference.
        let ranked = rank_candidates(&probe, &refs, 3, MIN_LOOKS_LIKE_SIMILARITY);
        assert_eq!(ranked.len(), 2);
        assert!(rank_candidates(&probe, &[], 3, 0.0).is_empty());
    }

    #[test]
    fn plan_assignments_moves_only_confident_unpinned_groups() {
        let index = sample_index();
        // Group vidA#1 is larry-like, vidA#2 is bob-like, vidA#... the
        // person refs are 0 = [1,0] (Bob), 1 = [0,1] (Person 2).
        let map = embeddings(&[
            (0, embedding(&[1.0, 0.0])),
            (1, embedding(&[0.0, 1.0])),
            (2, embedding(&[0.8, 0.6])),
        ]);
        let plan = plan_assignments(&index, &map, 0.5);
        assert_eq!(plan.len(), 2);
        let by_key: HashMap<&str, &GroupAssignment> =
            plan.iter().map(|a| (a.group_key.as_str(), a)).collect();
        assert_eq!(by_key["vidA#1"].person_id, "p000002");
        assert_eq!(by_key["vidA#2"].person_id, "p000001");
        assert!((by_key["vidA#2"].similarity - 0.8).abs() < 1e-6);
        // A high threshold keeps only the exact match.
        let high = plan_assignments(&index, &map, 0.9);
        assert_eq!(high.len(), 1);
        assert_eq!(high[0].group_key, "vidA#1");
        // Explicitly unassigned groups are respected.
        let mut pinned = sample_index();
        pinned["manualUnassigned"] = json!(["vidA#1", "vidA#2"]);
        assert!(plan_assignments(&pinned, &map, 0.5).is_empty());
        // No references (no readable person embeddings) -> no plan.
        assert!(plan_assignments(&index, &embeddings(&[(2, embedding(&[1.0, 0.0]))]), 0.5).is_empty());
        // Out-of-range thresholds are clamped like the stored setting:
        // above 1.0 only the exact match survives.
        assert_eq!(plan_assignments(&index, &map, 2.0).len(), 1);
    }

    #[test]
    fn looks_like_map_ranks_limits_and_omits_weak_groups() {
        let index = sample_index();
        let map = embeddings(&[
            (0, embedding(&[1.0, 0.0])),
            (1, embedding(&[0.0, 1.0])),
            (2, embedding(&[0.8, 0.6])),
        ]);
        let candidates = looks_like_map(&index, &map, 1);
        let vid_a1 = candidates["vidA#1"].as_array().expect("candidates");
        assert_eq!(vid_a1.len(), 1, "limit applies");
        assert_eq!(vid_a1[0]["personId"], "p000002");
        let vid_a2 = candidates["vidA#2"].as_array().expect("candidates");
        assert_eq!(vid_a2[0]["personId"], "p000001");
        // Orthogonal to everyone: no chip rather than a bad one.
        let map = embeddings(&[(0, embedding(&[0.0, 1.0])), (1, embedding(&[0.0, 1.0])), (2, embedding(&[1.0, 0.0]))]);
        let candidates = looks_like_map(&index, &map, 3);
        assert!(!candidates.contains_key("vidA#2") || candidates["vidA#2"].as_array().map(|a| a.len()).unwrap_or(0) <= 1);
        // No references -> no map.
        assert!(looks_like_map(&index, &embeddings(&[]), 3).is_empty());
    }

    #[test]
    fn repair_missing_representatives_pins_the_best_face() {
        let mut index = sample_index();
        index["persons"][0]["representativeFaceId"] = json!("");
        index["persons"][1]["representativeFaceId"] = json!("a-0003");
        // p000001 has a-0001 (quality 0.9) -> pinned; p000002's rep
        // a-0003 belongs to another group but still resolves as a face,
        // so it is left alone (the pin follows the stored choice).
        let repaired = repair_missing_representatives(&mut index);
        assert_eq!(repaired, 1);
        assert_eq!(index["persons"][0]["representativeFaceId"], "a-0001");
        assert_eq!(index["manualRepFaces"]["p000001"], "a-0001");
        // Idempotent: a second pass repairs nothing.
        assert_eq!(repair_missing_representatives(&mut index), 0);
        // Excluded-only persons stay without a representative.
        let mut excluded = sample_index();
        excluded["persons"][0]["representativeFaceId"] = json!("");
        excluded["excludedFaces"] = json!(["a-0001"]);
        assert_eq!(repair_missing_representatives(&mut excluded), 0);
        assert_eq!(excluded["persons"][0]["representativeFaceId"], "");
    }

    #[test]
    fn videos_without_faces_covers_none_and_fully_excluded_only() {
        let index = json!({
            "videos": {
                "noneVideo": { "status": "none", "faces": [] },
                "emptyDone": { "status": "done", "faces": [] },
                "allExcluded": { "status": "done", "faces": [
                    { "faceId": "x-1" }, { "faceId": "x-2" }
                ]},
                "hasFaces": { "status": "done", "faces": [ { "faceId": "y-1" } ] },
                "failed": { "status": "error", "faces": [], "error": "boom" }
            },
            "excludedFaces": ["x-1", "x-2"]
        });
        assert_eq!(
            videos_without_faces(&index),
            vec!["allExcluded", "emptyDone", "noneVideo"]
        );
        assert!(videos_without_faces(&Value::Null).is_empty());
    }

    #[test]
    fn delete_unfaced_thumbnails_only_touches_thumbnails() {
        let dir = std::env::temp_dir().join(format!(
            "vha-face-batch-{}-thumb",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("thumbnails")).unwrap();
        fs::create_dir_all(dir.join("faces").join("aligned")).unwrap();
        for hash in ["noFace", "withFace"] {
            fs::write(dir.join("thumbnails").join(format!("{hash}.jpg")), b"thumb").unwrap();
        }
        fs::write(dir.join("faces").join("aligned").join("noFace-0001.jpg"), b"face").unwrap();
        let index = json!({
            "videos": {
                "noFace": { "status": "none", "faces": [] },
                "withFace": { "status": "done", "faces": [ { "faceId": "withFace-0001" } ] },
                "errorVideo": { "status": "error", "faces": [] }
            }
        });
        let sweep = delete_unfaced_thumbnails(&dir, &index);
        assert_eq!(sweep.targets, 1);
        assert_eq!(sweep.deleted, 1);
        assert_eq!(sweep.failed, 0);
        assert!(!dir.join("thumbnails").join("noFace.jpg").exists());
        assert!(dir.join("thumbnails").join("withFace.jpg").exists());
        // The faces data is never deleted.
        assert!(dir.join("faces").join("aligned").join("noFace-0001.jpg").exists());
        // A second sweep has nothing left to delete.
        assert_eq!(delete_unfaced_thumbnails(&dir, &index).deleted, 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
