//! Bilingual subtitle tools. Starting a job and reading its progress call the
//! same handlers the web player calls, so the tool and the UI cannot drift
//! (`@rules.dry`).
//!
//! Source selection is deliberate: an embedded subtitle track beats an
//! external sidecar, and a sidecar this server generated is never used as its
//! own translation source.

use super::{handler_text, omitted, section};
use crate::harbinger::{
    AppState, SubtitleSource, SubtitleTrack, WebTranslatedSubtitleRequest,
    WebTranslationProgressRequest,
    api::{media_for_nav_id, web_translated_subtitle, web_translation_progress},
    configured_bilingual_languages, subtitle_tracks,
};
use axum::extract::{Json, State};
use serde_json::{Value, json};

struct Plan {
    first_language: String,
    second_language: String,
    stream_id: u64,
}

/// Pick the track a translation should read: same language first, embedded
/// before external, then any remaining embedded track before an external one.
pub(crate) fn choose_source_track(tracks: &[SubtitleTrack], primary: &str) -> Option<u64> {
    tracks
        .iter()
        .filter(|track| {
            track.stream_id != 0
                && track.source != SubtitleSource::Generated
                && !track.bilingual
                && !track.pending_bilingual
                && !track.generating
        })
        .min_by_key(|track| {
            let language_rank = u8::from(track.language.as_deref() != Some(primary));
            (language_rank, track.source)
        })
        .map(|track| track.stream_id)
}

async fn plan(
    state: &AppState,
    id: &str,
    first_language: Option<String>,
    second_language: Option<String>,
    stream_id: Option<u64>,
) -> Result<Plan, String> {
    let (enabled, primary, secondary) = configured_bilingual_languages(state);
    if !enabled {
        return Err(
            "Bilingual subtitles are disabled in Settings, or the primary subtitle language is off."
                .to_owned(),
        );
    }
    let Some(media) = media_for_nav_id(state, id) else {
        return Err(format!("Item {id} was not found."));
    };
    let first_language = first_language.unwrap_or(primary);
    let second_language = second_language.unwrap_or(secondary);
    let stream_id = match stream_id {
        Some(stream_id) => stream_id,
        None => {
            let tracks = subtitle_tracks(state, &media).await;
            choose_source_track(&tracks, &first_language).ok_or_else(|| {
                "This item has no subtitle track to translate. Add a sidecar subtitle or pass stream_id."
                    .to_owned()
            })?
        }
    };
    Ok(Plan {
        first_language,
        second_language,
        stream_id,
    })
}

async fn progress(state: &AppState, id: &str, plan: &Plan, single_language: bool) -> Value {
    let (status, body) = handler_text(web_translation_progress(
        State(state.clone()),
        Json(WebTranslationProgressRequest {
            id: id.to_owned(),
            stream_id: plan.stream_id,
            first_language: plan.first_language.clone(),
            second_language: plan.second_language.clone(),
            single_language,
            source_key: None,
            total_cues: None,
        }),
    ))
    .await;
    let mut value = serde_json::from_str::<Value>(&body)
        .unwrap_or_else(|_| json!({ "message": body.trim() }));
    if let Value::Object(map) = &mut value {
        map.insert("status".to_owned(), json!(status));
    }
    value
}

pub(crate) async fn generate(
    state: &AppState,
    id: &str,
    first_language: Option<String>,
    second_language: Option<String>,
    stream_id: Option<u64>,
    single_language: bool,
) -> Value {
    let plan = match plan(state, id, first_language, second_language, stream_id).await {
        Ok(plan) => plan,
        Err(error) => return json!({ "error": error }),
    };
    // A finished sidecar is the answer. Re-running the same pair would redo
    // every provider request for identical output.
    let snapshot = progress(state, id, &plan, single_language).await;
    if snapshot.get("complete").and_then(Value::as_bool) == Some(true) {
        return section(
            json!({
                "accepted": false,
                "alreadyComplete": true,
                "id": id,
                "firstLanguage": plan.first_language,
                "secondLanguage": plan.second_language,
                "streamId": plan.stream_id,
                "progress": snapshot,
            }),
            vec![
                omitted(
                    "translation",
                    "the bilingual sidecar already exists; nothing was re-translated",
                ),
                omitted(
                    "source-change detection",
                    "completion is judged by the sidecar's existence, not by whether the source subtitle changed since it was written",
                ),
            ],
        );
    }
    let (status, body) = handler_text(web_translated_subtitle(
        State(state.clone()),
        Json(WebTranslatedSubtitleRequest {
            id: id.to_owned(),
            stream_id: plan.stream_id,
            source_language: None,
            source_cues: Vec::new(),
            source_key: None,
            first_language: plan.first_language.clone(),
            second_language: plan.second_language.clone(),
            single_language,
            prepared: true,
        }),
    ))
    .await;
    if status >= 400 {
        return json!({
            "error": format!(
                "Subtitle generation could not start (HTTP {status}): {}",
                body.trim()
            ),
        });
    }
    let snapshot = progress(state, id, &plan, single_language).await;
    section(
        json!({
            "accepted": true,
            "alreadyComplete": false,
            "id": id,
            "firstLanguage": plan.first_language,
            "secondLanguage": plan.second_language,
            "streamId": plan.stream_id,
            "progress": snapshot,
        }),
        vec![omitted(
            "completion",
            "translation runs in the background; call bilingual_subtitle_status to follow it",
        )],
    )
}

pub(crate) async fn status(
    state: &AppState,
    id: &str,
    first_language: Option<String>,
    second_language: Option<String>,
    stream_id: Option<u64>,
    single_language: bool,
) -> Value {
    let plan = match plan(state, id, first_language, second_language, stream_id).await {
        Ok(plan) => plan,
        Err(error) => return json!({ "error": error }),
    };
    let snapshot = progress(state, id, &plan, single_language).await;
    section(
        json!({
            "id": id,
            "firstLanguage": plan.first_language,
            "secondLanguage": plan.second_language,
            "streamId": plan.stream_id,
            "progress": snapshot,
        }),
        Vec::new(),
    )
}
