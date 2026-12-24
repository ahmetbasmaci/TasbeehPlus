use std::collections::{HashMap, HashSet};

use super::{DhikrHit, DhikrItem};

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
        ],
        "subhanallah" => &[
            "سبحان الله",
            "سبحان الله وبحمده",
            "سبحان الله العظيم",
            "سبحان ربي العظيم",
            "سبحان ربي الاعلى",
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
    dhikr: &'a DhikrItem,
    normalized: String,
    skeleton: String,
    tokens: Vec<String>,
    is_single_word_root: bool,
}

/// Hybrid Arabic Phonetic + Consonant-Skeleton + Semantic Meaning Dhikr Matcher.
/// Runs in < 0.5ms in Rust with zero external dependencies.
pub fn match_dhikrs(
    raw_transcript: &str,
    active_dhikrs: &[DhikrItem],
    similarity_threshold: f32,
) -> Vec<DhikrHit> {
    let raw_tokens = tokenize_arabic(raw_transcript);
    if raw_tokens.is_empty() || active_dhikrs.is_empty() {
        return Vec::new();
    }
    let input_tokens = deglue_arabic_tokens(raw_tokens, active_dhikrs);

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

        for norm in seen {
            let tokens: Vec<String> = norm.split_whitespace().map(ToOwned::to_owned).collect();
            if !tokens.is_empty() {
                let is_single_word_root = tokens.len() == 1;
                let skeleton = consonant_skeleton(&norm);
                patterns.push(CompiledPattern {
                    dhikr: item,
                    normalized: norm,
                    skeleton,
                    tokens,
                    is_single_word_root,
                });
            }
        }
    }

    patterns.sort_by(|a, b| {
        b.tokens
            .len()
            .cmp(&a.tokens.len())
            .then_with(|| b.normalized.chars().count().cmp(&a.normalized.chars().count()))
    });

    let mut consumed = vec![false; input_tokens.len()];
    let mut hits_by_id: HashMap<i64, DhikrHit> = HashMap::new();

    for pattern in &patterns {
        let p_len = pattern.tokens.len();
        let min_win = p_len.saturating_sub(1).max(1);
        let max_win = p_len + 1;
        let candidate_windows: Vec<usize> = if p_len == 1 {
            vec![1]
        } else {
            let mut w = vec![p_len];
            if min_win != p_len {
                w.push(min_win);
            }
            w.push(max_win);
            w
        };

        let mut i = 0;
        while i < input_tokens.len() {
            if consumed[i] {
                i += 1;
                continue;
            }

            let mut best_score = 0.0f32;
            let mut best_win = 0usize;

            for &win_len in &candidate_windows {
                if i + win_len > input_tokens.len() {
                    continue;
                }
                if consumed[i..i + win_len].iter().any(|&c| c) {
                    continue;
                }
                let window_slice = &input_tokens[i..i + win_len];
                let window_text = window_slice.join(" ");
                if is_casual_filler_window(&window_text) && pattern.normalized != window_text {
                    continue;
                }
                let score = compute_hybrid_similarity(
                    &window_text,
                    &pattern.normalized,
                    &pattern.skeleton,
                    window_slice,
                    &pattern.tokens,
                );
                if score > best_score {
                    best_score = score;
                    best_win = win_len;
                }
            }

            let effective_threshold = if pattern.is_single_word_root {
                similarity_threshold.max(0.82)
            } else {
                similarity_threshold
            };

            if best_score >= effective_threshold && best_win > 0 {
                for flag in &mut consumed[i..i + best_win] {
                    *flag = true;
                }
                let matched = input_tokens[i..i + best_win].join(" ");
                hits_by_id
                    .entry(pattern.dhikr.id)
                    .and_modify(|h| {
                        h.count += 1;
                        if best_score > h.confidence {
                            h.confidence = best_score;
                        }
                        h.matched_text = matched.clone();
                    })
                    .or_insert_with(|| DhikrHit {
                        dhikr_id: pattern.dhikr.id,
                        display_name: pattern.dhikr.display_name.clone(),
                        count: 1,
                        confidence: best_score,
                        matched_text: matched,
                    });
                i += best_win;
            } else {
                i += 1;
            }
        }
    }

    hits_by_id.into_values().collect()
}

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
    // Guard 3: +1 token window only when Whisper split one word, never when swallowing an adjacent word
    if window_tokens.len() > pattern_tokens.len()
        && clean_window.chars().count() > pattern_text.chars().count() + 2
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
}
