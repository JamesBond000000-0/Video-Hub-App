//! Consolidation of duplicate metadata: merges the tags, stars,
//! times played, year and notes of the non-kept copies into a chosen
//! keeper on `hub["images"]`. Pure `serde_json::Value` helpers, so
//! the caller saves the hub through the usual save path afterwards.
//! Moved here from the desktop shell (Task 21); the desktop
//! duplicates.rs is a thin shim. No save lives here: the caller owns
//! the hub save path (see `app.rs` `MergeDuplicates`).

use serde_json::Value;

/// What one `merge_metadata` call changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MergeSummary {
    /// Copies merged into the keeper (valid, non-deleted, distinct).
    pub merged: usize,
    /// Tags appended to the keeper that it did not already have.
    pub tags_added: usize,
}

/// The image entry at `index` of `hub["images"]` when it is an
/// object, if any.
fn image(hub: &Value, index: usize) -> Option<&Value> {
    hub.get("images")?
        .as_array()?
        .get(index)
        .filter(|image| image.is_object())
}

fn is_deleted(image: &Value) -> bool {
    image.get("deleted").and_then(Value::as_bool) == Some(true)
}

/// Tag name of one entry: plain strings as-is, objects by their
/// `name` (or `tag`) field; other entries are skipped.
fn tag_name(tag: &Value) -> Option<String> {
    match tag {
        Value::String(text) => Some(text.clone()),
        Value::Object(object) => object
            .get("name")
            .or_else(|| object.get("tag"))
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

fn tag_names(image: &Value) -> Vec<String> {
    image
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| tags.iter().filter_map(tag_name).collect())
        .unwrap_or_default()
}

fn number_field(image: &Value, key: &str) -> Option<f64> {
    image.get(key).and_then(Value::as_f64)
}

/// The year when it is an integral finite number in `i64` range
/// (the same validity rule the grid mapping uses).
fn valid_year(image: &Value) -> Option<i64> {
    number_field(image, "year")
        .filter(|value| {
            value.is_finite()
                && value.fract() == 0.0
                && *value >= i64::MIN as f64
                && *value <= i64::MAX as f64
        })
        .map(|value| value as i64)
}

/// A non-blank notes string, trimmed.
fn note_text(image: &Value) -> Option<String> {
    let note = image.get("notes").and_then(Value::as_str)?.trim();
    (!note.is_empty()).then(|| note.to_string())
}

/// Notes as their stored components: `notes` is joined with " / ", so
/// splitting it back makes merging the same copies twice a no-op (a
/// note that itself contains the separator re-joins unchanged).
fn note_parts(image: &Value) -> Vec<String> {
    note_text(image)
        .map(|note| {
            note.split(" / ")
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Merge the metadata of `others` into the keeper at `hub["images"]`
/// `[keeper]`: tags become the union (keeper order first, new names
/// appended), `stars` / `timesPlayed` take the maximum, `year` is
/// taken from the first other with a valid value when the keeper has
/// none, and non-empty `notes` are joined with `" / "`. Out-of-range,
/// non-object, deleted and repeated indices (keeper included) are
/// ignored.
pub fn merge_metadata(hub: &mut Value, keeper: usize, others: &[usize]) -> MergeSummary {
    let mut summary = MergeSummary::default();
    let Some(keeper_image) = image(hub, keeper) else {
        return summary;
    };
    if is_deleted(keeper_image) {
        return summary;
    }

    // Valid, distinct, non-deleted targets in the caller's order.
    let mut targets: Vec<usize> = Vec::new();
    for &index in others {
        if index == keeper || targets.contains(&index) {
            continue;
        }
        match image(hub, index) {
            Some(target) if !is_deleted(target) => targets.push(index),
            _ => {}
        }
    }
    if targets.is_empty() {
        return summary;
    }

    let mut tags: Vec<String> = Vec::new();
    for tag in tag_names(keeper_image) {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    let mut stars = number_field(keeper_image, "stars");
    let mut times_played = number_field(keeper_image, "timesPlayed");
    let mut year = valid_year(keeper_image);
    let mut notes: Vec<String> = note_parts(keeper_image);
    for &index in &targets {
        let Some(target) = image(hub, index) else {
            continue;
        };
        for tag in tag_names(target) {
            if !tags.contains(&tag) {
                tags.push(tag);
                summary.tags_added += 1;
            }
        }
        if let Some(value) = number_field(target, "stars") {
            stars = Some(stars.map_or(value, |current| current.max(value)));
        }
        if let Some(value) = number_field(target, "timesPlayed") {
            times_played = Some(times_played.map_or(value, |current| current.max(value)));
        }
        if year.is_none() {
            year = valid_year(target);
        }
        for note in note_parts(target) {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
    }
    summary.merged = targets.len();

    let Some(keeper_object) = hub
        .get_mut("images")
        .and_then(Value::as_array_mut)
        .and_then(|images| images.get_mut(keeper))
        .and_then(Value::as_object_mut)
    else {
        return summary;
    };
    if !tags.is_empty() {
        keeper_object.insert(
            "tags".to_string(),
            Value::Array(tags.into_iter().map(Value::String).collect()),
        );
    }
    if let Some(value) = stars {
        keeper_object.insert("stars".to_string(), Value::from(value));
    }
    if let Some(value) = times_played {
        keeper_object.insert("timesPlayed".to_string(), Value::from(value));
    }
    if let Some(value) = year {
        keeper_object.insert("year".to_string(), Value::from(value));
    }
    if !notes.is_empty() {
        keeper_object.insert("notes".to_string(), Value::String(notes.join(" / ")));
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn merge_unions_tags_and_takes_maxima() {
        let mut hub = json!({"images": [
            {"fileName": "keep.mp4", "tags": ["a"], "stars": 1, "timesPlayed": 2, "notes": "n1"},
            {"fileName": "b.mp4", "tags": ["a", "b"], "stars": 5, "timesPlayed": 1, "notes": "n2"},
            {"fileName": "c.mp4", "tags": ["c"], "stars": 2, "timesPlayed": 7, "notes": ""}
        ]});
        let summary = merge_metadata(&mut hub, 0, &[1, 2]);
        assert_eq!(summary.merged, 2);
        assert_eq!(hub["images"][0]["tags"], json!(["a", "b", "c"]));
        assert_eq!(hub["images"][0]["stars"], json!(5.0));
        assert_eq!(hub["images"][0]["timesPlayed"], json!(7.0));
        assert_eq!(hub["images"][0]["notes"], json!("n1 / n2"));
    }

    #[test]
    fn merge_ignores_out_of_range_deleted_and_self() {
        let mut hub = json!({"images": [
            {"tags": ["a"]},
            {"tags": ["b"], "deleted": true},
            {"tags": ["c"]},
            {"tags": ["d"]}
        ]});
        let summary = merge_metadata(&mut hub, 0, &[0, 1, 2, 9]);
        assert_eq!(summary.merged, 1);
        assert_eq!(summary.tags_added, 1);
        assert_eq!(hub["images"][0]["tags"], json!(["a", "c"]));
        assert_eq!(hub["images"][1]["tags"], json!(["b"]));
        // Out-of-range keeper is a no-op.
        assert_eq!(merge_metadata(&mut hub, 9, &[0]).merged, 0);
    }

    #[test]
    fn merge_is_idempotent_for_notes() {
        let mut hub = json!({"images": [
            {"notes": "keeper"},
            {"notes": "copy / shared"},
            {"notes": "shared"}
        ]});
        merge_metadata(&mut hub, 0, &[1, 2]);
        assert_eq!(hub["images"][0]["notes"], json!("keeper / copy / shared"));
        // Merging the same copies again must not append their notes twice.
        merge_metadata(&mut hub, 0, &[1, 2]);
        assert_eq!(hub["images"][0]["notes"], json!("keeper / copy / shared"));
    }

    #[test]
    fn merge_handles_tag_objects_and_takes_year_when_keeper_lacks_it() {
        let mut hub = json!({"images": [
            {"tags": ["a", {"name": "b"}], "stars": "bright", "year": "2020"},
            {"tags": [{"tag": "b"}, {"name": "c"}], "stars": 3, "year": 1999},
            {"tags": "not-an-array", "year": 2001}
        ]});
        let summary = merge_metadata(&mut hub, 0, &[1, 2]);
        assert_eq!(summary.merged, 2);
        assert_eq!(summary.tags_added, 1);
        assert_eq!(hub["images"][0]["tags"], json!(["a", "b", "c"]));
        // Non-numeric keeper stars fall back to the others' maximum.
        assert_eq!(hub["images"][0]["stars"], json!(3.0));
        // Keeper year is a string (invalid), so the first valid other wins.
        assert_eq!(hub["images"][0]["year"], json!(1999));
    }

    #[test]
    fn merge_tolerates_missing_images_and_non_object_entries() {
        let mut hub = json!({});
        assert_eq!(merge_metadata(&mut hub, 0, &[1]).merged, 0);
        let mut hub = json!({"images": [null, 42, {"tags": ["x"]}]});
        let summary = merge_metadata(&mut hub, 2, &[0, 1]);
        assert_eq!(summary.merged, 0);
        assert_eq!(hub["images"][2]["tags"], json!(["x"]));
    }
}
