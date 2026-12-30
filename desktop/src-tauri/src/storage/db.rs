use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone, Timelike, Utc};
use parking_lot::{Mutex, MutexGuard};
use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::catalog::{lookup_virtue, DAILY_DHIKRS, DEFAULT_DAILY_TARGET, OTHER_DHIKRS};
use crate::domain::matcher::normalize_arabic;
use crate::domain::queues::{builtin_queues, ActiveQueueSession, QueueStepState, QueueTemplate};
use crate::domain::{
    AppSettings, CelebrationPayload, ChartBucket, DailyPoint, DashboardSnapshot, DhikrHabit,
    DhikrItem, DhikrPeriodStat, DhikrPrototype, DhikrSummary, HabitsReport, HourHabit,
    PeriodLeader, ReminderPayload, StatsReport, SyncBundle, SyncDailyEntry, UndoResult,
    UserVoiceProfile, WirdProgress,
};

const MAX_BACKUP_BYTES: u64 = 256 * 1024 * 1024;
const KEEP_SAFETY_BACKUPS: usize = 5;
const MAX_STORED_TRANSCRIPT_CHARS: usize = 120;

fn open_configured_connection(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)
        .with_context(|| format!("Failed to open SQLite DB at {}", path.display()))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(conn)
}

#[derive(Clone)]
pub struct Database {
    path: PathBuf,
    pool: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = open_configured_connection(path)?;
        let db = Self {
            path: path.to_path_buf(),
            pool: Arc::new(Mutex::new(conn)),
        };
        db.ensure_schema()?;
        db.seed_defaults()?;
        db.migrate()?;
        Ok(db)
    }

    /// One-time changes to data saved by earlier versions.
    fn migrate(&self) -> Result<()> {
        let conn = self.connect()?;
        let version: i64 = conn.query_row("PRAGMA user_version;", [], |r| r.get(0))?;
        if version < 1 {
            // The old default missed whispers. A value the user chose is left alone.
            conn.execute(
                "UPDATE app_settings SET settings_json = json_set(settings_json, '$.vadThreshold', ?1)
                 WHERE abs(json_extract(settings_json, '$.vadThreshold') - 0.38) < 0.001;",
                [f64::from((AppSettings::default().vad_threshold * 100.0).round()) / 100.0],
            )?;
            conn.pragma_update(None, "user_version", 1)?;
        }
        if version < 2 {
            // Whoever has already counted knows the app: no welcome screen after an update.
            conn.execute(
                "UPDATE app_settings SET settings_json = json_set(settings_json, '$.onboarded', json('true'))
                 WHERE EXISTS (SELECT 1 FROM tasbeeh_logs);",
                [],
            )?;
            conn.pragma_update(None, "user_version", 2)?;
        }
        if version < 3 {
            // Seed app_settings explicitly so launchOnStartup=true is persisted in SQLite immediately
            // on fresh installs and upgrades from before 2.2.0, without overriding an explicit choice.
            let has_logs: bool =
                conn.query_row("SELECT EXISTS (SELECT 1 FROM tasbeeh_logs);", [], |r| r.get(0))?;
            let defaults = AppSettings {
                onboarded: has_logs,
                ..AppSettings::default()
            };
            let defaults_json = serde_json::to_string(&defaults)?;
            conn.execute(
                "INSERT OR IGNORE INTO app_settings (id, settings_json, updated_at_utc)
                 VALUES (1, ?1, ?2);",
                params![defaults_json, Utc::now().to_rfc3339()],
            )?;
            conn.execute(
                "UPDATE app_settings SET settings_json = json_set(settings_json, '$.launchOnStartup', json('true'))
                 WHERE id = 1 AND json_extract(settings_json, '$.launchOnStartup') IS NULL;",
                [],
            )?;
            conn.pragma_update(None, "user_version", 3)?;
        }
        if version < 4 {
            conn.execute(
                "UPDATE app_settings SET settings_json = json_set(settings_json, '$.soundsEnabled', json('true'))
                 WHERE id = 1 AND json_extract(settings_json, '$.soundsEnabled') IS NULL;",
                [],
            )?;
            conn.execute(
                "UPDATE app_settings SET settings_json = json_set(settings_json, '$.hud.micShortcut', 'Ctrl+Alt+2')
                 WHERE id = 1 AND json_extract(settings_json, '$.hud.micShortcut') IS NULL;",
                [],
            )?;
            conn.pragma_update(None, "user_version", 4)?;
        }
        if version < 5 {
            conn.execute(
                "UPDATE app_settings SET settings_json = json_set(settings_json, '$.theme', 'dark')
                 WHERE id = 1 AND json_extract(settings_json, '$.theme') IS NULL;",
                [],
            )?;
            conn.execute(
                "UPDATE app_settings SET settings_json = json_set(settings_json, '$.palette', 'slate')
                 WHERE id = 1 AND json_extract(settings_json, '$.palette') IS NULL;",
                [],
            )?;
            conn.execute(
                "UPDATE app_settings SET settings_json = json_set(settings_json, '$.meetingModeEnabled', json('true'))
                 WHERE id = 1 AND json_extract(settings_json, '$.meetingModeEnabled') IS NULL;",
                [],
            )?;
            conn.execute(
                "UPDATE app_settings SET settings_json = json_set(settings_json, '$.streakGraceEnabled', json('true'))
                 WHERE id = 1 AND json_extract(settings_json, '$.streakGraceEnabled') IS NULL;",
                [],
            )?;
            conn.pragma_update(None, "user_version", 5)?;
        }
        Ok(())
    }

    fn connect(&self) -> Result<MutexGuard<'_, Connection>> {
        Ok(self.pool.lock())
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

        for (i, core) in DAILY_DHIKRS.iter().chain(OTHER_DHIKRS).enumerate() {
            conn.execute(
                "INSERT OR IGNORE INTO dhikrs (dhikr_key, display_name, canonical_phrase, aliases_json, is_custom, is_enabled, created_at_utc)
                 VALUES (?1, ?2, ?2, ?3, 0, 1, ?4);",
                params![core.key, core.phrase, serde_json::to_string(core.aliases)?, now],
            )?;
            // Only a brand-new database gets the starting wird; later it is the user's to change.
            if existing_count == 0 && i < DAILY_DHIKRS.len() {
                conn.execute(
                    "INSERT INTO wird_goals (dhikr_id, dhikr_name, daily_target, target_days, start_date, is_active, celebration_enabled)
                     SELECT id, display_name, ?2, 0, ?3, 1, 1 FROM dhikrs WHERE dhikr_key = ?1;",
                    params![core.key, DEFAULT_DAILY_TARGET, today],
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
        if count <= 0 {
            return Ok(None);
        }
        let conn = self.connect()?;
        let now = Utc::now().to_rfc3339();
        let safe_transcript: String = transcript.chars().take(MAX_STORED_TRANSCRIPT_CHARS).collect();
        conn.execute(
            "INSERT INTO tasbeeh_logs (dhikr_id, count, source, raw_transcript, speaker_similarity, created_at_utc)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6);",
            params![dhikr_id, count, source, safe_transcript, speaker_sim as f64, now],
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
                drop(conn);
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
        let all_dhikrs = self.get_all_dhikrs()?;
        let conn = self.connect()?;
        let cleaned = phrase.trim();
        let norm_input = normalize_arabic(cleaned);
        let now = Utc::now().to_rfc3339();
        let today = Local::now().format("%Y-%m-%d").to_string();

        // Reuse an existing built-in/custom dhikr if the normalized Arabic matches canonical or alias
        // (its own phrase first: "سبحان الله وبحمده" is also an alias of "سبحان الله").
        let existing = all_dhikrs
            .iter()
            .find(|d| {
                normalize_arabic(&d.canonical_phrase) == norm_input
                    || normalize_arabic(&d.display_name) == norm_input
            })
            .or_else(|| {
                all_dhikrs
                    .iter()
                    .find(|d| d.aliases.iter().any(|a| normalize_arabic(a) == norm_input))
            })
            .cloned();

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
        conn.execute("UPDATE wird_goals SET is_active = 0 WHERE id = ?1;", [goal_id])?;
        Ok(())
    }

    /// Undoes [`Self::delete_wird_goal`], unless the same dhikr was added again meanwhile.
    pub fn restore_wird_goal(&self, goal_id: i64) -> Result<()> {
        self.connect()?.execute(
            "UPDATE wird_goals SET is_active = 1 WHERE id = ?1 AND NOT EXISTS (
                 SELECT 1 FROM wird_goals other
                 WHERE other.is_active = 1 AND other.dhikr_id = wird_goals.dhikr_id);",
            [goal_id],
        )?;
        Ok(())
    }

    /// Removes the latest count of today, of one dhikr or of any, and tells what it was.
    /// Only a recorded count is ever removed, so a total cannot fall below zero.
    pub fn undo_last_count(&self, dhikr_id: Option<i64>) -> Result<UndoResult> {
        let (count, dhikr_name) = {
            let conn = self.connect()?;
            let last: Option<(i64, i64, String)> = conn
                .query_row(
                    "SELECT l.id, l.count, d.display_name FROM tasbeeh_logs l
                     JOIN dhikrs d ON d.id = l.dhikr_id
                     WHERE l.created_at_utc >= ?1 AND (?2 IS NULL OR l.dhikr_id = ?2)
                     ORDER BY l.id DESC LIMIT 1;",
                    params![local_day_start_utc(0), dhikr_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            if let Some((id, ..)) = last {
                conn.execute("DELETE FROM tasbeeh_logs WHERE id = ?1;", [id])?;
            }
            last.map_or((0, None), |(_, count, name)| (count, Some(name)))
        };
        Ok(UndoResult { dhikr_name, count, snapshot: self.get_dashboard_snapshot()? })
    }

    pub fn renew_wird_goal(&self, goal_id: i64) -> Result<()> {
        let today = Local::now().format("%Y-%m-%d").to_string();
        self.connect()?.execute(
            "UPDATE wird_goals SET start_date = ?1 WHERE id = ?2 AND is_active = 1;",
            params![today, goal_id],
        )?;
        Ok(())
    }

    /// Keeps one copy of the counts per day, for the last week, next to the database.
    pub fn backup_daily(&self) -> Result<()> {
        const KEEP: usize = 7;
        let dir = self.path.with_file_name("backups");
        std::fs::create_dir_all(&dir)?;
        let today = dir.join(format!("tasbeehplus-{}.db", Local::now().format("%Y-%m-%d")));
        if !today.exists() {
            self.connect()?.execute("VACUUM INTO ?1;", [today.to_string_lossy()])?;
        }
        prune_backup_files(&dir, "tasbeehplus-", KEEP)?;
        prune_backup_files(&dir, "before-restore-", KEEP_SAFETY_BACKUPS)?;
        Ok(())
    }

    /// Exports a consistent snapshot of the live SQLite database to a user-chosen file.
    pub fn export_backup(&self, dest: &Path) -> Result<()> {
        if let (Ok(cur), Ok(target)) = (std::fs::canonicalize(&self.path), std::fs::canonicalize(dest)) {
            if cur == target {
                anyhow::bail!("لا يمكن حفظ النسخة فوق ملف قاعدة البيانات الحالي نفسه.");
            }
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if dest.exists() {
            std::fs::remove_file(dest)?;
        }
        self.connect()?
            .execute("VACUUM INTO ?1;", [dest.to_string_lossy()])?;
        Ok(())
    }

    /// Validates a backup file, saves a safety copy of the current DB, then restores via SQLite Backup API.
    pub fn import_backup(&self, src: &Path) -> Result<()> {
        if !src.exists() {
            anyhow::bail!("الملف المحدد غير موجود.");
        }
        let meta = std::fs::metadata(src).with_context(|| "تعذر قراءة بيانات ملف النسخة.")?;
        if meta.len() > MAX_BACKUP_BYTES {
            anyhow::bail!("حجم ملف النسخة الاحتياطية يتجاوز الحد المسموح به (256 ميغابايت).");
        }
        if let (Ok(cur), Ok(target)) = (std::fs::canonicalize(&self.path), std::fs::canonicalize(src)) {
            if cur == target {
                anyhow::bail!("هذا هو ملف قاعدة البيانات الحالي نفسه.");
            }
        }
        let src_conn = Connection::open_with_flags(src, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .with_context(|| "الملف المحدد ليس قاعدة بيانات SQLite صالحة.")?;

        let integrity: String = src_conn
            .query_row("PRAGMA integrity_check;", [], |r| r.get(0))
            .with_context(|| "تعذر فحص سلامة ملف النسخة الاحتياطية.")?;
        if integrity != "ok" {
            anyhow::bail!("ملف النسخة الاحتياطية تالف ({integrity}).");
        }

        // Reject untrusted triggers or views inside imported SQLite backups.
        let unsafe_objects: i64 = src_conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('trigger', 'view');",
            [],
            |r| r.get(0),
        )?;
        if unsafe_objects > 0 {
            anyhow::bail!("ملف النسخة يحتوي على عناصر غير مدعومة (Triggers/Views) ورُفض لحمايتك.");
        }

        for required in ["dhikrs", "wird_goals", "tasbeeh_logs", "app_settings"] {
            let exists: bool = src_conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1);",
                [required],
                |r| r.get(0),
            )?;
            if !exists {
                anyhow::bail!("ملف النسخة لا يطابق بنية بيانات تسبيح بلس (جدول مفقود: {required}).");
            }
        }

        let safety_dir = self.path.with_file_name("backups");
        std::fs::create_dir_all(&safety_dir)?;
        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        let safety_file = safety_dir.join(format!("before-restore-{stamp}.db"));
        {
            let mut dst_conn = self.connect()?;
            if !safety_file.exists() {
                let _ = dst_conn.execute("VACUUM INTO ?1;", [safety_file.to_string_lossy()]);
            }
            let backup = rusqlite::backup::Backup::new(&src_conn, &mut dst_conn)?;
            backup.run_to_completion(100, std::time::Duration::from_millis(10), None)?;
        }
        drop(src_conn);
        let _ = prune_backup_files(&safety_dir, "before-restore-", KEEP_SAFETY_BACKUPS);

        self.ensure_schema()?;
        self.seed_defaults()?;
        self.migrate()?;
        if let Ok(mut settings) = self.get_settings() {
            settings.sanitize();
            crate::hotkey::sanitize_shortcuts(&mut settings.hud);
            let _ = self.save_settings(&settings);
        }
        Ok(())
    }

    /// Re-adds any missing default daily wirds without touching existing active wirds or counts.
    pub fn restore_default_wirds(&self) -> Result<usize> {
        let conn = self.connect()?;
        let now = Utc::now().to_rfc3339();
        let today = Local::now().format("%Y-%m-%d").to_string();
        let mut added = 0usize;

        for core in DAILY_DHIKRS {
            conn.execute(
                "INSERT OR IGNORE INTO dhikrs (dhikr_key, display_name, canonical_phrase, aliases_json, is_custom, is_enabled, created_at_utc)
                 VALUES (?1, ?2, ?2, ?3, 0, 1, ?4);",
                params![core.key, core.phrase, serde_json::to_string(core.aliases)?, now],
            )?;
            let inserted = conn.execute(
                "INSERT INTO wird_goals (dhikr_id, dhikr_name, daily_target, target_days, start_date, is_active, celebration_enabled)
                 SELECT d.id, d.display_name, ?2, 0, ?3, 1, 1
                 FROM dhikrs d
                 WHERE d.dhikr_key = ?1
                   AND NOT EXISTS (SELECT 1 FROM wird_goals w WHERE w.dhikr_id = d.id AND w.is_active = 1);",
                params![core.key, DEFAULT_DAILY_TARGET, today],
            )?;
            added += inserted;
        }
        Ok(added)
    }

    fn streak_days_with_grace(conn: &Connection, grace_enabled: bool) -> Result<(i64, i64)> {
        let mut stmt = conn.prepare(
            "SELECT DISTINCT date(created_at_utc, 'localtime') AS day FROM tasbeeh_logs
             WHERE day IS NOT NULL ORDER BY day DESC;",
        )?;
        let days: Vec<NaiveDate> = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .filter_map(|d| NaiveDate::parse_from_str(&d.ok()?, "%Y-%m-%d").ok())
            .collect();
        let today = Local::now().date_naive();
        let Some(&latest) = days.first() else { return Ok((0, 0)) };
        let initial_gap = (today - latest).num_days();
        if initial_gap > if grace_enabled { 2 } else { 1 } {
            return Ok((0, 0));
        }

        let mut run = 1i64;
        let mut grace_used_total = 0i64;
        let mut grace_used_this_week = 0i64;
        let mut last_grace_day: Option<NaiveDate> = None;

        // If yesterday was skipped and today is still empty, count 1 grace gap starting from today-1.
        if grace_enabled && initial_gap == 2 {
            grace_used_total += 1;
            grace_used_this_week += 1;
            last_grace_day = Some(today - Duration::days(1));
        }

        for pair in days.windows(2) {
            let gap = (pair[0] - pair[1]).num_days();
            if gap == 1 {
                run += 1;
            } else if gap == 2 && grace_enabled {
                let missed = pair[0] - Duration::days(1);
                let cooled_down = last_grace_day.is_none_or(|prev| (prev - missed).num_days() >= 7);
                if cooled_down {
                    run += 1;
                    grace_used_total += 1;
                    if (today - missed).num_days() < 7 {
                        grace_used_this_week += 1;
                    }
                    last_grace_day = Some(missed);
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        let _ = grace_used_total;
        Ok((run, grace_used_this_week))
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
        let dhikrs = self.get_all_dhikrs()?;
        let prototypes = self.get_all_dhikr_prototypes().unwrap_or_default();
        let has_voice_profile = self.get_voice_profile()?.is_some();
        let grace_enabled = self.get_settings().map(|s| s.streak_grace_enabled).unwrap_or(true);
        let conn = self.connect()?;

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
                virtue: lookup_virtue(&d.key, &d.canonical_phrase, &d.display_name),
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
                let is_duration_finished = target_days > 0 && elapsed > target_days;
                let days_elapsed = if target_days > 0 {
                    elapsed.min(target_days)
                } else {
                    elapsed
                };
                Ok(WirdProgress {
                    virtue: lookup_virtue(&dhikr_key, &canonical_phrase, &dhikr_name),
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
                    is_duration_finished,
                    progress_percent: pct,
                    is_completed_today: today_count >= daily_target,
                    celebration_enabled: cel == 1,
                })
            })?
            .filter_map(Result::ok)
            .collect();

        // Build 14-day daily history in a single indexed range query
        let history_start = local_day_start_utc(13);
        let mut hist_totals: HashMap<NaiveDate, i64> = HashMap::new();
        {
            let mut hist_stmt = conn.prepare(
                "SELECT date(created_at_utc, 'localtime'), COALESCE(SUM(count), 0)
                 FROM tasbeeh_logs
                 WHERE created_at_utc >= ?1
                 GROUP BY date(created_at_utc, 'localtime');",
            )?;
            let rows = hist_stmt.query_map([history_start], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?;
            for (d_str, cnt) in rows.flatten() {
                if let Ok(d) = NaiveDate::parse_from_str(&d_str, "%Y-%m-%d") {
                    hist_totals.insert(d, cnt);
                }
            }
        }
        let mut daily_history = Vec::with_capacity(14);
        for offset in (0..14).rev() {
            let day_date = today_local - Duration::days(offset);
            let cnt = *hist_totals.get(&day_date).unwrap_or(&0);
            daily_history.push(DailyPoint {
                date: day_date.format("%Y-%m-%d").to_string(),
                label: day_date.format("%d/%m").to_string(),
                count: cnt,
            });
        }

        let (streak_days, grace_days_used_this_week) =
            Self::streak_days_with_grace(&conn, grace_enabled)?;

        Ok(DashboardSnapshot {
            today_total,
            week_total,
            month_total,
            all_time_total,
            dhikrs: summaries,
            wirds,
            daily_history,
            streak_days,
            grace_days_used_this_week,
            suggested_phrases: DAILY_DHIKRS.iter().map(|d| d.phrase.to_string()).collect(),
            has_voice_profile,
            active_queue: None,
        })
    }

    /// Builds a smart reminder based on active incomplete daily wird goals.
    /// Cycles through unfinished wirds showing exact progress (e.g. 42/100);
    /// once all daily wirds are completed, rotates gently across the same wird.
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

        if snapshot.wirds.is_empty() {
            return Ok(None);
        }

        let pick = &snapshot.wirds[rotation_index % snapshot.wirds.len()];
        Ok(Some(ReminderPayload {
            dhikr_name: pick.dhikr_name.clone(),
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
        let dhikrs = self.get_all_dhikrs()?;
        let active_wird_ids: std::collections::HashSet<i64> = self
            .get_active_wird_dhikrs()?
            .into_iter()
            .map(|d| d.id)
            .collect();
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
        let mut by_hour = vec![0i64; 24];
        let mut day_totals: HashMap<NaiveDate, i64> = HashMap::new();
        let mut dhikr_buckets: HashMap<(i64, String), i64> = HashMap::new();
        let mut dhikr_days: HashMap<(i64, NaiveDate), i64> = HashMap::new();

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
                let day = dt_local.date_naive();
                by_hour[dt_local.hour() as usize] += *cnt;
                *day_totals.entry(day).or_insert(0) += *cnt;
                *dhikr_days.entry((*dhikr_id, day)).or_insert(0) += *cnt;
                *dhikr_buckets.entry((*dhikr_id, key.clone())).or_insert(0) += *cnt;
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

        let first_log: Option<chrono::DateTime<Local>> = conn
            .query_row("SELECT MIN(created_at_utc) FROM tasbeeh_logs;", [], |r| r.get::<_, Option<String>>(0))?
            .and_then(|ts| chrono::DateTime::parse_from_rfc3339(&ts).ok())
            .map(|dt| dt.with_timezone(&Local));

        let last_day = end_date.min(today);
        let first_day = first_log.map_or(last_day, |dt| dt.date_naive()).max(start_date);
        let days = first_day
            .iter_days()
            .take_while(|day| *day <= last_day)
            .map(|day| ChartBucket {
                key: day.format("%Y-%m-%d").to_string(),
                label: day.format("%d/%m").to_string(),
                count: *day_totals.get(&day).unwrap_or(&0),
            })
            .collect();

        let back = |date: NaiveDate| match period {
            "year" => date.checked_sub_months(chrono::Months::new(12)).unwrap_or(date),
            _ => date - Duration::days((end_date - start_date).num_days() + 1),
        };
        let previous_start = back(start_date);
        // A period still running is compared with the earlier one up to the same hour.
        let previous_end_utc = if end_date >= today {
            Local
                .from_local_datetime(&back(today).and_time(Local::now().time()))
                .earliest()
                .map_or_else(|| naive_date_start_utc(back(today)), |dt| dt.with_timezone(&Utc).to_rfc3339())
        } else {
            naive_date_start_utc(back(end_date) + Duration::days(1))
        };
        let previous_total = if first_log.is_some_and(|dt| dt.date_naive() <= previous_start) {
            Some(conn.query_row(
                "SELECT COALESCE(SUM(count), 0) FROM tasbeeh_logs WHERE created_at_utc >= ?1 AND created_at_utc < ?2;",
                params![naive_date_start_utc(previous_start), previous_end_utc],
                |r| r.get(0),
            )?)
        } else {
            None
        };

        let mut goal_stmt =
            conn.prepare("SELECT dhikr_id, daily_target, start_date FROM wird_goals WHERE is_active = 1;")?;
        let goals: HashMap<i64, (i64, NaiveDate)> = goal_stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?
            .filter_map(Result::ok)
            .map(|(id, target, start)| {
                (id, (target, NaiveDate::parse_from_str(&start, "%Y-%m-%d").unwrap_or(start_date)))
            })
            .collect();
        let goal_days_of = |id: i64| -> (i64, i64) {
            let Some(&(target, since)) = goals.get(&id) else { return (0, 0) };
            let from = since.max(start_date);
            let done = from
                .iter_days()
                .take_while(|day| *day <= last_day)
                .filter(|day| *dhikr_days.get(&(id, *day)).unwrap_or(&0) >= target)
                .count() as i64;
            (done, ((last_day - from).num_days() + 1).max(0))
        };

        let all_map = query_counts_since(&conn, None)?;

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
                    let (completed_days, goal_days) = goal_days_of(d.id);
                    Some(DhikrPeriodStat {
                        series: series
                            .iter()
                            .map(|b| *dhikr_buckets.get(&(d.id, b.key.clone())).unwrap_or(&0))
                            .collect(),
                        completed_days,
                        goal_days,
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
            previous_total,
            days,
            by_hour,
        })
    }
}

impl Database {
    /// Habits over the whole history, in local time: leaders, busy and empty hours, finished goals.
    /// Uses SQL GROUP BY aggregation so performance stays constant across years of logs.
    pub fn get_habits_report(&self) -> Result<HabitsReport> {
        let dhikrs = self.get_all_dhikrs()?;
        let conn = self.connect()?;
        let now = Local::now();
        let today = now.date_naive();
        let mut stmt = conn.prepare(
            "SELECT dhikr_id,
                    date(created_at_utc, 'localtime') AS d,
                    CAST(strftime('%H', created_at_utc, 'localtime') AS INTEGER) AS h,
                    COALESCE(SUM(count), 0)
             FROM tasbeeh_logs
             WHERE created_at_utc IS NOT NULL
             GROUP BY dhikr_id, d, h;",
        )?;
        let logs: Vec<(i64, NaiveDate, u32, i64)> = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })?
            .filter_map(Result::ok)
            .filter_map(|(id, day_str, hour, count)| {
                let day = NaiveDate::parse_from_str(&day_str, "%Y-%m-%d").ok()?;
                Some((id, day, hour.clamp(0, 23) as u32, count))
            })
            .collect();

        let first_month = shift_months(today, -11);
        let periods = [
            ("today", Some(today)),
            ("week", Some(today - Duration::days(6))),
            ("month", Some(today - Duration::days(29))),
            ("year", NaiveDate::from_ymd_opt(first_month.year(), first_month.month(), 1)),
            ("all", None),
        ];
        let leaders = periods
            .iter()
            .map(|(period, since)| {
                let mut totals: HashMap<i64, i64> = HashMap::new();
                for &(id, day, _, count) in &logs {
                    if since.is_none_or(|s| day >= s && day <= today) {
                        *totals.entry(id).or_insert(0) += count;
                    }
                }
                let sum: i64 = totals.values().sum();
                let best = dhikrs
                    .iter()
                    .filter_map(|d| Some((d, *totals.get(&d.id)?)))
                    .filter(|(_, count)| *count > 0)
                    .max_by_key(|(d, count)| (*count, std::cmp::Reverse(d.id)));
                PeriodLeader {
                    period: period.to_string(),
                    display_name: best.map(|(d, _)| d.display_name.clone()),
                    count: best.map_or(0, |(_, count)| count),
                    share_percent: best.map_or(0.0, |(_, count)| count as f64 / sum.max(1) as f64 * 100.0),
                }
            })
            .collect();

        let mut by_hour: HashMap<i64, Vec<i64>> = HashMap::new();
        let mut by_day: HashMap<(i64, NaiveDate), i64> = HashMap::new();
        let mut day_hours: HashMap<(NaiveDate, u32), i64> = HashMap::new();
        for &(id, day, hour, count) in &logs {
            by_hour.entry(id).or_insert_with(|| vec![0; 24])[hour as usize] += count;
            *by_day.entry((id, day)).or_insert(0) += count;
            *day_hours.entry((day, hour)).or_insert(0) += count;
        }

        // An hour is only held against the user if it really passed since counting began.
        let first = logs.iter().map(|&(_, day, hour, _)| (day, hour)).min();
        let hours = (0..24u32)
            .map(|hour| {
                let Some((first_day, first_hour)) = first else {
                    return HourHabit { active_days: 0, days: 0 };
                };
                let (mut active_days, mut days) = (0, 0);
                let from = first_day.max(today - Duration::days(29));
                for day in from.iter_days().take_while(|day| *day <= today) {
                    let before_first = day == first_day && hour < first_hour;
                    let not_over_yet = day == today && hour >= now.hour();
                    let active = day_hours.get(&(day, hour)).is_some_and(|count| *count > 0);
                    if active || !(before_first || not_over_yet) {
                        days += 1;
                        active_days += i64::from(active);
                    }
                }
                HourHabit { active_days, days }
            })
            .collect();

        let mut goal_stmt =
            conn.prepare("SELECT dhikr_id, daily_target, start_date FROM wird_goals WHERE is_active = 1;")?;
        let goals: HashMap<i64, (i64, NaiveDate)> = goal_stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?
            .filter_map(Result::ok)
            .map(|(id, target, start): (i64, i64, String)| {
                (id, (target, NaiveDate::parse_from_str(&start, "%Y-%m-%d").unwrap_or(today)))
            })
            .collect();
        let dhikrs = dhikrs
            .into_iter()
            .filter_map(|d| {
                let hours_of = by_hour.remove(&d.id);
                if hours_of.is_none() && !goals.contains_key(&d.id) {
                    return None;
                }
                let (completed_days, goal_days) = goals.get(&d.id).map_or((0, 0), |&(target, since)| {
                    let done = by_day
                        .iter()
                        .filter(|((id, day), count)| *id == d.id && *day >= since && *day <= today && **count >= target)
                        .count() as i64;
                    (done, ((today - since).num_days() + 1).max(0))
                });
                Some(DhikrHabit {
                    dhikr_id: d.id,
                    display_name: d.display_name,
                    by_hour: hours_of.unwrap_or_else(|| vec![0; 24]),
                    completed_days,
                    goal_days,
                })
            })
            .collect();

        Ok(HabitsReport { leaders, dhikrs, hours })
    }

    /// Resolves a guided queue template into a live session backed by real `dhikrs` IDs.
    pub fn build_queue_session(&self, template: &QueueTemplate) -> Result<ActiveQueueSession> {
        let mut steps = Vec::with_capacity(template.steps.len());
        let conn = self.connect()?;
        let now = Utc::now().to_rfc3339();
        for step in &template.steps {
            let existing_id: Option<i64> = conn
                .query_row(
                    "SELECT id FROM dhikrs WHERE dhikr_key = ?1 LIMIT 1;",
                    [&step.dhikr_key],
                    |r| r.get(0),
                )
                .optional()?;
            let dhikr_id = match existing_id {
                Some(id) => id,
                None => {
                    conn.execute(
                        "INSERT OR IGNORE INTO dhikrs (dhikr_key, display_name, canonical_phrase, aliases_json, is_custom, is_enabled, created_at_utc)
                         VALUES (?1, ?2, ?2, '[]', 0, 1, ?3);",
                        params![step.dhikr_key, step.phrase, now],
                    )?;
                    conn.query_row(
                        "SELECT id FROM dhikrs WHERE dhikr_key = ?1 LIMIT 1;",
                        [&step.dhikr_key],
                        |r| r.get(0),
                    )?
                }
            };
            steps.push(QueueStepState {
                dhikr_id,
                dhikr_key: step.dhikr_key.clone(),
                phrase: step.phrase.clone(),
                count: 0,
                target: step.target.max(1),
                source: step.source.clone(),
                done: false,
            });
        }
        Ok(ActiveQueueSession {
            queue_id: template.id.clone(),
            title: template.title.clone(),
            current_step: 0,
            steps,
            completed: false,
        })
    }

    pub fn list_queue_templates(&self) -> Vec<QueueTemplate> {
        builtin_queues()
    }

    /// Exports an idempotent JSON sync bundle (ready for Zad-Almumin mobile sync or another PC).
    pub fn export_sync_bundle(&self) -> Result<SyncBundle> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT d.dhikr_key, d.canonical_phrase, date(l.created_at_utc, 'localtime') AS day, COALESCE(SUM(l.count), 0)
             FROM tasbeeh_logs l
             JOIN dhikrs d ON d.id = l.dhikr_id
             WHERE day IS NOT NULL
             GROUP BY d.dhikr_key, day
             ORDER BY day ASC, d.dhikr_key ASC;",
        )?;
        let entries: Vec<SyncDailyEntry> = stmt
            .query_map([], |r| {
                Ok(SyncDailyEntry {
                    dhikr_key: r.get(0)?,
                    phrase: r.get(1)?,
                    date: r.get(2)?,
                    count: r.get(3)?,
                })
            })?
            .filter_map(Result::ok)
            .filter(|e| e.count > 0)
            .collect();
        let checksum = compute_sync_checksum(&entries);
        Ok(SyncBundle {
            schema_version: 1,
            app: "TasbeehPlus".to_string(),
            exported_at_utc: Utc::now().to_rfc3339(),
            entries,
            checksum,
        })
    }

    /// Merges a sync bundle idempotently: for each `(dhikr_key, date)`, only adds the positive
    /// difference when the incoming total is greater than the local total.
    pub fn import_sync_bundle(&self, bundle: &SyncBundle) -> Result<usize> {
        if bundle.schema_version != 1 {
            anyhow::bail!("إصدار ملف المزامنة غير مدعوم.");
        }
        let expected = compute_sync_checksum(&bundle.entries);
        if bundle.checksum != expected {
            anyhow::bail!("بصمة التحقق لملف المزامنة غير مطابقة — قد يكون الملف تالفاً.");
        }
        let conn = self.connect()?;
        let now = Utc::now().to_rfc3339();
        let mut merged = 0usize;

        for entry in &bundle.entries {
            if entry.count <= 0 || entry.dhikr_key.trim().is_empty() || entry.phrase.trim().is_empty() {
                continue;
            }
            let Ok(date) = NaiveDate::parse_from_str(&entry.date, "%Y-%m-%d") else {
                continue;
            };
            let existing_id: Option<i64> = conn
                .query_row(
                    "SELECT id FROM dhikrs WHERE dhikr_key = ?1 LIMIT 1;",
                    [&entry.dhikr_key],
                    |r| r.get(0),
                )
                .optional()?;
            let dhikr_id = match existing_id {
                Some(id) => id,
                None => {
                    conn.execute(
                        "INSERT INTO dhikrs (dhikr_key, display_name, canonical_phrase, aliases_json, is_custom, is_enabled, created_at_utc)
                         VALUES (?1, ?2, ?2, '[]', 1, 1, ?3);",
                        params![entry.dhikr_key.trim(), entry.phrase.trim(), now],
                    )?;
                    conn.last_insert_rowid()
                }
            };
            let local_total: i64 = conn.query_row(
                "SELECT COALESCE(SUM(count), 0) FROM tasbeeh_logs
                 WHERE dhikr_id = ?1 AND date(created_at_utc, 'localtime') = ?2;",
                params![dhikr_id, entry.date],
                |r| r.get(0),
            )?;
            let delta = entry.count.min(100_000) - local_total;
            if delta > 0 {
                let noon_utc = Local
                    .from_local_datetime(&date.and_hms_opt(12, 0, 0).unwrap())
                    .earliest()
                    .map_or_else(|| Utc::now().to_rfc3339(), |dt| dt.with_timezone(&Utc).to_rfc3339());
                conn.execute(
                    "INSERT INTO tasbeeh_logs (dhikr_id, count, source, raw_transcript, speaker_similarity, created_at_utc)
                     VALUES (?1, ?2, 2, '', 1.0, ?3);",
                    params![dhikr_id, delta, noon_utc],
                )?;
                merged += 1;
            }
        }
        Ok(merged)
    }
}

fn compute_sync_checksum(entries: &[SyncDailyEntry]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for e in entries {
        for b in e
            .dhikr_key
            .as_bytes()
            .iter()
            .chain(b"|")
            .chain(e.date.as_bytes())
            .chain(b"|")
            .chain(e.count.to_string().as_bytes())
            .chain(b"\n")
        {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

fn prune_backup_files(dir: &Path, prefix: &str, keep: usize) -> Result<()> {
    let mut copies: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            name.starts_with(prefix) && name.ends_with(".db")
        })
        .collect();
    copies.sort();
    for old in copies.iter().rev().skip(keep) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> Database {
        let dir = std::env::temp_dir().join(format!("tasbeehplus-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Database::open(&dir.join("t.db")).unwrap()
    }

    #[test]
    fn new_user_starts_with_the_five_daily_dhikrs() {
        let db = temp_db("defaults");
        let wirds = db.get_dashboard_snapshot().unwrap().wirds;
        let names: Vec<&str> = wirds.iter().map(|w| w.dhikr_name.as_str()).collect();
        assert_eq!(names, DAILY_DHIKRS.iter().map(|d| d.phrase).collect::<Vec<_>>());
        assert!(wirds.iter().all(|w| w.daily_target == 100));

        // Removing one is final: reopening must not bring it back.
        db.delete_wird_goal(wirds[0].goal_id).unwrap();
        let reopened = Database::open(&db.path).unwrap();
        assert_eq!(reopened.get_dashboard_snapshot().unwrap().wirds.len(), 4);
    }

    #[test]
    fn removed_wird_and_last_count_can_be_undone() {
        let db = temp_db("undo");
        let wird = db.get_dashboard_snapshot().unwrap().wirds.remove(1);
        db.record_tasbeeh(wird.dhikr_id, 3, 1, "", 1.0, false).unwrap();
        db.record_tasbeeh(wird.dhikr_id, 2, 1, "", 1.0, false).unwrap();
        let undone = db.undo_last_count(None).unwrap();
        assert_eq!((undone.count, undone.snapshot.today_total), (2, 3));
        assert_eq!(undone.dhikr_name.as_deref(), Some(wird.dhikr_name.as_str()));

        db.delete_wird_goal(wird.goal_id).unwrap();
        db.restore_wird_goal(wird.goal_id).unwrap();
        let snapshot = db.get_dashboard_snapshot().unwrap();
        assert!(snapshot.wirds.iter().any(|w| w.goal_id == wird.goal_id && w.today_count == 3));
        assert_eq!(snapshot.streak_days, 1);
        assert_eq!(db.undo_last_count(None).unwrap().count, 3);
        assert_eq!(db.undo_last_count(None).unwrap().count, 0);
    }

    #[test]
    fn undo_never_goes_below_zero_or_touches_another_dhikr() {
        let db = temp_db("floor");
        let wirds = db.get_dashboard_snapshot().unwrap().wirds;
        let (a, b) = (wirds[0].dhikr_id, wirds[1].dhikr_id);
        db.record_tasbeeh(a, 1, 0, "", 1.0, false).unwrap();
        db.record_tasbeeh(b, 4, 1, "", 1.0, false).unwrap();
        db.record_tasbeeh(a, -5, 0, "", 1.0, false).unwrap();
        for expected in [1, 0, 0] {
            assert_eq!(db.undo_last_count(Some(a)).unwrap().count, expected);
        }
        let after = db.get_dashboard_snapshot().unwrap().wirds;
        assert_eq!((after[0].today_count, after[1].today_count), (0, 4));
    }

    #[test]
    fn report_compares_periods_and_counts_completed_days() {
        let db = temp_db("report");
        let wird = db.get_dashboard_snapshot().unwrap().wirds.remove(0);
        {
            let conn = db.connect().unwrap();
            let start = (Local::now().date_naive() - Duration::days(20)).format("%Y-%m-%d").to_string();
            conn.execute("UPDATE wird_goals SET start_date = ?1;", [start]).unwrap();
            // Counted at the first minute of the day, so the hour the test runs at does not matter.
            for (days_ago, count) in [(14, 50), (8, 30), (3, 100), (1, 40), (1, 60), (0, 20)] {
                conn.execute(
                    "INSERT INTO tasbeeh_logs (dhikr_id, count, source, created_at_utc) VALUES (?1, ?2, 0, ?3);",
                    params![wird.dhikr_id, count, local_day_start_utc(days_ago)],
                )
                .unwrap();
            }
        }
        let week = db.get_stats_report("week", None, None).unwrap();
        assert_eq!((week.total_count, week.previous_total), (220, Some(30)));
        assert_eq!((week.days.len(), week.by_hour[0]), (7, 220));
        let row = week.per_dhikr.iter().find(|d| d.dhikr_id == wird.dhikr_id).unwrap();
        assert_eq!((row.completed_days, row.goal_days), (2, 7));
        assert_eq!(row.series, week.series.iter().map(|b| b.count).collect::<Vec<_>>());

        let today = db.get_stats_report("today", None, None).unwrap();
        assert_eq!((today.total_count, today.previous_total), (20, Some(100)));
        // Counting began 14 days ago, so the month before is unknown rather than zero.
        let month = db.get_stats_report("month", None, None).unwrap();
        assert_eq!((month.previous_total, month.days.len()), (None, 15));
    }

    #[test]
    fn habits_find_leaders_empty_hours_and_finished_goals() {
        let db = temp_db("habits");
        assert!(db.get_habits_report().unwrap().leaders.iter().all(|l| l.display_name.is_none()));
        let wirds = db.get_dashboard_snapshot().unwrap().wirds;
        let (a, b) = (&wirds[0], &wirds[1]);
        {
            let conn = db.connect().unwrap();
            let start = (Local::now().date_naive() - Duration::days(9)).format("%Y-%m-%d").to_string();
            conn.execute("UPDATE wird_goals SET start_date = ?1;", [start]).unwrap();
            // Everything at the first minute of the day: `b` leads this week, `a` before it.
            for (dhikr, days_ago, count) in [(a, 40, 900), (a, 9, 100), (a, 2, 99), (b, 8, 100), (b, 1, 150), (b, 0, 30)] {
                conn.execute(
                    "INSERT INTO tasbeeh_logs (dhikr_id, count, source, created_at_utc) VALUES (?1, ?2, 0, ?3);",
                    params![dhikr.dhikr_id, count, local_day_start_utc(days_ago)],
                )
                .unwrap();
            }
        }
        let habits = db.get_habits_report().unwrap();
        let leaders: Vec<_> = habits.leaders.iter().map(|l| (l.display_name.as_deref().unwrap(), l.count)).collect();
        let (a_name, b_name) = (a.dhikr_name.as_str(), b.dhikr_name.as_str());
        assert_eq!(leaders, [(b_name, 30), (b_name, 180), (b_name, 280), (a_name, 1099), (a_name, 1099)]);

        let of = |id: i64| habits.dhikrs.iter().find(|d| d.dhikr_id == id).unwrap();
        assert_eq!((of(a.dhikr_id).completed_days, of(a.dhikr_id).goal_days), (1, 10));
        assert_eq!((of(b.dhikr_id).completed_days, of(b.dhikr_id).by_hour[0]), (2, 280));
        // Days with dhikr in the last 30: today, 1, 2, 8 and 9 days ago.
        assert_eq!(habits.hours[0], HourHabit { active_days: 5, days: 30 });
        assert!(!habits.is_empty_hour(0) && habits.is_empty_hour(5));
        // The current hour is not over, so today does not count against it.
        let hour = Local::now().hour() as usize;
        assert!(hour == 0 || habits.hours[hour].days == 29);
    }

    #[test]
    fn welcome_screen_is_only_for_new_users() {
        let db = temp_db("welcome");
        assert!(!db.get_settings().unwrap().onboarded);
        db.save_settings(&AppSettings::default()).unwrap();
        let wird = db.get_dashboard_snapshot().unwrap().wirds.remove(0);
        db.record_tasbeeh(wird.dhikr_id, 1, 0, "", 1.0, false).unwrap();
        db.connect().unwrap().pragma_update(None, "user_version", 1).unwrap();
        assert!(Database::open(&db.path).unwrap().get_settings().unwrap().onboarded);
    }

    #[test]
    fn a_phrase_is_added_as_itself_before_as_a_variant() {
        let db = temp_db("canonical");
        db.create_wird_goal("سبحان الله وبحمده", 1000, 0, true).unwrap();
        let wirds = db.get_dashboard_snapshot().unwrap().wirds;
        assert_eq!(wirds.len(), 5);
        assert!(wirds.iter().any(|w| w.dhikr_key == "subhanallah_wabihamdihi" && w.daily_target == 1000));
    }

    #[test]
    fn old_hearing_default_is_raised_once_and_choices_are_kept() {
        let db = temp_db("migrate");
        for (saved, version, expected) in [(0.38, 0, 0.25), (0.45, 0, 0.45), (0.38, 1, 0.38)] {
            db.save_settings(&AppSettings { vad_threshold: saved, ..Default::default() }).unwrap();
            db.connect().unwrap().pragma_update(None, "user_version", version).unwrap();
            let reopened = Database::open(&db.path).unwrap();
            assert_eq!(reopened.get_settings().unwrap().vad_threshold, expected);
        }
    }

    #[test]
    fn backup_is_a_readable_copy() {
        let db = temp_db("backup");
        db.backup_daily().unwrap();
        db.backup_daily().unwrap();
        let copy = std::fs::read_dir(db.path.with_file_name("backups")).unwrap().next().unwrap().unwrap();
        assert_eq!(Database::open(&copy.path()).unwrap().get_dashboard_snapshot().unwrap().wirds.len(), 5);
    }

    #[test]
    fn quiet_hours_cross_midnight() {
        let mut s = AppSettings { quiet_hours_enabled: true, ..Default::default() };
        assert!(s.is_quiet_at(23) && s.is_quiet_at(3) && !s.is_quiet_at(7) && !s.is_quiet_at(15));
        s.quiet_hours_enabled = false;
        assert!(!s.is_quiet_at(23));
    }

    #[test]
    fn startup_setting_is_persisted_in_db_and_respects_user_choice() {
        let db = temp_db("autostart");
        let raw: String = db
            .connect()
            .unwrap()
            .query_row("SELECT settings_json FROM app_settings WHERE id = 1;", [], |r| r.get(0))
            .unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.get("launchOnStartup").and_then(|v| v.as_bool()), Some(true));

        {
            let conn = db.connect().unwrap();
            // Legacy row without launchOnStartup migrates to true while keeping other fields intact.
            conn.execute(
                "UPDATE app_settings SET settings_json = '{\"minimizeToTray\":false}' WHERE id = 1;",
                [],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 2).unwrap();
        }
        let migrated = Database::open(&db.path).unwrap().get_settings().unwrap();
        assert!(migrated.launch_on_startup);
        assert!(!migrated.minimize_to_tray);

        // Explicit false choice survives reopening and re-running migration.
        let mut off = migrated;
        off.launch_on_startup = false;
        Database::open(&db.path).unwrap().save_settings(&off).unwrap();
        db.connect().unwrap().pragma_update(None, "user_version", 2).unwrap();
        let reopened = Database::open(&db.path).unwrap().get_settings().unwrap();
        assert!(!reopened.launch_on_startup);
    }

    #[test]
    fn upgrade_without_settings_row_keeps_onboarded_when_logs_exist() {
        let db = temp_db("upgrade_no_settings");
        let wird = db.get_dashboard_snapshot().unwrap().wirds.remove(0);
        db.record_tasbeeh(wird.dhikr_id, 1, 0, "", 1.0, false).unwrap();
        {
            let conn = db.connect().unwrap();
            conn.execute("DELETE FROM app_settings;", []).unwrap();
            conn.pragma_update(None, "user_version", 2).unwrap();
        }
        let reopened = Database::open(&db.path).unwrap().get_settings().unwrap();
        assert!(reopened.onboarded);
        assert!(reopened.launch_on_startup);
    }

    #[test]
    fn default_wirds_match_catalog_order_and_include_virtues() {
        let db = temp_db("virtues_defaults");
        let snapshot = db.get_dashboard_snapshot().unwrap();
        let names: Vec<&str> = snapshot.wirds.iter().map(|w| w.dhikr_name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "أستغفر الله وأتوب إليه",
                "سبحان الله وبحمده",
                "لا حول ولا قوة إلا بالله العلي العظيم",
                "لا إله إلا الله وحده لا شريك له له الملك وله الحمد وهو على كل شيء قدير",
                "اللهم صل وسلم على نبينا محمد",
            ]
        );
        assert!(snapshot.wirds.iter().all(|w| w.daily_target == 100));
        assert!(snapshot.wirds.iter().all(|w| {
            w.virtue
                .as_ref()
                .is_some_and(|v| !v.summary.is_empty() && !v.hadith.is_empty() && !v.source.is_empty())
        }));
    }

    #[test]
    fn custom_entry_matching_full_tahlil_gets_its_virtue() {
        let phrase = "لا إله إلا الله وحده لا شريك له له الملك وله الحمد وهو على كل شيء قدير";
        let virtue = lookup_virtue("custom_12345", phrase, phrase);
        assert!(virtue.is_some_and(|v| v.source.contains("البخاري") && v.source.contains("مسلم")));
    }

    #[test]
    fn migration_v3_to_v4_adds_sounds_and_mic_shortcut_without_overwriting_choices() {
        let db = temp_db("migrate_v4");
        {
            let conn = db.connect().unwrap();
            conn.execute(
                "UPDATE app_settings SET settings_json = '{\"hud\":{\"toggleShortcut\":\"Ctrl+Alt+0\",\"lockShortcut\":\"Ctrl+Alt+1\"}}' WHERE id = 1;",
                [],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 3).unwrap();
        }

        let migrated = Database::open(&db.path).unwrap().get_settings().unwrap();
        assert!(migrated.sounds_enabled);
        assert_eq!(migrated.hud.mic_shortcut, "Ctrl+Alt+2");

        let mut custom = migrated;
        custom.sounds_enabled = false;
        custom.hud.mic_shortcut = "Ctrl+Shift+M".to_string();
        Database::open(&db.path).unwrap().save_settings(&custom).unwrap();
        db.connect().unwrap().pragma_update(None, "user_version", 3).unwrap();

        let reopened = Database::open(&db.path).unwrap().get_settings().unwrap();
        assert!(!reopened.sounds_enabled);
        assert_eq!(reopened.hud.mic_shortcut, "Ctrl+Shift+M");
    }

    #[test]
    fn export_and_import_backup_roundtrip_and_rejects_invalid_file() {
        let db = temp_db("backup_roundtrip");
        let export_path = db.path.with_file_name("exported.db");
        let bad_path = db.path.with_file_name("bad.db");
        let wird = db.get_dashboard_snapshot().unwrap().wirds.remove(0);
        db.record_tasbeeh(wird.dhikr_id, 42, 0, "", 1.0, false).unwrap();

        db.export_backup(&export_path).unwrap();
        assert!(export_path.exists());

        // Overwrite DB with a fresh count, then restore the exported backup.
        db.record_tasbeeh(wird.dhikr_id, 10, 0, "", 1.0, false).unwrap();
        assert_eq!(db.get_dashboard_snapshot().unwrap().today_total, 52);

        db.import_backup(&export_path).unwrap();
        assert_eq!(db.get_dashboard_snapshot().unwrap().today_total, 42);

        // Reject non-SQLite file cleanly without corrupting current DB.
        std::fs::write(&bad_path, b"not a sqlite database").unwrap();
        assert!(db.import_backup(&bad_path).is_err());
        assert_eq!(db.get_dashboard_snapshot().unwrap().today_total, 42);

        // Reject SQLite DB missing TasbeehPlus tables.
        let wrong_schema = db.path.with_file_name("wrong.db");
        let conn = Connection::open(&wrong_schema).unwrap();
        conn.execute("CREATE TABLE unrelated (id INTEGER);", []).unwrap();
        drop(conn);
        assert!(db.import_backup(&wrong_schema).is_err());
        assert_eq!(db.get_dashboard_snapshot().unwrap().today_total, 42);
    }

    #[test]
    fn restore_default_wirds_adds_only_missing_defaults() {
        let db = temp_db("restore_defaults");
        let mut wirds = db.get_dashboard_snapshot().unwrap().wirds;
        db.delete_wird_goal(wirds.remove(0).goal_id).unwrap();
        db.delete_wird_goal(wirds.remove(0).goal_id).unwrap();
        assert_eq!(db.get_dashboard_snapshot().unwrap().wirds.len(), 3);

        assert_eq!(db.restore_default_wirds().unwrap(), 2);
        assert_eq!(db.get_dashboard_snapshot().unwrap().wirds.len(), 5);
        assert_eq!(db.restore_default_wirds().unwrap(), 0);
    }

    #[test]
    fn import_backup_rejects_triggers_and_views() {
        let db = temp_db("reject_triggers");
        let trigger_db = db.path.with_file_name("with_trigger.db");
        db.export_backup(&trigger_db).unwrap();
        {
            let conn = Connection::open(&trigger_db).unwrap();
            conn.execute(
                "CREATE TRIGGER bad_trig AFTER INSERT ON tasbeeh_logs BEGIN SELECT 1; END;",
                [],
            )
            .unwrap();
        }
        assert!(db.import_backup(&trigger_db).is_err());

        let view_db = db.path.with_file_name("with_view.db");
        db.export_backup(&view_db).unwrap();
        {
            let conn = Connection::open(&view_db).unwrap();
            conn.execute("CREATE VIEW bad_view AS SELECT * FROM dhikrs;", []).unwrap();
        }
        assert!(db.import_backup(&view_db).is_err());
    }

    #[test]
    fn streak_grace_day_protects_single_missed_day_per_week() {
        let db = temp_db("streak_grace");
        let wird = db.get_dashboard_snapshot().unwrap().wirds.remove(0);
        {
            let conn = db.connect().unwrap();
            // Active 4 days ago, 2 days ago (missed 3 days ago), yesterday, today -> 4 active days bridged by 1 grace day!
            for days_ago in [0, 1, 2, 4] {
                conn.execute(
                    "INSERT INTO tasbeeh_logs (dhikr_id, count, source, created_at_utc) VALUES (?1, 10, 0, ?2);",
                    params![wird.dhikr_id, local_day_start_utc(days_ago)],
                )
                .unwrap();
            }
        }
        let snap = db.get_dashboard_snapshot().unwrap();
        assert_eq!(snap.streak_days, 4);
        assert_eq!(snap.grace_days_used_this_week, 1);

        let mut s = db.get_settings().unwrap();
        s.streak_grace_enabled = false;
        db.save_settings(&s).unwrap();
        assert_eq!(db.get_dashboard_snapshot().unwrap().streak_days, 3);
    }

    #[test]
    fn wird_duration_finishes_and_sync_bundle_merges_idempotently() {
        let db = temp_db("sync_bundle");
        let wird = db.get_dashboard_snapshot().unwrap().wirds.remove(0);
        {
            let conn = db.connect().unwrap();
            let old_start = (Local::now().date_naive() - Duration::days(10))
                .format("%Y-%m-%d")
                .to_string();
            conn.execute(
                "UPDATE wird_goals SET target_days = 7, start_date = ?1 WHERE id = ?2;",
                params![old_start, wird.goal_id],
            )
            .unwrap();
        }
        let snap = db.get_dashboard_snapshot().unwrap();
        assert!(snap.wirds.iter().find(|w| w.goal_id == wird.goal_id).unwrap().is_duration_finished);
        db.renew_wird_goal(wird.goal_id).unwrap();
        assert!(
            !db.get_dashboard_snapshot()
                .unwrap()
                .wirds
                .iter()
                .find(|w| w.goal_id == wird.goal_id)
                .unwrap()
                .is_duration_finished
        );

        // Long ambient transcript is truncated for privacy.
        let long_text = "أ".repeat(300);
        db.record_tasbeeh(wird.dhikr_id, 5, 1, &long_text, 1.0, false).unwrap();
        let stored: String = db
            .connect()
            .unwrap()
            .query_row("SELECT raw_transcript FROM tasbeeh_logs ORDER BY id DESC LIMIT 1;", [], |r| r.get(0))
            .unwrap();
        assert!(stored.chars().count() <= MAX_STORED_TRANSCRIPT_CHARS);

        let bundle = db.export_sync_bundle().unwrap();
        assert_eq!(bundle.schema_version, 1);
        // Re-importing same bundle adds zero duplicates.
        assert_eq!(db.import_sync_bundle(&bundle).unwrap(), 0);
        assert_eq!(db.get_dashboard_snapshot().unwrap().today_total, 5);

        // Tampered checksum is rejected.
        let mut tampered = bundle.clone();
        tampered.entries[0].count = 99;
        assert!(db.import_sync_bundle(&tampered).is_err());

        // Queue session resolves every step dhikr id.
        let tpl = db.list_queue_templates().into_iter().next().unwrap();
        let session = db.build_queue_session(&tpl).unwrap();
        assert_eq!(session.steps.len(), tpl.steps.len());
        assert!(session.steps.iter().all(|s| s.dhikr_id > 0));
    }
}
