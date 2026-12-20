//! Content-based subtitle language detection.
//!
//! Embedded subtitle tracks sometimes carry no container language tag and no
//! track name — fansub releases in particular ship many tracks with neither
//! (see the S01E11 case that motivated this module). Without a label every
//! track renders as "Unknown" and clients cannot tell them apart. This module
//! identifies the language from the subtitle text itself so the track can be
//! labeled.
//!
//! Detection only ever fills a gap: a container language tag or track name
//! always outranks it (`@rules.harbinger.embedded_metadata_first`), and a
//! low-confidence result is left Unknown rather than guessed. Detections are
//! stored in the item's metadata sidecar and consumed as the last fallback in
//! `plex_track_language`.

use super::subtitles::parse_subtitles;

/// How a language was identified.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DetectMethod {
    /// A decisive writing system: kana marks Japanese, Hangul marks Korean.
    Script,
    /// Statistical detection over a bounded sample of the dialogue text.
    Statistical,
}

/// A detected subtitle language.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DetectedLanguage {
    /// ISO 639 code as reported by the detector (639-3 forms such as "jpn",
    /// "kor", "cmn"); `plex_language` normalizes it for display.
    pub code: String,
    /// Confidence in `0.0..=1.0`.
    pub confidence: f64,
    /// How the language was identified.
    pub method: DetectMethod,
}

/// Letters below this count are too few for the statistical detector to be
/// reliable. The decisive script tier works with fewer.
const MIN_LETTERS: usize = 30;
/// Fraction of letters that must be kana (or Hangul) to trust the script tier.
const SCRIPT_RATIO: f64 = 0.15;
/// Minimum count of a decisive script's characters before the script tier
/// trusts it, however short the track is.
const MIN_SCRIPT_CHARS: usize = 5;
/// Statistical confidence below this is treated as unknown.
const MIN_CONFIDENCE: f64 = 0.5;
/// Upper bound on characters fed to the detector.
const MAX_SAMPLE_CHARS: usize = 2000;

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{309f}' | '\u{30a0}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}')
}

fn is_hangul(c: char) -> bool {
    matches!(
        c,
        '\u{1100}'..='\u{11ff}'   // Jamo
        | '\u{3130}'..='\u{318f}' // Compatibility Jamo
        | '\u{a960}'..='\u{a97f}' // Jamo Extended-A
        | '\u{d7b0}'..='\u{d7ff}' // Jamo Extended-B
        | '\u{ac00}'..='\u{d7a3}' // Syllables
    )
}

/// CJK Unified Ideographs (hanzi/kanji/hanja), the Chinese writing system.
fn is_cjk(c: char) -> bool {
    matches!(c, '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}')
}

/// Reduce raw subtitle text (the SRT the embedded extractor produces) to its
/// dialogue lines, dropping cue indices, timestamps, and headers. Returns
/// `None` when there is no readable dialogue.
pub fn dialogue_text(raw: &str) -> Option<String> {
    let cues = parse_subtitles(raw).ok()?;
    let text = cues
        .iter()
        .map(|cue| cue.text.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Take a bounded window from the middle of the dialogue, away from the
/// opening credits and closing notes that frequently appear at the edges in a
/// different language than the dialogue itself.
pub fn sample_for_detection(text: &str) -> String {
    let len = text.chars().count();
    if len <= MAX_SAMPLE_CHARS {
        return text.to_owned();
    }
    let start = len / 4;
    let end = (start + MAX_SAMPLE_CHARS).min(len);
    text.chars().skip(start).take(end - start).collect()
}

/// Identify the language of a dialogue sample. Returns `None` when the text
/// is too short or no language reaches the confidence threshold — an unknown
/// label is better than a wrong one.
pub fn detect_language(text: &str) -> Option<DetectedLanguage> {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if letters == 0 {
        return None;
    }
    // Decisive writing systems first: a handful of kana is Japanese, Hangul
    // is Korean, and hanzi without either is Chinese. These are deterministic
    // and cover the common anime cases without a statistical pass, so they
    // work even on short tracks.
    let kana = text.chars().filter(|c| is_kana(*c)).count();
    let hangul = text.chars().filter(|c| is_hangul(*c)).count();
    let cjk = text.chars().filter(|c| is_cjk(*c)).count();
    if kana >= MIN_SCRIPT_CHARS && (kana as f64) / (letters as f64) > SCRIPT_RATIO {
        return Some(DetectedLanguage {
            code: "jpn".to_owned(),
            confidence: 0.99,
            method: DetectMethod::Script,
        });
    }
    if hangul >= MIN_SCRIPT_CHARS && (hangul as f64) / (letters as f64) > SCRIPT_RATIO {
        return Some(DetectedLanguage {
            code: "kor".to_owned(),
            confidence: 0.99,
            method: DetectMethod::Script,
        });
    }
    if kana < MIN_SCRIPT_CHARS
        && hangul < MIN_SCRIPT_CHARS
        && cjk >= MIN_SCRIPT_CHARS
        && (cjk as f64) / (letters as f64) > 0.6
    {
        return Some(DetectedLanguage {
            code: "cmn".to_owned(),
            confidence: 0.9,
            method: DetectMethod::Script,
        });
    }
    // Everything else (Latin-script languages, Cyrillic, ...) goes through
    // the statistical detector, which needs a reasonable amount of text.
    if letters < MIN_LETTERS {
        return None;
    }
    let info = whatlang::detect(text)?;
    if info.confidence() < MIN_CONFIDENCE {
        return None;
    }
    Some(DetectedLanguage {
        code: info.lang().code().to_owned(),
        confidence: info.confidence(),
        method: DetectMethod::Statistical,
    })
}

/// Clean, sample, and detect in one call. Returns `None` when there is not
/// enough readable dialogue to identify a language.
pub fn detect_from_subtitle_text(raw: &str) -> Option<DetectedLanguage> {
    let dialogue = dialogue_text(raw)?;
    let sample = sample_for_detection(&dialogue);
    detect_language(&sample)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_japanese_from_kana() {
        let text = "こんにちは、これはテストです。日本語の字幕です。";
        let detected = detect_language(text).expect("Japanese should be detected");
        assert_eq!(detected.code, "jpn");
        assert_eq!(detected.method, DetectMethod::Script);
    }

    #[test]
    fn detects_korean_from_hangul() {
        let text = "안녕하세요, 이것은 테스트입니다. 한국 자막입니다.";
        let detected = detect_language(text).expect("Korean should be detected");
        assert_eq!(detected.code, "kor");
        assert_eq!(detected.method, DetectMethod::Script);
    }

    #[test]
    fn detects_chinese_from_hanzi() {
        let text = "这是测试。这是中文字幕，用于测试目的。";
        let detected = detect_language(text).expect("Chinese should be detected");
        // whatlang reports Mandarin as "cmn"; plex_language maps it to zh.
        assert!(
            detected.code == "cmn" || detected.code == "zho",
            "unexpected Chinese code: {}",
            detected.code
        );
    }

    #[test]
    fn detects_english() {
        let text = "This is a test. These are the English subtitles for an episode.";
        let detected = detect_language(text).expect("English should be detected");
        assert_eq!(detected.code, "eng");
        assert_eq!(detected.method, DetectMethod::Statistical);
    }

    #[test]
    fn detects_spanish() {
        let text = "Esto es una prueba. Estos son los subtítulos en español.";
        let detected = detect_language(text).expect("Spanish should be detected");
        assert_eq!(detected.code, "spa");
    }

    #[test]
    fn detects_russian() {
        let text = "Это тест. Это русские субтитры для эпизода.";
        let detected = detect_language(text).expect("Russian should be detected");
        assert_eq!(detected.code, "rus");
    }

    #[test]
    fn returns_none_for_short_text() {
        assert!(detect_language("Hi").is_none());
        assert!(detect_language("").is_none());
    }

    #[test]
    fn dialogue_text_strips_srt_structure() {
        let srt = "1\n00:00:05,000 --> 00:00:07,000\nHello there\n\n2\n00:00:08,000 --> 00:00:10,000\nGeneral Kenobi\n\n";
        let text = dialogue_text(srt).expect("SRT should parse");
        assert!(text.contains("Hello there"));
        assert!(text.contains("General Kenobi"));
        assert!(!text.contains("-->"));
        assert!(!text.contains("00:00:05"));
    }

    #[test]
    fn dialogue_text_returns_none_without_cues() {
        assert!(dialogue_text("").is_none());
        assert!(dialogue_text("just some text without timing").is_none());
    }

    #[test]
    fn sample_for_detection_is_bounded() {
        let long = "a".repeat(10_000);
        let sample = sample_for_detection(&long);
        assert_eq!(sample.chars().count(), MAX_SAMPLE_CHARS);
        let short = "b".repeat(100);
        assert_eq!(sample_for_detection(&short), short);
    }

    #[test]
    fn detect_from_subtitle_text_end_to_end() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nこんにちは\n\n2\n00:00:03,000 --> 00:00:04,000\nこれはテストです\n\n";
        let detected = detect_from_subtitle_text(srt).expect("should detect Japanese");
        assert_eq!(detected.code, "jpn");
    }
}