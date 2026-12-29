//! The dhikrs a daily wird usually consists of. New users start with all of them, 100 a day each.

use super::matcher::normalize_arabic;
use super::DhikrVirtue;

pub struct DailyDhikr {
    pub key: &'static str,
    pub phrase: &'static str,
    pub aliases: &'static [&'static str],
    pub virtue_summary: &'static str,
    pub virtue_hadith: &'static str,
    pub virtue_source: &'static str,
}

impl DailyDhikr {
    pub fn virtue(&self) -> DhikrVirtue {
        DhikrVirtue {
            summary: self.virtue_summary.to_string(),
            hadith: self.virtue_hadith.to_string(),
            source: self.virtue_source.to_string(),
        }
    }
}

pub const DEFAULT_DAILY_TARGET: i64 = 100;

pub const DAILY_DHIKRS: &[DailyDhikr] = &[
    DailyDhikr {
        key: "astaghfirullah",
        phrase: "أستغفر الله وأتوب إليه",
        aliases: &[
            "أستغفر الله",
            "أستغفر الله العظيم",
            "أستغفر الله العظيم وأتوب إليه",
        ],
        virtue_summary: "سُنّة نبوية يومية مئة مرة، فيها تجديد للتوبة ومحو للذنوب وانشراح للصدر.",
        virtue_hadith: "«يا أيها الناس توبوا إلى الله، فإني أتوب في اليوم إليه مائة مرة»، وفي البخاري: «والله إني لأستغفر الله وأتوب إليه في اليوم أكثر من سبعين مرة».",
        virtue_source: "صحيح مسلم (2702) وصحيح البخاري (6307)",
    },
    DailyDhikr {
        key: "subhanallah_wabihamdihi",
        phrase: "سبحان الله وبحمده",
        aliases: &["سبحان الله وبحمده سبحان الله العظيم"],
        virtue_summary: "من قالها في يوم مئة مرة حُطّت خطاياه وإن كانت مثل زبد البحر.",
        virtue_hadith: "«من قال: سبحان الله وبحمده في يوم مائة مرة، حُطَّت خطاياه وإن كانت مثل زبد البحر».",
        virtue_source: "متفق عليه: البخاري (6405) ومسلم (2691)",
    },
    DailyDhikr {
        key: "hawqala",
        phrase: "لا حول ولا قوة إلا بالله العلي العظيم",
        aliases: &["لا حول ولا قوة إلا بالله"],
        virtue_summary: "كنز من كنوز الجنة، وباب من أبوابها، واستعانة وتفويض تام لله وحده.",
        virtue_hadith: "«ألا أعلمك كلمة هي كنز من كنوز الجنة؟ لا حول ولا قوة إلا بالله».",
        virtue_source: "متفق عليه: البخاري (6384) ومسلم (2704)",
    },
    DailyDhikr {
        key: "tahlil_complete",
        phrase: "لا إله إلا الله وحده لا شريك له له الملك وله الحمد وهو على كل شيء قدير",
        aliases: &[
            "لا إله إلا الله وحده لا شريك له له الملك وله الحمد يحيي ويميت وهو على كل شيء قدير",
        ],
        virtue_summary: "مئة مرة يومياً تعدل عتق عشر رقاب، وتُكتب مئة حسنة وتُمحى مئة سيئة، وتكون حرزاً من الشيطان حتى يمسي.",
        virtue_hadith: "«من قال: لا إله إلا الله وحده لا شريك له، له الملك وله الحمد، وهو على كل شيء قدير، في يوم مائة مرة؛ كانت له عدل عشر رقاب، وكُتبت له مئة حسنة، ومُحيت عنه مئة سيئة، وكانت له حرزاً من الشيطان يومه ذلك حتى يمسي، ولم يأتِ أحد بأفضل مما جاء به إلا أحد عمل أكثر من ذلك».",
        virtue_source: "متفق عليه: البخاري (3293) ومسلم (2691)",
    },
    DailyDhikr {
        key: "salat_ala_nabi",
        phrase: "اللهم صل وسلم على نبينا محمد",
        aliases: &[
            "اللهم صل على سيدنا محمد",
            "اللهم صل على سيدنا محمد وعلى آله وصحبه وسلم",
            "اللهم صل على محمد وعلى آله وصحبه وسلم",
            "صلى الله على سيدنا محمد",
            "صلى الله عليه وسلم",
            "اللهم صل على محمد",
        ],
        virtue_summary: "بكل صلاة واحدة يصلي الله عليك عشراً، وتُكفى بها الهموم ويُغفر الذنب، وأكثر الناس صلاةً عليه أولاهم به يوم القيامة.",
        virtue_hadith: "«من صلى عليّ صلاة صلى الله عليه بها عشراً».",
        virtue_source: "صحيح مسلم (408)",
    },
];

/// Known to the matcher with their usual variants when a user types them, but never suggested.
pub const OTHER_DHIKRS: &[DailyDhikr] = &[
    DailyDhikr {
        key: "la_ilaha_illa_allah",
        phrase: "لا إله إلا الله",
        aliases: &[
            "لا إله إلا الله وحده لا شريك له",
            "لا إله إلا الله محمد رسول الله",
        ],
        virtue_summary: "أفضل الذكر وأعظم كلمة التوحيد.",
        virtue_hadith: "«أفضل الذكر: لا إله إلا الله، وأفضل الدعاء: الحمد لله».",
        virtue_source: "سنن الترمذي (3383) — صححه الألباني",
    },
    DailyDhikr {
        key: "subhanallah",
        phrase: "سبحان الله",
        aliases: &["سبحان الله العظيم"],
        virtue_summary: "من أحب الكلام إلى الله، وأحبّ إلى النبي ﷺ مما طلعت عليه الشمس.",
        virtue_hadith: "«أحب الكلام إلى الله أربع: سبحان الله، والحمد لله، ولا إله إلا الله، والله أكبر».",
        virtue_source: "صحيح مسلم (2137)",
    },
    DailyDhikr {
        key: "alhamdulillah",
        phrase: "الحمد لله",
        aliases: &["الحمد لله رب العالمين", "الحمد لله على كل حال"],
        virtue_summary: "أفضل الدعاء ومن أحب الكلام إلى الله، تملأ الميزان.",
        virtue_hadith: "«أفضل الذكر: لا إله إلا الله، وأفضل الدعاء: الحمد لله».",
        virtue_source: "سنن الترمذي (3383) وصحيح مسلم (2137)",
    },
    DailyDhikr {
        key: "allahuakbar",
        phrase: "الله أكبر",
        aliases: &["الله أكبر كبيرا"],
        virtue_summary: "من أحب الكلام إلى الله، وأحبّ إلى النبي ﷺ مما طلعت عليه الشمس.",
        virtue_hadith: "«لأن أقول: سبحان الله، والحمد لله، ولا إله إلا الله، والله أكبر؛ أحبّ إليّ مما طلعت عليه الشمس».",
        virtue_source: "صحيح مسلم (2695)",
    },
];

/// Looks up authentic virtue details by built-in key first, then by normalized Arabic phrase or alias
/// so custom entries added before a version update also receive their matching virtue.
pub fn lookup_virtue(
    dhikr_key: &str,
    canonical_phrase: &str,
    display_name: &str,
) -> Option<DhikrVirtue> {
    let all = || DAILY_DHIKRS.iter().chain(OTHER_DHIKRS);
    if let Some(entry) = all().find(|d| d.key == dhikr_key) {
        return Some(entry.virtue());
    }

    let norm_canonical = normalize_arabic(canonical_phrase);
    let norm_display = normalize_arabic(display_name);
    let matches = |text: &str| {
        let norm = normalize_arabic(text);
        !norm.is_empty() && (norm == norm_canonical || norm == norm_display)
    };

    all()
        .find(|d| matches(d.phrase))
        .or_else(|| all().find(|d| d.aliases.iter().any(|alias| matches(alias))))
        .map(DailyDhikr::virtue)
}
