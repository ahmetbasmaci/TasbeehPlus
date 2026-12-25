//! The dhikrs a daily wird usually consists of. New users start with all of them, 100 a day each.

pub struct DailyDhikr {
    pub key: &'static str,
    pub phrase: &'static str,
    pub aliases: &'static [&'static str],
}

pub const DEFAULT_DAILY_TARGET: i64 = 100;

pub const DAILY_DHIKRS: &[DailyDhikr] = &[
    DailyDhikr {
        key: "salat_ala_nabi",
        phrase: "اللهم صل على سيدنا محمد",
        aliases: &[
            "اللهم صل وسلم على نبينا محمد",
            "اللهم صل على سيدنا محمد وعلى آله وصحبه وسلم",
            "اللهم صل على محمد وعلى آله وصحبه وسلم",
            "صلى الله على سيدنا محمد",
            "صلى الله عليه وسلم",
            "اللهم صل على محمد",
        ],
    },
    DailyDhikr {
        key: "astaghfirullah",
        phrase: "أستغفر الله وأتوب إليه",
        aliases: &["أستغفر الله", "أستغفر الله العظيم", "أستغفر الله العظيم وأتوب إليه"],
    },
    DailyDhikr {
        key: "la_ilaha_illa_allah",
        phrase: "لا إله إلا الله",
        aliases: &["لا إله إلا الله وحده لا شريك له", "لا إله إلا الله محمد رسول الله"],
    },
    DailyDhikr {
        key: "subhanallah_wabihamdihi",
        phrase: "سبحان الله وبحمده",
        aliases: &["سبحان الله وبحمده سبحان الله العظيم"],
    },
    DailyDhikr {
        key: "hawqala",
        phrase: "لا حول ولا قوة إلا بالله",
        aliases: &["لا حول ولا قوة إلا بالله العلي العظيم"],
    },
];

/// Known to the matcher with their usual variants when a user types them, but never suggested.
pub const OTHER_DHIKRS: &[DailyDhikr] = &[
    DailyDhikr { key: "subhanallah", phrase: "سبحان الله", aliases: &["سبحان الله العظيم"] },
    DailyDhikr {
        key: "alhamdulillah",
        phrase: "الحمد لله",
        aliases: &["الحمد لله رب العالمين", "الحمد لله على كل حال"],
    },
    DailyDhikr { key: "allahuakbar", phrase: "الله أكبر", aliases: &["الله أكبر كبيرا"] },
];
