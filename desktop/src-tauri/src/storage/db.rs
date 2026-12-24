use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::matcher::normalize_arabic;
use crate::domain::{
    AppSettings, CelebrationPayload, ChartBucket, DailyPoint, DashboardSnapshot, DhikrItem,
    DhikrPeriodStat, DhikrPrototype, DhikrSummary, ReminderPayload, StatsReport, UserVoiceProfile,
    WirdProgress,
};

#[derive(Clone)]
pub struct Database {
    path: PathBuf,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let db = Self {
            path: path.to_path_buf(),
        };
        db.ensure_schema()?;
        db.seed_defaults()?;
        Ok(db)
    }

    fn connect(&self) -> Result<Connection> {
        let conn = Connection::open(&self.path)
            .with_context(|| format!("Failed to open SQLite DB at {}", self.path.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(conn)
    }

    fn ensure_schema(&self) -> Result<()> {
        let conn = self.connect()?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS dhikrs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                dhikr_key TEXT NOT NULL UNIQUE,
                display_name TEXT NOT NULL,
                canonical_phrase TEXT NOT NULL,
                aliases_json TEXT NOT NULL DEFAULT '[]',
                is_custom INTEGER NOT NULL DEFAULT 0,
                is_enabled INTEGER NOT NULL DEFAULT 1,
                created_at_utc TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS wird_goals (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                dhikr_id INTEGER NOT NULL,
                dhikr_name TEXT NOT NULL,
                daily_target INTEGER NOT NULL,
                target_days INTEGER NOT NULL,
                start_date TEXT NOT NULL,
                is_active INTEGER NOT NULL DEFAULT 1,
                celebration_enabled INTEGER NOT NULL DEFAULT 1,
                last_celebrated_date TEXT NULL,
                FOREIGN KEY (dhikr_id) REFERENCES dhikrs(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS tasbeeh_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                dhikr_id INTEGER NOT NULL,
                count INTEGER NOT NULL,
                source INTEGER NOT NULL,
                raw_transcript TEXT NOT NULL DEFAULT '',
                speaker_similarity REAL NOT NULL DEFAULT 1.0,
                created_at_utc TEXT NOT NULL,
                FOREIGN KEY (dhikr_id) REFERENCES dhikrs(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_tasbeeh_logs_created ON tasbeeh_logs(created_at_utc);
            CREATE INDEX IF NOT EXISTS idx_tasbeeh_logs_dhikr ON tasbeeh_logs(dhikr_id, created_at_utc);

            CREATE TABLE IF NOT EXISTS voice_profiles (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                display_name TEXT NOT NULL,
                embedding_json TEXT NOT NULL,
                sample_count INTEGER NOT NULL,
                updated_at_utc TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                settings_json TEXT NOT NULL,
                updated_at_utc TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS dhikr_prototypes (
                dhikr_id INTEGER PRIMARY KEY,
                embedding_json TEXT NOT NULL,
                sample_count INTEGER NOT NULL,
                updated_at_utc TEXT NOT NULL,
                FOREIGN KEY (dhikr_id) REFERENCES dhikrs(id) ON DELETE CASCADE
            );
            "#,
        )?;
        Ok(())
    }

    fn seed_defaults(&self) -> Result<()> {
        let conn = self.connect()?;
        let existing_count: i64 = conn.query_row("SELECT COUNT(*) FROM dhikrs;", [], |r| r.get(0))?;
        let now = Utc::now().to_rfc3339();
        let today = Local::now().format("%Y-%m-%d").to_string();

        // All 7 built-in core Adhkar (always preserved in DB even if removed from active daily Wirds)
        let core_dhikrs: &[(&str, &str, &str, &[&str], bool, i64)] = &[
            (
                "astaghfirullah",
                "أستغفر الله وأتوب إليه",
                "أستغفر الله وأتوب إليه",
                &[
                    "أستغفر الله",
                    "استغفر الله العظيم",
                    "أستغفر الله وأتوب إليه",
                    "أستغفر الله العظيم وأتوب إليه",
                ],
                true,
                100,
            ),
            (
                "salat_ala_nabi",
                "اللهم صل على سيدنا محمد",
                "اللهم صل على سيدنا محمد",
                &[
                    "اللهم صل وسلم على نبينا محمد",
                    "اللهم صل على سيدنا محمد وعلى آله وصحبه وسلم",
                    "اللهم صل على محمد وعلى آله وصحبه وسلم",
                    "صلى الله على سيدنا محمد",
                    "صلى الله عليه وسلم",
                    "اللهم صل على محمد",
                ],
                true,
                100,
            ),
            (
                "la_ilaha_illa_allah",
                "لا إله إلا الله",
                "لا إله إلا الله",
                &[
                    "لا اله الا الله وحده لا شريك له",
                    "لا إله إلا الله محمد رسول الله",
                ],
                true,
                33,
            ),
            (
                "subhanallah",
                "سبحان الله",
                "سبحان الله",
                &[
                    "سبحان الله وبحمده",
                    "سبحان الله العظيم",
                    "سبحان الله وبحمده سبحان الله العظيم",
                ],
                false,
                33,
            ),
            (
                "alhamdulillah",
                "الحمد لله",
                "الحمد لله",
                &[
                    "الحمد لله رب العالمين",
                    "الحمد لله على كل حال",
                ],
                false,
                33,
            ),
            (
                "allahuakbar",
                "الله أكبر",
                "الله أكبر",
                &["الله اكبر كبيرا"],
                false,
                33,
            ),
            (
                "hawqala",
                "لا حول ولا قوة إلا بالله",
                "لا حول ولا قوة إلا بالله",
                &[
                    "لا حول ولا قوة إلا بالله العلي العظيم",
                    "لا حول ولا قوة الا بالله",
                ],
                false,
                100,
            ),
        ];

        for &(key, name, phrase, aliases, is_default_wird, target) in core_dhikrs {
            let aliases_json = serde_json::to_string(aliases)?;
            conn.execute(
                "INSERT OR IGNORE INTO dhikrs (dhikr_key, display_name, canonical_phrase, aliases_json, is_custom, is_enabled, created_at_utc)
                 VALUES (?1, ?2, ?3, ?4, 0, 1, ?5);",
                params![key, name, phrase, aliases_json, now],
            )?;

            if existing_count == 0 && is_default_wird {
                let dhikr_id: i64 = conn.query_row(
                    "SELECT id FROM dhikrs WHERE dhikr_key = ?1;",
                    [key],
                    |r| r.get(0),
                )?;
                conn.execute(
                    "INSERT INTO wird_goals (dhikr_id, dhikr_name, daily_target, target_days, start_date, is_active, celebration_enabled)
                     VALUES (?1, ?2, ?3, 0, ?4, 1, 1);",
                    params![dhikr_id, name, target, today],
                )?;
            }
        }

        Ok(())
    }

    pub fn get_all_dhikrs(&self) -> Result<Vec<DhikrItem>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT id, dhikr_key, display_name, canonical_phrase, aliases_json, is_custom, is_enabled, created_at_utc
             FROM dhikrs ORDER BY is_custom ASC, id ASC;",
        )?;
        let rows = stmt.query_map([], |r| {
            let aliases_raw: String = r.get(4)?;
            let aliases: Vec<String> = serde_json::from_str(&aliases_raw).unwrap_or_default();
            Ok(DhikrItem {
                id: r.get(0)?,
                key: r.get(1)?,
                display_name: r.get(2)?,
                canonical_phrase: r.get(3)?,
                aliases,
                is_custom: r.get::<_, i64>(5)? == 1,
                is_enabled: r.get::<_, i64>(6)? == 1,
                created_at_utc: r.get(7)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Returns only the Dhikr items linked to currently active daily Wirds
    /// so live voice recognition matches strictly what appears on the Live Tasbeeh page.
    pub fn get_active_wird_dhikrs(&self) -> Result<Vec<DhikrItem>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT DISTINCT d.id, d.dhikr_key, d.display_name, d.canonical_phrase, d.aliases_json, d.is_custom, d.is_enabled, d.created_at_utc
             FROM dhikrs d
             INNER JOIN wird_goals w ON w.dhikr_id = d.id AND w.is_active = 1
             WHERE d.is_enabled = 1
             ORDER BY w.id ASC;",
        )?;
        let rows = stmt.query_map([], |r| {
            let aliases_raw: String = r.get(4)?;
            let aliases: Vec<String> = serde_json::from_str(&aliases_raw).unwrap_or_default();
            Ok(DhikrItem {
                id: r.get(0)?,
                key: r.get(1)?,
                display_name: r.get(2)?,
                canonical_phrase: r.get(3)?,
                aliases,
                is_custom: r.get::<_, i64>(5)? == 1,
                is_enabled: r.get::<_, i64>(6)? == 1,
                created_at_utc: r.get(7)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn record_tasbeeh(
        &self,
        dhikr_id: i64,
        count: i64,
        source: i32,
        transcript: &str,
        speaker_sim: f32,
        celebrations_globally_enabled: bool,
    ) -> Result<Option<CelebrationPayload>> {
        let conn = self.connect()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO tasbeeh_logs (dhikr_id, count, source, raw_transcript, speaker_similarity, created_at_utc)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6);",
            params![dhikr_id, count, source, transcript, speaker_sim as f64, now],
        )?;

        if !celebrations_globally_enabled {
            return Ok(None);
        }

        let today_str = Local::now().format("%Y-%m-%d").to_string();
        let today_start_utc = local_day_start_utc(0);
        let today_count: i64 = conn.query_row(
            "SELECT COALESCE(SUM(count), 0) FROM tasbeeh_logs WHERE dhikr_id = ?1 AND created_at_utc >= ?2;",
            params![dhikr_id, today_start_utc],
            |r| r.get(0),
        )?;

        let goal: Option<(i64, String, i64, i64, Option<String>)> = conn
            .query_row(
                "SELECT id, dhikr_name, daily_target, celebration_enabled, last_celebrated_date
                 FROM wird_goals WHERE dhikr_id = ?1 AND is_active = 1 LIMIT 1;",
                [dhikr_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;

        if let Some((goal_id, dhikr_name, daily_target, cel_enabled, last_cel)) = goal {
            if cel_enabled == 1
                && today_count >= daily_target
                && last_cel.as_deref() != Some(today_str.as_str())
            {
                conn.execute(
                    "UPDATE wird_goals SET last_celebrated_date = ?1 WHERE id = ?2;",
                    params![today_str, goal_id],
                )?;
                let all_wirds_completed = self
                    .get_dashboard_snapshot()
                    .map(|snap| !snap.wirds.is_empty() && snap.wirds.iter().all(|w| w.is_completed_today))
                    .unwrap_or(false);
                return Ok(Some(CelebrationPayload {
                    dhikr_name,
                    daily_target,
                    all_wirds_completed,
                }));
            }
        }

        Ok(None)
    }

    pub fn undo_recent_tasbeeh(&self, dhikr_id: i64, mut amount: i64) -> Result<()> {
        if amount <= 0 {
            return Ok(());
        }
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT id, count FROM tasbeeh_logs WHERE dhikr_id = ?1 ORDER BY id DESC LIMIT 10;",
        )?;
        let rows: Vec<(i64, i64)> = stmt
            .query_map([dhikr_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(Result::ok)
            .collect();
        drop(stmt);

        for (log_id, row_count) in rows {
            if amount <= 0 {
                break;
            }
            if row_count <= amount {
                conn.execute("DELETE FROM tasbeeh_logs WHERE id = ?1;", [log_id])?;
                amount -= row_count;
            } else {
                conn.execute(
                    "UPDATE tasbeeh_logs SET count = ?1 WHERE id = ?2;",
                    params![row_count - amount, log_id],
                )?;
                amount = 0;
            }
        }
        Ok(())
    }

    pub fn get_dhikr_by_id(&self, dhikr_id: i64) -> Result<Option<DhikrItem>> {
        let conn = self.connect()?;
        let row = conn
            .query_row(
                "SELECT id, dhikr_key, display_name, canonical_phrase, aliases_json, is_custom, is_enabled, created_at_utc
                 FROM dhikrs WHERE id = ?1;",
                [dhikr_id],
                |r| {
                    let aliases_raw: String = r.get(4)?;
                    let aliases: Vec<String> = serde_json::from_str(&aliases_raw).unwrap_or_default();
                    Ok(DhikrItem {
                        id: r.get(0)?,
                        key: r.get(1)?,
                        display_name: r.get(2)?,
                        canonical_phrase: r.get(3)?,
                        aliases,
                        is_custom: r.get::<_, i64>(5)? == 1,
                        is_enabled: r.get::<_, i64>(6)? == 1,
                        created_at_utc: r.get(7)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn create_wird_goal(
        &self,
        phrase: &str,
        daily_target: i64,
        target_days: i64,
        celebration_enabled: bool,
    ) -> Result<()> {
        let conn = self.connect()?;
        let cleaned = phrase.trim();
        let norm_input = normalize_arabic(cleaned);
        let now = Utc::now().to_rfc3339();
        let today = Local::now().format("%Y-%m-%d").to_string();

        // Reuse an existing built-in/custom dhikr if the normalized Arabic matches canonical or alias
        let all_dhikrs = self.get_all_dhikrs()?;
        let existing = all_dhikrs.into_iter().find(|d| {
            normalize_arabic(&d.canonical_phrase) == norm_input
                || normalize_arabic(&d.display_name) == norm_input
                || d.aliases.iter().any(|a| normalize_arabic(a) == norm_input)
        });

        let dhikr_id = match existing {
            Some(mut d) => {
                // Preserve core built-in dhikr key & display while adding any new wording as an alias
                if !d.aliases.iter().any(|a| normalize_arabic(a) == norm_input)
                    && normalize_arabic(&d.canonical_phrase) != norm_input
                {
                    d.aliases.push(cleaned.to_string());
                }
                let aliases_json = serde_json::to_string(&d.aliases)?;
                conn.execute(
                    "UPDATE dhikrs SET aliases_json = ?1, is_enabled = 1 WHERE id = ?2;",
                    params![aliases_json, d.id],
                )?;
                d.id
            }
            None => {
                let key = format!("custom_{}", Utc::now().timestamp_millis());
                conn.execute(
                    "INSERT INTO dhikrs (dhikr_key, display_name, canonical_phrase, aliases_json, is_custom, is_enabled, created_at_utc)
                     VALUES (?1, ?2, ?2, '[]', 1, 1, ?3);",
                    params![key, cleaned, now],
                )?;
                conn.last_insert_rowid()
            }
        };

        let normalized_days = target_days.max(0); // 0 = unlimited / ongoing daily

        // If an active goal already exists for this dhikr, update its target cleanly instead of duplicating
        let existing_goal: Option<i64> = conn
            .query_row(
                "SELECT id FROM wird_goals WHERE dhikr_id = ?1 AND is_active = 1 LIMIT 1;",
                [dhikr_id],
                |r| r.get(0),
            )
            .optional()?;

        if let Some(goal_id) = existing_goal {
            conn.execute(
                "UPDATE wird_goals SET dhikr_name = ?1, daily_target = ?2, target_days = ?3, celebration_enabled = ?4 WHERE id = ?5;",
                params![
                    cleaned,
                    daily_target.max(1),
                    normalized_days,
                    i64::from(celebration_enabled),
                    goal_id
                ],
            )?;
        } else {
            conn.execute(
                "INSERT INTO wird_goals (dhikr_id, dhikr_name, daily_target, target_days, start_date, is_active, celebration_enabled)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6);",
                params![
                    dhikr_id,
                    cleaned,
                    daily_target.max(1),
                    normalized_days,
                    today,
                    i64::from(celebration_enabled)
                ],
            )?;
        }
        Ok(())
    }

    pub fn delete_wird_goal(&self, goal_id: i64) -> Result<()> {
        let conn = self.connect()?;
        conn.execute("DELETE FROM wird_goals WHERE id = ?1;", [goal_id])?;
        Ok(())
    }

    pub fn get_settings(&self) -> Result<AppSettings> {
        let conn = self.connect()?;
        let json: Option<String> = conn
            .query_row(
                "SELECT settings_json FROM app_settings WHERE id = 1;",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(raw) = json {
            if let Ok(parsed) = serde_json::from_str::<AppSettings>(&raw) {
                return Ok(parsed);
            }
        }
        Ok(AppSettings::default())
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let conn = self.connect()?;
        let raw = serde_json::to_string(settings)?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO app_settings (id, settings_json, updated_at_utc)
             VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET settings_json = excluded.settings_json, updated_at_utc = excluded.updated_at_utc;",
            params![raw, now],
        )?;
        Ok(())
    }

    pub fn get_voice_profile(&self) -> Result<Option<UserVoiceProfile>> {
        let conn = self.connect()?;
        let row: Option<(String, String, i64, String)> = conn
            .query_row(
                "SELECT display_name, embedding_json, sample_count, updated_at_utc FROM voice_profiles WHERE id = 1;",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;

        Ok(row.and_then(|(display_name, emb_json, sample_count, updated_at_utc)| {
            // Support both new multi-prototype object {"primary":[...],"prototypes":[[...],...]} and legacy Vec<f32>
            #[derive(serde::Deserialize)]
            struct StoredMulti {
                primary: Vec<f32>,
                #[serde(default)]
                prototypes: Vec<Vec<f32>>,
            }

            if let Ok(multi) = serde_json::from_str::<StoredMulti>(&emb_json) {
                if !multi.primary.is_empty() {
                    let protos = if multi.prototypes.is_empty() {
                        vec![multi.primary.clone()]
                    } else {
                        multi.prototypes
                    };
                    return Some(UserVoiceProfile {
                        display_name,
                        embedding: multi.primary,
                        prototypes: protos,
                        sample_count,
                        updated_at_utc,
                    });
                }
            }

            let embedding: Vec<f32> = serde_json::from_str(&emb_json).ok()?;
            if embedding.is_empty() {
                None
            } else {
                Some(UserVoiceProfile {
                    display_name,
                    prototypes: vec![embedding.clone()],
                    embedding,
                    sample_count,
                    updated_at_utc,
                })
            }
        }))
    }

    pub fn save_voice_profile(&self, profile: &UserVoiceProfile) -> Result<()> {
        let conn = self.connect()?;
        let payload = serde_json::json!({
            "primary": profile.embedding,
            "prototypes": profile.all_prototypes(),
        });
        let emb_json = serde_json::to_string(&payload)?;
        conn.execute(
            "INSERT INTO voice_profiles (id, display_name, embedding_json, sample_count, updated_at_utc)
             VALUES (1, ?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
               display_name = excluded.display_name,
               embedding_json = excluded.embedding_json,
               sample_count = excluded.sample_count,
               updated_at_utc = excluded.updated_at_utc;",
            params![
                profile.display_name,
                emb_json,
                profile.sample_count,
                profile.updated_at_utc
            ],
        )?;
        Ok(())
    }

    pub fn clear_voice_profile(&self) -> Result<()> {
        let conn = self.connect()?;
        conn.execute("DELETE FROM voice_profiles WHERE id = 1;", [])?;
        Ok(())
    }

    pub fn save_dhikr_prototype(&self, proto: &DhikrPrototype) -> Result<()> {
        let conn = self.connect()?;
        let emb_json = serde_json::to_string(&proto.embedding)?;
        conn.execute(
            "INSERT INTO dhikr_prototypes (dhikr_id, embedding_json, sample_count, updated_at_utc)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(dhikr_id) DO UPDATE SET
               embedding_json = excluded.embedding_json,
               sample_count = excluded.sample_count,
               updated_at_utc = excluded.updated_at_utc;",
            params![proto.dhikr_id, emb_json, proto.sample_count, proto.updated_at_utc],
        )?;
        Ok(())
    }

    pub fn clear_dhikr_prototype(&self, dhikr_id: i64) -> Result<()> {
        let conn = self.connect()?;
        conn.execute("DELETE FROM dhikr_prototypes WHERE dhikr_id = ?1;", [dhikr_id])?;
        Ok(())
    }

    pub fn get_all_dhikr_prototypes(&self) -> Result<HashMap<i64, DhikrPrototype>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT dhikr_id, embedding_json, sample_count, updated_at_utc FROM dhikr_prototypes;",
        )?;
        let mut map = HashMap::new();
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        for row in rows.flatten() {
            if let Ok(embedding) = serde_json::from_str::<Vec<f32>>(&row.1) {
                if !embedding.is_empty() {
                    map.insert(
                        row.0,
                        DhikrPrototype {
                            dhikr_id: row.0,
                            embedding,
                            sample_count: row.2,
                            updated_at_utc: row.3,
                        },
                    );
                }
            }
        }
        Ok(map)
    }

    pub fn get_dashboard_snapshot(&self) -> Result<DashboardSnapshot> {
        let conn = self.connect()?;
        let dhikrs = self.get_all_dhikrs()?;
        let prototypes = self.get_all_dhikr_prototypes().unwrap_or_default();
        let has_voice_profile = self.get_voice_profile()?.is_some();

        let today_start = local_day_start_utc(0);
        let week_start = local_day_start_utc(6);
        let month_start = local_day_start_utc(29);

        let today_map = query_counts_since(&conn, Some(&today_start))?;
        let week_map = query_counts_since(&conn, Some(&week_start))?;
        let month_map = query_counts_since(&conn, Some(&month_start))?;
        let all_map = query_counts_since(&conn, None)?;

        let mut today_total = 0i64;
        let mut week_total = 0i64;
        let mut month_total = 0i64;
        let mut all_time_total = 0i64;

        let mut summaries = Vec::with_capacity(dhikrs.len());
        for d in dhikrs {
            let t = *today_map.get(&d.id).unwrap_or(&0);
            let w = *week_map.get(&d.id).unwrap_or(&0);
            let m = *month_map.get(&d.id).unwrap_or(&0);
            let a = *all_map.get(&d.id).unwrap_or(&0);
            let proto_samples = prototypes.get(&d.id).map(|p| p.sample_count).unwrap_or(0);
            today_total += t;
            week_total += w;
            month_total += m;
            all_time_total += a;
            summaries.push(DhikrSummary {
                id: d.id,
                key: d.key,
                display_name: d.display_name,
                canonical_phrase: d.canonical_phrase,
                aliases: d.aliases,
                is_custom: d.is_custom,
                is_enabled: d.is_enabled,
                has_voice_prototype: proto_samples > 0,
                prototype_sample_count: proto_samples,
                today_count: t,
                week_count: w,
                month_count: m,
                all_time_count: a,
            });
        }

        // Load active wird goals
        let meta_by_id: HashMap<i64, (&str, &str, bool, i64)> = summaries
            .iter()
            .map(|d| {
                (
                    d.id,
                    (
                        d.key.as_str(),
                        d.canonical_phrase.as_str(),
                        d.is_custom,
                        d.prototype_sample_count,
                    ),
                )
            })
            .collect();

        let mut stmt = conn.prepare(
            "SELECT id, dhikr_id, dhikr_name, daily_target, target_days, start_date, celebration_enabled
             FROM wird_goals WHERE is_active = 1 ORDER BY id ASC;",
        )?;
        let today_local = Local::now().date_naive();
        let wirds: Vec<WirdProgress> = stmt
            .query_map([], |r| {
                let goal_id: i64 = r.get(0)?;
                let dhikr_id: i64 = r.get(1)?;
                let dhikr_name: String = r.get(2)?;
                let daily_target: i64 = r.get(3)?;
                let target_days: i64 = r.get(4)?;
                let start_date: String = r.get(5)?;
                let cel: i64 = r.get(6)?;
                let today_count = *today_map.get(&dhikr_id).unwrap_or(&0);
                let all_time_count = *all_map.get(&dhikr_id).unwrap_or(&0);
                let (dhikr_key, canonical_phrase, is_custom, proto_samples) = meta_by_id
                    .get(&dhikr_id)
                    .map(|&(k, p, c, ps)| (k.to_string(), p.to_string(), c, ps))
                    .unwrap_or_else(|| (String::new(), dhikr_name.clone(), true, 0));
                let pct = ((today_count as f64 / daily_target.max(1) as f64) * 100.0).min(100.0);
                let parsed_start = NaiveDate::parse_from_str(&start_date, "%Y-%m-%d").unwrap_or(today_local);
                let elapsed = (today_local - parsed_start).num_days().max(0) + 1;
                let days_elapsed = if target_days > 0 {
                    elapsed.min(target_days)
                } else {
                    elapsed
                };
                Ok(WirdProgress {
                    goal_id,
                    dhikr_id,
                    dhikr_key,
                    dhikr_name,
                    canonical_phrase,
                    is_custom,
                    has_voice_prototype: proto_samples > 0,
                    prototype_sample_count: proto_samples,
                    today_count,
                    all_time_count,
                    daily_target,
                    target_days,
                    days_elapsed,
                    progress_percent: pct,
                    is_completed_today: today_count >= daily_target,
                    celebration_enabled: cel == 1,
                })
            })?
            .filter_map(Result::ok)
            .collect();

        // Build 14-day daily history
        let mut daily_history = Vec::with_capacity(14);
        for offset in (0..14).rev() {
            let day_date = today_local - Duration::days(offset);
            let day_start = local_day_start_utc(offset);
            let day_end = local_day_start_utc(offset - 1);
            let cnt: i64 = conn.query_row(
                "SELECT COALESCE(SUM(count), 0) FROM tasbeeh_logs WHERE created_at_utc >= ?1 AND created_at_utc < ?2;",
                params![day_start, day_end],
                |r| r.get(0),
            )?;
            daily_history.push(DailyPoint {
                date: day_date.format("%Y-%m-%d").to_string(),
                label: day_date.format("%d/%m").to_string(),
                count: cnt,
            });
        }

        Ok(DashboardSnapshot {
            today_total,
            week_total,
            month_total,
            all_time_total,
            dhikrs: summaries,
            wirds,
            daily_history,
            has_voice_profile,
        })
    }

    /// Builds a smart reminder based on active incomplete daily wird goals.
    /// Cycles through unfinished wirds showing exact progress (e.g. 42/100);
    /// once all daily wirds are completed, rotates gently across all active dhikrs.
    pub fn build_smart_reminder(&self, rotation_index: usize) -> Result<Option<ReminderPayload>> {
        let snapshot = self.get_dashboard_snapshot()?;
        let incomplete: Vec<&WirdProgress> = snapshot
            .wirds
            .iter()
            .filter(|w| !w.is_completed_today)
            .collect();

        if !incomplete.is_empty() {
            let pick = incomplete[rotation_index % incomplete.len()];
            let phrase = snapshot
                .dhikrs
                .iter()
                .find(|d| d.id == pick.dhikr_id)
                .map(|d| d.canonical_phrase.clone())
                .unwrap_or_else(|| pick.dhikr_name.clone());
            let remaining = (pick.daily_target - pick.today_count).max(0);
            let subtitle = format!(
                "أنجزت {} من أصل {} اليوم — تبقّى {} لإتمام وردك",
                pick.today_count, pick.daily_target, remaining
            );
            return Ok(Some(ReminderPayload {
                dhikr_name: pick.dhikr_name.clone(),
                phrase,
                subtitle,
                today_count: Some(pick.today_count),
                daily_target: Some(pick.daily_target),
                remaining: Some(remaining),
                all_wirds_done: false,
            }));
        }

        if snapshot.dhikrs.is_empty() {
            return Ok(None);
        }

        let pick = &snapshot.dhikrs[rotation_index % snapshot.dhikrs.len()];
        Ok(Some(ReminderPayload {
            dhikr_name: pick.display_name.clone(),
            phrase: pick.canonical_phrase.clone(),
            subtitle: "أتممت أورادك اليوم بحمد الله — واصل الذكر الطيّب".to_string(),
            today_count: Some(pick.today_count),
            daily_target: None,
            remaining: None,
            all_wirds_done: true,
        }))
    }

    /// Computes dynamic statistics & chart series for:
    /// "today" (hourly), "week" (7 days), "month" (30 days), "year" (12 months),
    /// or "custom" (between start_date and end_date inclusive).
    pub fn get_stats_report(
        &self,
        period: &str,
        start_date_opt: Option<&str>,
        end_date_opt: Option<&str>,
    ) -> Result<StatsReport> {
        let conn = self.connect()?;
        let today = Local::now().date_naive();

        let (start_date, end_date, bucket_mode) = match period {
            "today" => (today, today, "hour"),
            "week" => (today - Duration::days(6), today, "day"),
            "month" => (today - Duration::days(29), today, "day"),
            "year" => {
                let first_month = shift_months(today, -11);
                let start = NaiveDate::from_ymd_opt(first_month.year(), first_month.month(), 1)
                    .unwrap_or(today - Duration::days(364));
                (start, today, "month")
            }
            "custom" => {
                let s = start_date_opt
                    .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
                    .unwrap_or(today - Duration::days(6));
                let e = end_date_opt
                    .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
                    .unwrap_or(today);
                let (s, e) = if s <= e { (s, e) } else { (e, s) };
                let span = (e - s).num_days();
                let mode = if span == 0 {
                    "hour"
                } else if span <= 45 {
                    "day"
                } else {
                    "month"
                };
                (s, e, mode)
            }
            _ => (today - Duration::days(6), today, "day"),
        };

        let range_start_utc = naive_date_start_utc(start_date);
        let range_end_utc = naive_date_start_utc(end_date + Duration::days(1));

        // Fetch logs in range once and aggregate in Rust with exact local timezone!
        let mut stmt = conn.prepare(
            "SELECT dhikr_id, count, created_at_utc
             FROM tasbeeh_logs
             WHERE created_at_utc >= ?1 AND created_at_utc < ?2;",
        )?;
        let logs: Vec<(i64, i64, String)> = stmt
            .query_map(params![range_start_utc, range_end_utc], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .filter_map(Result::ok)
            .collect();

        let mut bucket_totals: HashMap<String, i64> = HashMap::new();
        let mut period_by_dhikr: HashMap<i64, i64> = HashMap::new();
        let mut total_count = 0i64;

        for (dhikr_id, cnt, ts_str) in &logs {
            *period_by_dhikr.entry(*dhikr_id).or_insert(0) += *cnt;
            total_count += *cnt;

            if let Ok(dt_utc) = chrono::DateTime::parse_from_rfc3339(ts_str) {
                let dt_local = dt_utc.with_timezone(&Local);
                let key = match bucket_mode {
                    "hour" => format!("{:02}", dt_local.format("%H")),
                    "month" => dt_local.format("%Y-%m").to_string(),
                    _ => dt_local.format("%Y-%m-%d").to_string(),
                };
                *bucket_totals.entry(key).or_insert(0) += *cnt;
            }
        }

        // Build ordered continuous chart buckets
        let mut series = Vec::new();
        match bucket_mode {
            "hour" => {
                for h in 0..24 {
                    let key = format!("{h:02}");
                    let count = *bucket_totals.get(&key).unwrap_or(&0);
                    series.push(ChartBucket {
                        key: key.clone(),
                        label: format!("{h:02}:00"),
                        count,
                    });
                }
            }
            "month" => {
                let mut cur = NaiveDate::from_ymd_opt(start_date.year(), start_date.month(), 1)
                    .unwrap_or(start_date);
                let end_ym = (end_date.year(), end_date.month());
                while (cur.year(), cur.month()) <= end_ym {
                    let key = cur.format("%Y-%m").to_string();
                    let label = cur.format("%m/%y").to_string();
                    let count = *bucket_totals.get(&key).unwrap_or(&0);
                    series.push(ChartBucket { key, label, count });
                    cur = shift_months(cur, 1);
                }
            }
            _ => {
                let mut cur = start_date;
                while cur <= end_date {
                    let key = cur.format("%Y-%m-%d").to_string();
                    let label = cur.format("%d/%m").to_string();
                    let count = *bucket_totals.get(&key).unwrap_or(&0);
                    series.push(ChartBucket { key, label, count });
                    cur += Duration::days(1);
                }
            }
        }

        let dhikrs = self.get_all_dhikrs()?;
        let all_map = query_counts_since(&conn, None)?;
        let active_wird_ids: std::collections::HashSet<i64> = self
            .get_active_wird_dhikrs()?
            .into_iter()
            .map(|d| d.id)
            .collect();

        // Include every dhikr that is either in active wirds OR has counts in the chosen period/history
        let mut per_dhikr: Vec<DhikrPeriodStat> = dhikrs
            .into_iter()
            .filter_map(|d| {
                let p_cnt = *period_by_dhikr.get(&d.id).unwrap_or(&0);
                let a_cnt = *all_map.get(&d.id).unwrap_or(&0);
                if p_cnt > 0 || a_cnt > 0 || active_wird_ids.contains(&d.id) {
                    let share = if total_count > 0 {
                        (p_cnt as f64 / total_count as f64) * 100.0
                    } else {
                        0.0
                    };
                    Some(DhikrPeriodStat {
                        dhikr_id: d.id,
                        display_name: d.display_name,
                        is_custom: d.is_custom,
                        period_count: p_cnt,
                        share_percent: share,
                        all_time_count: a_cnt,
                    })
                } else {
                    None
                }
            })
            .collect();

        per_dhikr.sort_by(|a, b| {
            b.period_count
                .cmp(&a.period_count)
                .then_with(|| b.all_time_count.cmp(&a.all_time_count))
        });

        Ok(StatsReport {
            period: period.to_string(),
            start_date: start_date.format("%Y-%m-%d").to_string(),
            end_date: end_date.format("%Y-%m-%d").to_string(),
            total_count,
            series,
            per_dhikr,
        })
    }
}

fn naive_date_start_utc(date: NaiveDate) -> String {
    let naive_dt = date.and_hms_opt(0, 0, 0).unwrap();
    let local_dt = Local
        .from_local_datetime(&naive_dt)
        .earliest()
        .unwrap_or_else(Local::now);
    local_dt.with_timezone(&Utc).to_rfc3339()
}

fn shift_months(date: NaiveDate, delta_months: i32) -> NaiveDate {
    let total = date.year() * 12 + (date.month() as i32 - 1) + delta_months;
    let y = total.div_euclid(12);
    let m = (total.rem_euclid(12) + 1) as u32;
    NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(date)
}

fn local_day_start_utc(days_ago: i64) -> String {
    let target_date = Local::now().date_naive() - Duration::days(days_ago);
    let local_midnight = target_date
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_local_timezone(Local)
        .earliest()
        .unwrap_or_else(Local::now);
    local_midnight.with_timezone(&Utc).to_rfc3339()
}

fn query_counts_since(conn: &Connection, since_utc: Option<&str>) -> Result<HashMap<i64, i64>> {
    let mut map = HashMap::new();
    if let Some(since) = since_utc {
        let mut stmt = conn.prepare(
            "SELECT dhikr_id, COALESCE(SUM(count), 0) FROM tasbeeh_logs WHERE created_at_utc >= ?1 GROUP BY dhikr_id;",
        )?;
        let rows = stmt.query_map([since], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows.flatten() {
            map.insert(row.0, row.1);
        }
    } else {
        let mut stmt = conn.prepare(
            "SELECT dhikr_id, COALESCE(SUM(count), 0) FROM tasbeeh_logs GROUP BY dhikr_id;",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows.flatten() {
            map.insert(row.0, row.1);
        }
    }
    Ok(map)
}
