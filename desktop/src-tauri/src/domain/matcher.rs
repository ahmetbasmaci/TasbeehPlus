use std::collections::HashSet;

use super::{DhikrHit, DhikrItem};
use crate::ai::fastconformer::TimedWord;

/// Normalizes Arabic text by removing diacritics (tashkeel), tatweel,
/// unifying Alef/Ya/Ta-Marbuta forms, and collapsing punctuation/whitespace.
pub fn normalize_arabic(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_was_space = true;

    for ch in input.chars() {
        if matches!(ch, '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}') {
            continue;
        }
        let mapped = match ch {
            'إ' | 'أ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            'ؤ' => 'و',
            'ئ' => 'ي',
            '\u{0621}'..='\u{064A}' => ch,
            _ => ' ',
        };

        if mapped == ' ' {
            if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
        } else {
            out.push(mapped);
            last_was_space = false;
        }
    }

    out.trim().to_string()
}

pub fn tokenize_arabic(input: &str) -> Vec<String> {
    normalize_arabic(input)
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect()
}

/// Splits glued Arabic tokens produced during rapid uninterrupted tasbeeh
/// (e.g. "إليههستغفر" -> ["اليهه", "استغفر"], "اللهتوب" -> ["الله", "توب"], "أستغفرالله" -> ["استغفر", "الله"])
/// while preserving casual everyday expressions ("والله", "بالله", etc.) untouched.
fn deglue_arabic_tokens(tokens: Vec<String>, active_dhikrs: &[DhikrItem]) -> Vec<String> {
    let mut anchors: Vec<String> = vec![
        "استغفر".into(),
        "ستغفر".into(),
        "سبحان".into(),
        "الحمد".into(),
        "اللهم".into(),
        "اتوب".into(),
        "توب".into(),
        "اكبر".into(),
        "محمد".into(),
        "سيدنا".into(),
        "نبينا".into(),
        "الله".into(),
    ];

    for item in active_dhikrs.iter().filter(|d| d.is_enabled) {
        let norm = normalize_arabic(&item.canonical_phrase);
        for w in norm.split_whitespace() {
            if w.chars().count() >= 4 && !anchors.iter().any(|a| a == w) {
                anchors.push(w.to_string());
            }
        }
    }
    // Prefer longer anchors first so "استغفر" splits before "ستغفر"
    anchors.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));

    let mut out = Vec::with_capacity(tokens.len() + 4);
    for tok in tokens {
        split_glued_token_recursive(&tok, &anchors, 0, &mut out);
    }
    out
}

fn split_glued_token_recursive(
    tok: &str,
    anchors: &[String],
    depth: usize,
    out: &mut Vec<String>,
) {
    let char_len = tok.chars().count();
    // Never split short words, deep recursion, or protected casual fillers ("والله", "بالله", etc.)
    if depth >= 3 || char_len < 6 || is_casual_filler_window(tok) {
        out.push(tok.to_string());
        return;
    }

    // Case 1: Leading "الله" glued to next word (e.g. "اللهتوب", "اللهوب", "اللهواتوب")
    if let Some(rest) = tok.strip_prefix("الله") {
        let rest_chars = rest.chars().count();
        if rest_chars >= 2 && tok != "اللهم" && !tok.starts_with("اللهم") {
            out.push("الله".to_string());
            split_glued_token_recursive(rest, anchors, depth + 1, out);
            return;
        }
    }

    // Case 2: Known dhikr anchor glued mid-token (e.g. "إليههستغفر", "أستغفرالله", "اليهأستغفر")
    for anchor in anchors {
        if anchor.as_str() == tok {
            out.push(tok.to_string());
            return;
        }
        if let Some(byte_idx) = tok.find(anchor.as_str()) {
            let prefix = &tok[..byte_idx];
            let suffix = &tok[byte_idx..];
            let prefix_chars = prefix.chars().count();
            // Do not split single-letter Arabic prefixes like "و" / "ب" / "ف" / "ل" / "ا"
            if prefix_chars >= 2 && !(prefix == "ال" && anchor.as_str() != "الله") {
                split_glued_token_recursive(prefix, anchors, depth + 1, out);
                // If glued "ستغفر" was clipped from "استغفر", restore leading Alef for clean matching
                if suffix.starts_with("ستغفر") {
                    let restored = format!("ا{suffix}");
                    split_glued_token_recursive(&restored, anchors, depth + 1, out);
                } else {
                    split_glued_token_recursive(suffix, anchors, depth + 1, out);
                }
                return;
            }
        }
    }

    out.push(tok.to_string());
}

/// Maps Arabic letters into articulatory (Makharij) phonetic groups so whispered / fast
/// pronunciation confusions (e.g. غ/خ/ح/ع, ف/و/ب/م, س/ص/ز, ت/ط/د, ر/ل/ن) carry low cost.
fn phonetic_group(ch: char) -> u8 {
    match ch {
        'ا' | 'و' | 'ي' | 'ء' => 1,             // Long vowels / glottal
        'غ' | 'خ' | 'ح' | 'ع' | 'ه' | 'ق' => 2, // Pharyngeals / uvulars / gutturals
        'ف' | 'ب' | 'م' => 3,                   // Labials (also close to و)
        'س' | 'ص' | 'ز' | 'ث' | 'ش' => 4,       // Sibilants
        'ت' | 'ط' | 'د' | 'ض' | 'ذ' | 'ظ' => 5, // Dentals / emphatics
        'ر' | 'ل' | 'ن' => 6,                   // Liquids / nasals
        'ك' | 'ج' => 7,                         // Velar / palatal
        _ => 0,
    }
}

fn phonetic_sub_cost(a: char, b: char) -> f32 {
    if a == b {
        return 0.0;
    }
    // Common Whisper Arabic whisper-mode confusions: ف<->و, غ<->ا/و, ل<->ب
    if matches!(
        (a, b),
        ('ف', 'و') | ('و', 'ف') | ('ب', 'و') | ('و', 'ب') | ('غ', 'ق') | ('ق', 'غ')
            | ('غ', 'خ') | ('خ', 'غ') | ('غ', 'ع') | ('ع', 'غ') | ('ه', 'ح') | ('ح', 'ه')
            | ('ت', 'ط') | ('ط', 'ت') | ('س', 'ص') | ('ص', 'س') | ('د', 'ت') | ('ت', 'د')
            | ('ر', 'ل') | ('ل', 'ر') | ('ر', 'ن') | ('ن', 'ر') | ('ل', 'ن') | ('ن', 'ل')
    ) {
        return 0.25;
    }
    let ga = phonetic_group(a);
    let gb = phonetic_group(b);
    if ga != 0 && ga == gb {
        return 0.35;
    }
    1.0
}

fn weighted_phonetic_similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let n = a_chars.len();
    let m = b_chars.len();
    if n == 0 || m == 0 {
        return 0.0;
    }

    let mut prev: Vec<f32> = (0..=m).map(|j| j as f32).collect();
    let mut curr = vec![0.0f32; m + 1];

    for i in 1..=n {
        curr[0] = i as f32;
        for j in 1..=m {
            let sub = phonetic_sub_cost(a_chars[i - 1], b_chars[j - 1]);
            // Slightly cheaper insertion/deletion for long vowels (ا و ي) dropped during fast speech
            let del_cost = if matches!(a_chars[i - 1], 'ا' | 'و' | 'ي') {
                0.55
            } else {
                1.0
            };
            let ins_cost = if matches!(b_chars[j - 1], 'ا' | 'و' | 'ي') {
                0.55
            } else {
                1.0
            };
            curr[j] = (curr[j - 1] + ins_cost)
                .min(prev[j] + del_cost)
                .min(prev[j - 1] + sub);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    let max_len = n.max(m) as f32;
    (1.0 - prev[m] / max_len).clamp(0.0, 1.0)
}

/// Strips long vowels and reduces letters to coarse consonant phonetic skeleton.
fn consonant_skeleton(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch == ' ' {
            out.push(' ');
            continue;
        }
        if matches!(ch, 'ا' | 'ي') {
            continue;
        }
        let c = match ch {
            'خ' | 'ح' | 'ع' => 'غ',
            'ص' | 'ث' => 'س',
            'ط' | 'ض' | 'ذ' | 'ظ' => 'ت',
            'و' => 'ف',
            other => other,
        };
        if out.chars().last() != Some(c) {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// Semantic meaning & shortened root expressions mapped by dhikr_key.
/// Enables understanding intent/meaning (e.g. "يا رب اغفر لي" or shortened "أستغفر")
/// while strictly avoiding casual everyday fillers ("والله", "إن شاء الله", "ما شاء الله").
fn semantic_meaning_aliases(dhikr_key: &str) -> &'static [&'static str] {
    match dhikr_key {
        "astaghfirullah" => &[
            "استغفر الله",
            "استغفر الله العظيم",
            "استغفر الله واتوب اليه",
            "استغفر الله العظيم واتوب اليه",
            "استغفر",
            "استافر",
            "استوفي الله",
            "استغنم الله",
            "استغفر ربي",
            "رب اغفر لي",
            "ربي اغفر لي",
            "يا رب اغفر لي",
            "اللهم اغفر لي",
            "اللهم اغفر لنا",
            "اتوب الى الله",
        ],
        "la_ilaha_illa_allah" => &[
            "لا اله الا الله",
            "لا اله الا الله وحده لا شريك له",
            "لا اله الا الله محمد رسول الله",
            "لا اله الا انت سبحانك",
            "لا اله غيرك",
            // Fast repetition swallows the opening "لا".
            "اله الا الله",
        ],
        "tahlil_complete" => &[
            "لا اله الا الله وحده لا شريك له له الملك وله الحمد وهو على كل شيء قدير",
            "لا اله الا الله وحده لا شريك له له الملك وله الحمد يحيي ويميت وهو على كل شيء قدير",
        ],
        "subhanallah" => &[
            "سبحان الله",
            "سبحان الله وبحمده",
            "سبحان الله العظيم",
            "سبحان ربي العظيم",
            "سبحان ربي الاعلى",
        ],
        "subhanallah_wabihamdihi" => &[
            "سبحان الله وبحمده",
            "سبحان الله وبحمده سبحان الله العظيم",
            "سبحان الله العظيم وبحمده",
        ],
        "alhamdulillah" => &[
            "الحمد لله",
            "الحمد لله رب العالمين",
            "الحمد لله على كل حال",
            "لك الحمد يا رب",
            "الشكر لله",
            "الحمد والشكر لله",
        ],
        "allahuakbar" => &[
            "الله اكبر",
            "الله اكبر كبيرا",
        ],
        "salat_ala_nabi" => &[
            "اللهم صل على سيدنا محمد",
            "اللهم صل وسلم على نبينا محمد",
            "اللهم صل على محمد وعلى اله وصحبه وسلم",
            "صلى الله عليه وسلم",
            "صلى الله على سيدنا محمد",
            "اللهم صل على محمد",
            "اللهم صل على النبي",
            "صل على النبي",
        ],
        "hawqala" => &[
            "لا حول ولا قوة الا بالله",
            "لا حول ولا قوة الا بالله العلي العظيم",
            "لا حول ولا قوه الا بالله",
            "لا حول ولا قوه الا بالله العلي العظيم",
        ],
        _ => &[],
    }
}

const BUILT_IN_KEYS: &[&str] = &[
    "astaghfirullah",
    "la_ilaha_illa_allah",
    "tahlil_complete",
    "subhanallah",
    "alhamdulillah",
    "allahuakbar",
    "salat_ala_nabi",
    "hawqala",
];

/// Well-known adhkar the user is not tracking. They compete with the tracked ones, so that saying
/// "لا حول ولا قوة إلا بالله" is not credited to its nearest tracked neighbour "لا إله إلا الله".
/// Phrases that overlap a tracked one are left out: they are part of it, not a rival.
pub fn untracked_adhkar(active_dhikrs: &[DhikrItem]) -> Vec<String> {
    let active: Vec<&DhikrItem> = active_dhikrs.iter().filter(|d| d.is_enabled).collect();
    let padded = |phrase: &str| format!(" {} ", normalize_arabic(phrase));
    let tracked: Vec<String> = active
        .iter()
        .flat_map(|d| {
            std::iter::once(d.canonical_phrase.as_str())
                .chain(d.aliases.iter().map(String::as_str))
                .chain(semantic_meaning_aliases(&d.key).iter().copied())
        })
        .map(padded)
        .collect();
    let mut out: Vec<String> = BUILT_IN_KEYS
        .iter()
        .filter(|key| !active.iter().any(|d| d.key == **key))
        .flat_map(|key| semantic_meaning_aliases(key).iter().copied())
        // What is left of it when its first words are lost.
        .chain(std::iter::once("ولا قوة الا بالله"))
        .map(padded)
        .filter(|p| !tracked.iter().any(|t| t.contains(p.as_str()) || p.contains(t.as_str())))
        .map(|p| p.trim().to_string())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The built-in dhikr said in `transcript` that the user is not tracking, so it can be offered.
pub fn find_untracked_dhikr(transcript: &str, active_dhikrs: &[DhikrItem]) -> Option<String> {
    let rivals: Vec<DhikrItem> = super::catalog::DAILY_DHIKRS
        .iter()
        .filter(|core| {
            let phrase = normalize_arabic(core.phrase);
            !active_dhikrs
                .iter()
                .any(|d| d.key == core.key || normalize_arabic(&d.canonical_phrase) == phrase)
        })
        .enumerate()
        .map(|(i, core)| DhikrItem {
            id: i as i64,
            key: core.key.into(),
            display_name: core.phrase.into(),
            canonical_phrase: core.phrase.into(),
            aliases: core.aliases.iter().map(|a| a.to_string()).collect(),
            is_custom: false,
            is_enabled: true,
            created_at_utc: String::new(),
        })
        .collect();
    let hit = match_dhikrs(transcript, &rivals, 0.80).into_iter().next()?;
    Some(hit.display_name)
}

/// Casual everyday conversational expressions containing "الله" that must NEVER
/// trigger a Tasbeeh count unless the user explicitly created a custom Dhikr for them.
fn is_casual_filler_window(norm_window: &str) -> bool {
    matches!(
        norm_window,
        "والله"
            | "والله العظيم"
            | "والله ما بعرف"
            | "والله عن جد"
            | "بالله"
            | "لا بالله"
            | "تالله"
            | "يا الله"
            | "ان شاء الله"
            | "ان شاء الله بكرا"
            | "ان شاء الله خير"
            | "ما شاء الله"
            | "ما شاء الله تبارك الله"
            | "باذن الله"
            | "حياك الله"
            | "بارك الله"
            | "بارك الله فيك"
            | "يعطيك العافيه"
            | "الله يعطيك"
            | "الله يعطيك العافيه"
            | "الله يسلمك"
            | "الله يخليك"
            | "الله يحفظك"
            | "الله يوفقك"
            | "الله يهديك"
            | "الله يرحمه"
            | "الله اعلم"
            | "بسم الله"
            | "بسم الله الرحمن الرحيم"
            | "في سبيل الله"
            | "في امان الله"
            | "توكلنا على الله"
            | "على بركه الله"
            | "السلام عليكم"
    )
}

/// Returns true when the entire utterance is a casual everyday Arabic expression containing 'الله'
/// (e.g. "والله", "إن شاء الله", "ما شاء الله", "بسم الله", "الله يعطيك العافية")
/// and does NOT explicitly match any active user-selected Wird.
pub fn is_pure_casual_filler_transcript(raw_transcript: &str, active_dhikrs: &[DhikrItem]) -> bool {
    let norm = normalize_arabic(raw_transcript);
    if norm.is_empty() || !is_casual_filler_window(&norm) {
        return false;
    }
    !active_dhikrs.iter().any(|d| {
        normalize_arabic(&d.canonical_phrase) == norm
            || normalize_arabic(&d.display_name) == norm
            || d.aliases.iter().any(|a| normalize_arabic(a) == norm)
    })
}

struct CompiledPattern<'a> {
    /// `None` for an untracked phrase: it claims its words but counts nothing.
    dhikr: Option<&'a DhikrItem>,
    normalized: String,
    skeleton: String,
    tokens: Vec<String>,
    is_single_word_root: bool,
}

/// One spoken repetition of a dhikr, located in the audio.
#[derive(Debug, Clone)]
pub struct DhikrSpan {
    pub dhikr_id: i64,
    pub display_name: String,
    pub start: f32,
    pub end: f32,
    pub confidence: f32,
    pub matched_text: String,
    /// The last words may still grow into a longer phrase that counts differently
    /// (e.g. "سبحان الله" when "سبحان الله وبحمده" is a separate dhikr).
    pub may_extend: bool,
}

/// Counts dhikrs in plain text (no timing). See [`match_dhikr_spans`].
pub fn match_dhikrs(
    raw_transcript: &str,
    active_dhikrs: &[DhikrItem],
    similarity_threshold: f32,
) -> Vec<DhikrHit> {
    let words: Vec<TimedWord> = raw_transcript
        .split_whitespace()
        .enumerate()
        .map(|(i, w)| TimedWord {
            text: w.to_string(),
            start: i as f32,
            end: i as f32 + 1.0,
        })
        .collect();
    let spans = match_dhikr_spans(&words, active_dhikrs, similarity_threshold);
    group_hits(spans.iter())
}

/// Sums spans into one hit per dhikr, ordered by first appearance.
pub fn group_hits<'a>(spans: impl Iterator<Item = &'a DhikrSpan>) -> Vec<DhikrHit> {
    let mut hits: Vec<DhikrHit> = Vec::new();
    for span in spans {
        if let Some(hit) = hits.iter_mut().find(|h| h.dhikr_id == span.dhikr_id) {
            hit.count += 1;
            hit.confidence = hit.confidence.max(span.confidence);
            hit.matched_text = span.matched_text.clone();
        } else {
            hits.push(DhikrHit {
                dhikr_id: span.dhikr_id,
                display_name: span.display_name.clone(),
                count: 1,
                confidence: span.confidence,
                matched_text: span.matched_text.clone(),
            });
        }
    }
    hits
}

/// Normalizes and de-glues timed words; a word that splits shares its duration by letter count.
fn timed_tokens(words: &[TimedWord], active_dhikrs: &[DhikrItem]) -> Vec<TimedWord> {
    let mut out = Vec::with_capacity(words.len() + 4);
    for word in words {
        let parts = deglue_arabic_tokens(tokenize_arabic(&word.text), active_dhikrs);
        let total: usize = parts.iter().map(|p| p.chars().count()).sum();
        let mut start = word.start;
        for part in parts {
            let share = part.chars().count() as f32 / total.max(1) as f32;
            let end = start + (word.end - word.start) * share;
            out.push(TimedWord { text: part, start, end });
            start = end;
        }
    }
    out
}

fn compile_pattern(dhikr: Option<&DhikrItem>, normalized: String) -> CompiledPattern<'_> {
    let tokens: Vec<String> = normalized.split_whitespace().map(ToOwned::to_owned).collect();
    CompiledPattern {
        dhikr,
        skeleton: consonant_skeleton(&normalized),
        is_single_word_root: tokens.len() == 1,
        normalized,
        tokens,
    }
}

/// Small price per span, so one full phrase beats the same words split into two shorter ones.
const SPAN_COST: f32 = 0.15;

/// Hybrid Arabic Phonetic + Consonant-Skeleton + Semantic Meaning Dhikr Matcher.
/// Returns every repetition with its position, ordered by time.
pub fn match_dhikr_spans(
    words: &[TimedWord],
    active_dhikrs: &[DhikrItem],
    similarity_threshold: f32,
) -> Vec<DhikrSpan> {
    let timed = timed_tokens(words, active_dhikrs);
    if timed.is_empty() || active_dhikrs.is_empty() {
        return Vec::new();
    }
    let input_tokens: Vec<String> = timed.iter().map(|w| w.text.clone()).collect();

    // "سبحان الله وبحمده" is an alias of "سبحان الله" until it is tracked on its own.
    let canonical: Vec<(i64, String)> = active_dhikrs
        .iter()
        .filter(|d| d.is_enabled)
        .map(|d| (d.id, normalize_arabic(&d.canonical_phrase)))
        .collect();

    let mut patterns: Vec<CompiledPattern<'_>> = Vec::new();
    for item in active_dhikrs.iter().filter(|d| d.is_enabled) {
        let mut seen = HashSet::new();
        let main = normalize_arabic(&item.canonical_phrase);
        if !main.is_empty() {
            seen.insert(main);
        }
        for alias in &item.aliases {
            let norm = normalize_arabic(alias);
            if !norm.is_empty() {
                seen.insert(norm);
            }
        }
        for sem in semantic_meaning_aliases(&item.key) {
            let norm = normalize_arabic(sem);
            if !norm.is_empty() {
                seen.insert(norm);
            }
        }

        seen.retain(|p| !canonical.iter().any(|(id, c)| *id != item.id && c == p));
        patterns.extend(seen.into_iter().map(|norm| compile_pattern(Some(item), norm)));
    }
    // After the tracked ones, so a tie goes to what the user tracks.
    patterns.extend(
        untracked_adhkar(active_dhikrs)
            .into_iter()
            .map(|norm| compile_pattern(None, norm)),
    );

    let max_pattern_len = patterns.iter().map(|p| p.tokens.len()).max().unwrap_or(0);

    // Choose the split of the whole transcript that explains it best. Taking the longest phrase first
    // let "استغفر الله واتوب اليه" swallow two fast repetitions of "استغفر الله".
    let n = input_tokens.len();
    let mut best_value = vec![0.0f32; n + 1];
    let mut choice: Vec<Option<(usize, usize, f32)>> = vec![None; n];
    for i in (0..n).rev() {
        best_value[i] = best_value[i + 1];
        for win_len in 1..=(n - i).min(max_pattern_len + 2) {
            let slice = &input_tokens[i..i + win_len];
            let text = slice.join(" ");
            let is_filler = is_casual_filler_window(&text);
            for (p_idx, pattern) in patterns.iter().enumerate() {
                let p_len = pattern.tokens.len();
                let max_diff = if p_len >= 8 {
                    2
                } else if p_len > 1 {
                    1
                } else {
                    0
                };
                let allowed = win_len.abs_diff(p_len) <= max_diff;
                if !allowed {
                    continue;
                }
                if is_filler && pattern.normalized != text {
                    continue;
                }
                let score = compute_hybrid_similarity(
                    &text,
                    &pattern.normalized,
                    &pattern.skeleton,
                    slice,
                    &pattern.tokens,
                );
                let threshold = if pattern.is_single_word_root {
                    similarity_threshold.max(0.82)
                } else {
                    similarity_threshold
                };
                let value = win_len.min(p_len) as f32 * score - SPAN_COST + best_value[i + win_len];
                if score >= threshold && value > best_value[i] {
                    best_value[i] = value;
                    choice[i] = Some((p_idx, win_len, score));
                }
            }
        }
    }

    let mut spans: Vec<(usize, DhikrSpan)> = Vec::new();
    let mut i = 0;
    while i < n {
        let Some((p_idx, win_len, score)) = choice[i] else {
            i += 1;
            continue;
        };
        let Some(dhikr) = patterns[p_idx].dhikr else {
            i += win_len;
            continue;
        };
        spans.push((
            i,
            DhikrSpan {
                dhikr_id: dhikr.id,
                display_name: dhikr.display_name.clone(),
                start: timed[i].start,
                end: timed[i + win_len - 1].end,
                confidence: score,
                matched_text: input_tokens[i..i + win_len].join(" "),
                may_extend: false,
            },
        ));
        i += win_len;
    }

    mark_extendable(&mut spans, &input_tokens, &patterns);
    spans.into_iter().map(|(_, span)| span).collect()
}

/// Flags spans inside a trailing, still-incomplete longer phrase. The span that opens a longer
/// phrase of the SAME dhikr is safe: it counts once whether or not the phrase is completed.
fn mark_extendable(
    spans: &mut [(usize, DhikrSpan)],
    tokens: &[String],
    patterns: &[CompiledPattern<'_>],
) {
    for pattern in patterns {
        for len in 1..pattern.tokens.len().min(tokens.len() + 1) {
            let first = tokens.len() - len;
            let is_prefix = tokens[first..]
                .iter()
                .zip(&pattern.tokens)
                .all(|(a, b)| weighted_phonetic_similarity(a, b) >= 0.80);
            if !is_prefix {
                continue;
            }
            for (start, span) in spans.iter_mut() {
                if *start >= first && !(*start == first && pattern.dhikr.is_some_and(|d| d.id == span.dhikr_id)) {
                    span.may_extend = true;
                }
            }
        }
    }
}

/// Consonants exactly as written, without the letters fast speech drops or stretches.
fn strict_consonants(text: &str) -> Vec<char> {
    text.chars().filter(|c| !matches!(c, ' ' | 'ا' | 'و' | 'ي' | 'ء')).collect()
}

fn strict_consonant_similarity(a: &[char], b: &[char]) -> f32 {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = (diagonal + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = std::mem::replace(&mut row[j + 1], cost);
        }
    }
    1.0 - row[b.len()] as f32 / a.len().max(b.len()).max(1) as f32
}

/// The phonetic score forgives sound-alike letters, which is right for a phrase with many different
/// consonants. "لا إله إلا الله" is made of ل and ه only, so under it nearly any soft sentence
/// ("إنا لله وإنا إليه") looks close. The fewer clues a phrase offers, the more of them must be there.
fn has_required_consonants(window: &str, pattern: &str) -> bool {
    let wanted = strict_consonants(pattern);
    let distinct = wanted.iter().collect::<HashSet<_>>().len();
    let lone_word = !pattern.contains(' ') && !window.contains(' ');
    let required = match (distinct, pattern.contains(' ')) {
        (..=2, _) => STRICT_FEW_CLUES,
        (_, true) => STRICT_MANY_CLUES,
        // Fast "أستغفر" arrives glued to its neighbours; only a word on its own can be judged.
        (_, false) if lone_word => STRICT_LONE_WORD,
        _ => 0.0,
    };
    strict_consonant_similarity(&strict_consonants(window), &wanted) >= required
}

const STRICT_FEW_CLUES: f32 = 0.80;
const STRICT_MANY_CLUES: f32 = 0.62;
const STRICT_LONE_WORD: f32 = 0.60;

fn compute_hybrid_similarity(
    window_text: &str,
    pattern_text: &str,
    pattern_skeleton: &str,
    window_tokens: &[String],
    pattern_tokens: &[String],
) -> f32 {
    let clean_window = if window_text.starts_with('و')
        && !pattern_text.starts_with('و')
        && window_text.chars().count() > pattern_text.chars().count()
    {
        window_text.trim_start_matches('و').trim_start()
    } else {
        window_text
    };

    // Strip leading Arabic article "ال" for single-word phonetic roots (e.g. "المستافر" -> "مستافر")
    let clean_window = if pattern_tokens.len() == 1
        && clean_window.starts_with("ال")
        && !pattern_text.starts_with("ال")
        && clean_window.chars().count() >= 5
    {
        &clean_window["ال".len()..]
    } else {
        clean_window
    };

    if !has_required_consonants(clean_window, pattern_text) {
        return 0.0;
    }

    let phonetic_sim = weighted_phonetic_similarity(clean_window, pattern_text);
    let win_skeleton = consonant_skeleton(clean_window);
    let skel_sim = if !pattern_skeleton.is_empty() && !win_skeleton.is_empty() {
        weighted_phonetic_similarity(&win_skeleton, pattern_skeleton)
    } else {
        phonetic_sim
    };

    let mut matched_tokens = 0usize;
    for p_tok in pattern_tokens {
        let mut best_tok = 0.0f32;
        for (idx, raw_w) in window_tokens.iter().enumerate() {
            let mut w_tok = raw_w.as_str();
            if idx == 0
                && w_tok.starts_with('و')
                && !p_tok.starts_with('و')
                && w_tok.chars().count() > 2
            {
                w_tok = w_tok.trim_start_matches('و');
            }
            if pattern_tokens.len() == 1
                && w_tok.starts_with("ال")
                && !p_tok.starts_with("ال")
                && w_tok.chars().count() >= 5
            {
                w_tok = &w_tok["ال".len()..];
            }
            let sim = weighted_phonetic_similarity(w_tok, p_tok);
            if sim > best_tok {
                best_tok = sim;
            }
        }
        if best_tok >= 0.70 {
            matched_tokens += 1;
        }
    }

    let token_recall = matched_tokens as f32 / pattern_tokens.len().max(1) as f32;

    // Guard 1: Prevent longer alias from stealing tokens from repeated shorter phrases
    if pattern_tokens.len() >= 3 && window_tokens.len() >= pattern_tokens.len() {
        let min_required_tokens = ((pattern_tokens.len() as f32) * 0.75).ceil() as usize;
        if matched_tokens < min_required_tokens && phonetic_sim < 0.85 {
            return 0.0;
        }
    }
    // Guard 2: Shorter window must closely match merged characters
    if pattern_tokens.len() >= 2 && window_tokens.len() < pattern_tokens.len() && phonetic_sim < 0.84 {
        return 0.0;
    }
    // Guard 3: Allow extra tokens only when ASR split words, never when swallowing adjacent speech
    let max_extra = if pattern_tokens.len() >= 8 { 4 } else { 2 };
    if window_tokens.len() > pattern_tokens.len()
        && clean_window.chars().count() > pattern_text.chars().count() + max_extra
    {
        return 0.0;
    }
    // Guard 4: Require at least 1 strong root token match (prevents generic "الله" matching everything)
    if pattern_tokens.len() == 2 && matched_tokens == 0 && phonetic_sim < 0.78 {
        return 0.0;
    }

    // Blend phonetic edit distance + consonant skeleton + token recall
    0.55 * phonetic_sim + 0.15 * skel_sim + 0.30 * token_recall
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_dhikrs() -> Vec<DhikrItem> {
        vec![
            DhikrItem {
                id: 1,
                key: "subhanallah".into(),
                display_name: "سبحان الله".into(),
                canonical_phrase: "سبحان الله".into(),
                aliases: vec!["سبحان الله وبحمده".into()],
                is_custom: false,
                is_enabled: true,
                created_at_utc: String::new(),
            },
            DhikrItem {
                id: 2,
                key: "astaghfirullah".into(),
                display_name: "أستغفر الله".into(),
                canonical_phrase: "أستغفر الله".into(),
                aliases: vec!["استغفر الله العظيم".into()],
                is_custom: false,
                is_enabled: true,
                created_at_utc: String::new(),
            },
            DhikrItem {
                id: 3,
                key: "la_ilaha_illa_allah".into(),
                display_name: "لا إله إلا الله".into(),
                canonical_phrase: "لا إله إلا الله".into(),
                aliases: vec!["لا اله الا الله وحده لا شريك له".into()],
                is_custom: false,
                is_enabled: true,
                created_at_utc: String::new(),
            },
        ]
    }

    #[test]
    fn matches_repeated_tasbeeh_and_ignores_normal_speech() {
        let dhikrs = sample_dhikrs();
        let hits = match_dhikrs("سبحان الله سبحان الله وأستغفر الله العظيم", &dhikrs, 0.72);
        let subhan = hits.iter().find(|h| h.dhikr_id == 1).map(|h| h.count).unwrap_or(0);
        let astagh = hits.iter().find(|h| h.dhikr_id == 2).map(|h| h.count).unwrap_or(0);
        assert_eq!(subhan, 2);
        assert_eq!(astagh, 1);

        let casual = match_dhikrs(
            "والله ما بعرف إن شاء الله بكرا بروح عالشغل كيف الجو اليوم",
            &dhikrs,
            0.72,
        );
        assert!(casual.is_empty(), "Casual speech should not trigger: {casual:?}");
    }

    #[test]
    fn matches_phonetic_whisper_distortions_and_semantic_meaning() {
        let dhikrs = sample_dhikrs();
        for sample in [
            "أستوفي الله",
            "استغنم بله",
            "أستغفر",
            "استافر المستافر",
            "يا رب اغفر لي",
            "اللهم اغفر لي",
        ] {
            let hits = match_dhikrs(sample, &dhikrs, 0.72);
            let astagh = hits.iter().find(|h| h.dhikr_id == 2).map(|h| h.count).unwrap_or(0);
            assert!(
                astagh >= 1,
                "Expected astaghfirullah hit for '{sample}', got {hits:?}"
            );
        }
    }

    #[test]
    fn matches_glued_rapid_continuous_tasbeeh_from_real_logs() {
        let mut dhikrs = sample_dhikrs();
        dhikrs[1].canonical_phrase = "أستغفر الله وأتوب إليه".into();
        dhikrs[1].aliases = vec!["استغفر الله".into(), "استغفر الله العظيم".into()];

        // Real rapid utterance from live session with glued "إليههستغفر" (6 repetitions)
        let glued_six = "أستغفر الله وأتوب إليههستغفر الله أتوب إليهه أستغفر الله وأ إليهه أستغفر الله وأت اله أستغفر الله وأته أستغفر الله وأتوب اله";
        let hits = match_dhikrs(glued_six, &dhikrs, 0.76);
        let astagh = hits.iter().find(|h| h.dhikr_id == 2).map(|h| h.count).unwrap_or(0);
        assert_eq!(
            astagh, 6,
            "Expected all 6 rapid repetitions in glued log, got {astagh} ({hits:?})"
        );

        // Real rapid utterance with glued "اللهتوب" (3 repetitions)
        let glued_three = "أ أستغفر الله أتوب إليه أستغفر اللهتوب إليه أستغفر الله";
        let hits3 = match_dhikrs(glued_three, &dhikrs, 0.76);
        let astagh3 = hits3.iter().find(|h| h.dhikr_id == 2).map(|h| h.count).unwrap_or(0);
        assert_eq!(
            astagh3, 3,
            "Expected all 3 rapid repetitions in glued log, got {astagh3} ({hits3:?})"
        );

        // Ensure casual Arabic with "والله" / "المستشفى" still produces zero false positives
        let casual = match_dhikrs("والله رحت عالمستشفى إن شاء الله بكرا منرجع", &dhikrs, 0.76);
        assert!(casual.is_empty(), "Casual speech triggered FP: {casual:?}");
    }

    fn words(text: &str) -> Vec<TimedWord> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| TimedWord { text: w.into(), start: i as f32 * 0.4, end: i as f32 * 0.4 + 0.3 })
            .collect()
    }

    #[test]
    fn spans_locate_every_repetition_in_order() {
        let spans = match_dhikr_spans(&words("سبحان الله أستغفر الله سبحان الله"), &sample_dhikrs(), 0.76);
        let ids: Vec<i64> = spans.iter().map(|s| s.dhikr_id).collect();
        assert_eq!(ids, vec![1, 2, 1]);
        assert!(spans.windows(2).all(|p| p[0].end <= p[1].start));
        assert!((spans[1].start - 0.8).abs() < 1e-4 && (spans[1].end - 1.5).abs() < 1e-4);
    }

    #[test]
    fn waits_only_when_a_longer_phrase_would_change_the_count() {
        let mut dhikrs = sample_dhikrs();
        // Same dhikr either way: count immediately.
        let same = match_dhikr_spans(&words("سبحان الله"), &dhikrs, 0.76);
        assert!(!same[0].may_extend);

        // A separate, longer dhikr starts the same way: wait for the next word.
        dhikrs[0].aliases.clear();
        dhikrs.push(DhikrItem {
            id: 9,
            key: "custom_1".into(),
            display_name: "سبحان الله وبحمده".into(),
            canonical_phrase: "سبحان الله وبحمده".into(),
            aliases: vec![],
            is_custom: true,
            is_enabled: true,
            created_at_utc: String::new(),
        });
        let open = match_dhikr_spans(&words("سبحان الله"), &dhikrs, 0.76);
        assert!(open[0].may_extend);
        let settled = match_dhikr_spans(&words("سبحان الله سبحان الله"), &dhikrs, 0.76);
        assert_eq!(settled.iter().map(|s| s.may_extend).collect::<Vec<_>>(), vec![false, true]);
    }

    #[test]
    fn untracked_dhikr_is_not_credited_to_a_similar_tracked_one() {
        // "لا حول ولا قوة إلا بالله" is not in the list; texts are from the user's live session.
        let mut dhikrs = sample_dhikrs();
        let tahlil = |text: &str, dhikrs: &[DhikrItem]| {
            let hits = match_dhikrs(text, dhikrs, 0.76);
            hits.iter().map(|h| h.count).sum::<i64>()
        };
        for text in [
            "لا حول ولا قوة إلا بالله",
            "ولا حول ولا قوة إلا بالله",
            "نعمقول لا حول ولا قوة إلا بالله",
            "ما شاء الله نروح لا حول ولا قوة إلا بالله",
            "لا حول ولا قوة إلا بالله العلي العظيم",
            "لا حول ولا قوة إلا بالله لا حول ولا قوة إلا بالله",
            "حول ولا قوة إلا بالله",
            "ولا قوة إلا بالله",
        ] {
            assert_eq!(tahlil(text, &dhikrs), 0, "{text}");
        }
        assert_eq!(tahlil("قول لا حول ولا قوة إلا بالله واد لا إله إلا الله", &dhikrs), 1);
        assert_eq!(tahlil(&"لا إله إلا الله ".repeat(5), &dhikrs), 5);

        // Once tracked, it counts as itself.
        dhikrs.push(DhikrItem {
            id: 8,
            key: "hawqala".into(),
            display_name: "لا حول ولا قوة إلا بالله".into(),
            canonical_phrase: "لا حول ولا قوة إلا بالله".into(),
            ..dhikrs[0].clone()
        });
        let hits = match_dhikrs(&"لا حول ولا قوة إلا بالله ".repeat(3), &dhikrs, 0.76);
        assert_eq!(hits.iter().map(|h| (h.dhikr_id, h.count)).collect::<Vec<_>>(), vec![(8, 3)]);
    }

    #[test]
    fn soft_sentences_are_not_taken_for_tahlil() {
        let dhikrs = sample_dhikrs();
        for text in [
            "إنا لله وإنا إليه راجعون",
            "إنا لله إن إليه راجعون",
            "حسبي الله ونعم الوكيل",
            "لا والله العظيم",
            "الأمر كله لله",
            "إلى الله المشتكى",
            "هو الله أحد الله الصمد",
            "أهلا وسهلا والله",
        ] {
            let hits = match_dhikrs(text, &dhikrs, 0.76);
            assert!(hits.is_empty(), "{text}: {hits:?}");
        }
        let hits = match_dhikrs(&"إله إلا الله ".repeat(4), &dhikrs, 0.76);
        assert_eq!(hits[0].count, 4, "swallowed opening word");
    }

    #[test]
    fn untracked_built_in_dhikr_is_offered_by_name() {
        let dhikrs = sample_dhikrs();
        let offer = |text: &str| find_untracked_dhikr(text, &dhikrs);
        assert_eq!(
            offer("لا حول ولا قوة إلا بالله").as_deref(),
            Some("لا حول ولا قوة إلا بالله العلي العظيم")
        );
        assert_eq!(offer("لا إله إلا الله"), None, "already tracked");
        assert_eq!(offer("إنا لله وإنا إليه راجعون"), None);
        assert_eq!(offer("والله ما بعرف إن شاء الله بكرا"), None);
    }

    #[test]
    fn untracked_parts_do_not_break_a_longer_tracked_phrase() {
        let long = "سبحان الله وبحمده سبحان الله العظيم";
        let mut dhikrs = sample_dhikrs()[..1].to_vec();
        dhikrs[0].key = "custom_1".into();
        dhikrs[0].canonical_phrase = long.into();
        dhikrs[0].aliases.clear();
        let hits = match_dhikrs(&format!("{long} {long}"), &dhikrs, 0.76);
        assert_eq!(hits[0].count, 2);
    }

    #[test]
    fn longer_phrases_do_not_swallow_fast_repetitions() {
        let mut dhikrs = sample_dhikrs();
        dhikrs[1].aliases = vec!["أستغفر الله وأتوب إليه".into(), "أستغفر الله العظيم وأتوب إليه".into()];
        let count = |text: &str| match_dhikrs(text, &dhikrs, 0.76).iter().map(|h| h.count).sum::<i64>();
        for n in 1..=12 {
            assert_eq!(count(&"أستغفر الله ".repeat(n)), n as i64, "{n} plain repetitions");
        }
        assert_eq!(count("أستغفر الله وأتوب إليه أستغفر الله وأتوب إليه"), 2);
        assert_eq!(count("أستغفر الله أستغفر الله العظيم وأتوب إليه أستغفر الله"), 3);
        assert_eq!(count("لا إله إلا الله وحده لا شريك له لا إله إلا الله"), 2);
    }

    #[test]
    fn tahlil_complete_matches_full_phrase_and_ignores_short_tahlil() {
        let full = "لا إله إلا الله وحده لا شريك له له الملك وله الحمد وهو على كل شيء قدير";
        let dhikrs = vec![DhikrItem {
            id: 10,
            key: "tahlil_complete".into(),
            display_name: full.into(),
            canonical_phrase: full.into(),
            aliases: vec![],
            is_custom: false,
            is_enabled: true,
            created_at_utc: String::new(),
        }];

        let once = match_dhikrs(full, &dhikrs, 0.76);
        assert_eq!(once.iter().map(|h| (h.dhikr_id, h.count)).collect::<Vec<_>>(), vec![(10, 1)]);

        let twice = match_dhikrs(&format!("{full} {full}"), &dhikrs, 0.76);
        assert_eq!(twice.iter().map(|h| (h.dhikr_id, h.count)).collect::<Vec<_>>(), vec![(10, 2)]);

        // Tolerates up to 2 ASR word merges/splits in the 14-word phrase.
        let split_merged = "لا اله الا الله وحده لا شريك له لهالملك وله الحمد وهو على كل شيئ قد ير";
        let tolerant = match_dhikrs(split_merged, &dhikrs, 0.76);
        assert_eq!(tolerant.iter().map(|h| (h.dhikr_id, h.count)).collect::<Vec<_>>(), vec![(10, 1)]);

        let short = match_dhikrs("لا إله إلا الله", &dhikrs, 0.76);
        assert!(short.is_empty(), "Short tahlil must not count as full tahlil: {short:?}");
    }
}
