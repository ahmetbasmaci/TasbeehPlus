import { useEffect, useState } from 'react';
import { Bell, PartyPopper, RefreshCw, RotateCcw, Save } from 'lucide-react';
import { DEFAULT_APP_SETTINGS, ENGINE_MODES } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type { AppSettings } from '../types/models';

export function SettingsPage() {
  const {
    settings,
    microphones,
    refreshMicrophones,
    saveSettings,
    showReminder,
    triggerCelebration,
  } = useTasbeehStore();
  const [draft, setDraft] = useState<AppSettings | null>(settings);
  const [saving, setSaving] = useState(false);
  const [refreshingMics, setRefreshingMics] = useState(false);
  const [savedNotice, setSavedNotice] = useState(false);

  useEffect(() => {
    if (settings) setDraft(settings);
  }, [settings]);

  // Automatically re-scan audio devices (including newly connected Bluetooth headsets!) on entering Settings
  useEffect(() => {
    void refreshMicrophones();
  }, [refreshMicrophones]);

  if (!draft) return null;

  const handleRefreshMics = async () => {
    setRefreshingMics(true);
    try {
      await refreshMicrophones();
    } finally {
      setRefreshingMics(false);
    }
  };

  const handleSave = async () => {
    setSaving(true);
    setSavedNotice(false);
    try {
      await saveSettings(draft);
      setSavedNotice(true);
    } finally {
      setSaving(false);
    }
  };

  const handleResetDefaults = async () => {
    const reset: AppSettings = {
      ...DEFAULT_APP_SETTINGS,
      microphoneDeviceIndex: draft.microphoneDeviceIndex,
    };
    setDraft(reset);
    setSaving(true);
    setSavedNotice(false);
    try {
      await saveSettings(reset);
      setSavedNotice(true);
    } finally {
      setSaving(false);
    }
  };

  const handlePreviewReminder = async () => {
    try {
      await tauriBridge.previewReminderOverlay();
      return;
    } catch {
      // Fallback in-window toast if outside Tauri
    }
    showReminder({
      dhikrName: 'أستغفر الله وأتوب إليه',
      phrase: 'أستغفر الله وأتوب إليه',
      subtitle: 'أنجزت 0 من أصل 100 اليوم — تبقّى 100 لإتمام وردك',
      todayCount: 0,
      dailyTarget: 100,
      remaining: 100,
      allWirdsDone: false,
    });
  };

  const handlePreviewCelebration = async () => {
    try {
      await tauriBridge.previewCelebrationOverlay();
      return;
    } catch {
      // Fallback in-window overlay if outside Tauri
    }
    triggerCelebration({
      dhikrName: 'أستغفر الله وأتوب إليه',
      dailyTarget: 100,
      allWirdsCompleted: false,
    });
  };

  return (
    <div className="space-y-6">
      {/* AI & Audio Engine Section */}
      <section className="p-6 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-5">
        <h2 className="text-base font-bold text-[#ecf3f0]">
          {APP_STRINGS.settings.engineSectionTitle}
        </h2>

        {/* Engine Mode Cards */}
        <div className="space-y-2">
          <span className="block text-xs font-medium text-[#9cb3aa]">
            {APP_STRINGS.settings.engineModeLabel}
          </span>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            <button
              type="button"
              onClick={() => setDraft({ ...draft, engineMode: ENGINE_MODES.TURBO_GPU })}
              className={`text-right p-4 rounded-xl border transition-colors space-y-1 cursor-pointer ${
                draft.engineMode === ENGINE_MODES.TURBO_GPU
                  ? 'bg-emerald-500/10 border-emerald-500/45'
                  : 'bg-[#090d10] border-white/[0.08] hover:border-white/20'
              }`}
            >
              <div className="text-sm font-bold text-emerald-400">
                {APP_STRINGS.settings.engineTurboTitle}
              </div>
              <p className="text-xs text-[#9cb3aa] leading-relaxed">
                {APP_STRINGS.settings.engineTurboDesc}
              </p>
            </button>

            <button
              type="button"
              onClick={() => setDraft({ ...draft, engineMode: ENGINE_MODES.FINETUNED_BASE })}
              className={`text-right p-4 rounded-xl border transition-colors space-y-1 cursor-pointer ${
                draft.engineMode === ENGINE_MODES.FINETUNED_BASE
                  ? 'bg-emerald-500/10 border-emerald-500/45'
                  : 'bg-[#090d10] border-white/[0.08] hover:border-white/20'
              }`}
            >
              <div className="text-sm font-bold text-[#ecf3f0]">
                {APP_STRINGS.settings.engineBaseTitle}
              </div>
              <p className="text-xs text-[#9cb3aa] leading-relaxed">
                {APP_STRINGS.settings.engineBaseDesc}
              </p>
            </button>
          </div>
        </div>

        {/* Microphone Selector + Live Bluetooth Refresh */}
        <div className="space-y-1.5">
          <div className="flex items-center justify-between gap-2">
            <label htmlFor="mic-select" className="block text-xs font-medium text-[#9cb3aa]">
              {APP_STRINGS.settings.micLabel}
            </label>
            <button
              type="button"
              onClick={() => void handleRefreshMics()}
              className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-xs text-emerald-400 cursor-pointer"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${refreshingMics ? 'animate-spin' : ''}`} />
              <span>تحديث الميكروفونات</span>
            </button>
          </div>
          <select
            id="mic-select"
            value={draft.microphoneDeviceIndex}
            onChange={(e) => setDraft({ ...draft, microphoneDeviceIndex: Number(e.target.value) })}
            className="w-full px-3.5 py-2.5 rounded-xl bg-[#090d10] border border-white/[0.12] text-sm text-[#ecf3f0]"
          >
            {microphones.map((m) => (
              <option key={m.index} value={m.index}>
                {m.name} {m.isDefault ? '(الافتراضي)' : ''}
              </option>
            ))}
          </select>
          <p className="text-[11px] text-[#9cb3aa]">
            لسماعات البلوتوث (مثل HAVIT Hands-Free): وصّل السماعة ثم اضغط «تحديث الميكروفونات» واخترها من القائمة، ثم اضغط «حفظ الإعدادات».
          </p>
        </div>

        {/* Sliders with clear inline Arabic guidance */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-5">
          <label className="space-y-2 text-xs">
            <div className="flex justify-between">
              <span className="text-[#ecf3f0] font-medium">{APP_STRINGS.settings.vadSilenceLabel}</span>
              <span className="font-bold tabular-nums text-emerald-400">
                {draft.vadMinSilenceMs} ms
              </span>
            </div>
            <input
              type="range"
              min={150}
              max={600}
              step={10}
              value={draft.vadMinSilenceMs}
              onChange={(e) => setDraft({ ...draft, vadMinSilenceMs: Number(e.target.value) })}
              className="w-full"
            />
            <p className="text-[11px] text-[#9cb3aa]">
              مدة السكوت قبل بدء التفريغ: قيمة أقل (180–220ms) = استجابة فورية أسرع.
            </p>
          </label>

          <label className="space-y-2 text-xs">
            <div className="flex justify-between">
              <span className="text-[#ecf3f0] font-medium">{APP_STRINGS.settings.vadThresholdLabel}</span>
              <span className="font-bold tabular-nums text-emerald-400">
                {draft.vadThreshold.toFixed(2)}
              </span>
            </div>
            <input
              type="range"
              min={0.15}
              max={0.75}
              step={0.05}
              value={draft.vadThreshold}
              onChange={(e) => setDraft({ ...draft, vadThreshold: Number(e.target.value) })}
              className="w-full"
            />
            <p className="text-[11px] text-[#9cb3aa]">
              عتبة تمييز الكلام عن الضوضاء: قيمة أقل (0.20–0.30) تلتقط الهمس الخفيف بسهولة.
            </p>
          </label>

          <label className="space-y-2 text-xs">
            <div className="flex justify-between">
              <span className="text-[#ecf3f0] font-medium">{APP_STRINGS.settings.speakerThresholdLabel}</span>
              <span className="font-bold tabular-nums text-emerald-400">
                {draft.speakerThreshold.toFixed(2)}
              </span>
            </div>
            <input
              type="range"
              min={0.2}
              max={0.8}
              step={0.02}
              value={draft.speakerThreshold}
              onChange={(e) => setDraft({ ...draft, speakerThreshold: Number(e.target.value) })}
              className="w-full"
            />
            <p className="text-[11px] text-[#9cb3aa]">
              تشدد مطابقة بصمتك الصوتية: خفّضها قليلاً (~0.34) عند استخدام سماعة بلوتوث.
            </p>
          </label>

          <label className="space-y-2 text-xs">
            <div className="flex justify-between">
              <span className="text-[#ecf3f0] font-medium">{APP_STRINGS.settings.fuzzyThresholdLabel}</span>
              <span className="font-bold tabular-nums text-emerald-400">
                {draft.fuzzyMatchThreshold.toFixed(2)}
              </span>
            </div>
            <input
              type="range"
              min={0.55}
              max={0.9}
              step={0.02}
              value={draft.fuzzyMatchThreshold}
              onChange={(e) => setDraft({ ...draft, fuzzyMatchThreshold: Number(e.target.value) })}
              className="w-full"
            />
            <p className="text-[11px] text-[#9cb3aa]">
              مرونة المطابقة الصوتية والمعنوية: الافتراضي 0.72 متوازن بين الدقة والسرعة.
            </p>
          </label>
        </div>

        <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
          <input
            type="checkbox"
            checked={draft.speakerVerificationEnabled}
            onChange={(e) => setDraft({ ...draft, speakerVerificationEnabled: e.target.checked })}
            className="w-4 h-4 rounded accent-emerald-500"
          />
          <span>{APP_STRINGS.settings.speakerVerifyLabel}</span>
        </label>
      </section>

      {/* Reminders & Tray Section */}
      <section className="p-6 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-4">
        <h2 className="text-base font-bold text-[#ecf3f0]">
          {APP_STRINGS.settings.remindersSectionTitle}
        </h2>

        <div className="space-y-3">
          <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
            <input
              type="checkbox"
              checked={draft.remindersEnabled}
              onChange={(e) => setDraft({ ...draft, remindersEnabled: e.target.checked })}
              className="w-4 h-4 rounded accent-emerald-500"
            />
            <span>{APP_STRINGS.settings.remindersEnabledLabel}</span>
          </label>

          <div className="space-y-1.5 max-w-sm">
            <label htmlFor="reminder-prio" className="block text-xs font-medium text-[#9cb3aa]">
              {APP_STRINGS.settings.reminderPriorityLabel}
            </label>
            <select
              id="reminder-prio"
              value={draft.reminderPriority}
              onChange={(e) => setDraft({ ...draft, reminderPriority: Number(e.target.value) })}
              className="w-full px-3.5 py-2.5 rounded-xl bg-[#090d10] border border-white/[0.12] text-sm text-[#ecf3f0]"
            >
              <option value={0}>{APP_STRINGS.settings.priorityLow}</option>
              <option value={1}>{APP_STRINGS.settings.priorityMedium}</option>
              <option value={2}>{APP_STRINGS.settings.priorityHigh}</option>
            </select>
          </div>

          <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
            <input
              type="checkbox"
              checked={draft.celebrationsEnabled}
              onChange={(e) => setDraft({ ...draft, celebrationsEnabled: e.target.checked })}
              className="w-4 h-4 rounded accent-emerald-500"
            />
            <span>{APP_STRINGS.settings.celebrationsLabel}</span>
          </label>

          <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
            <input
              type="checkbox"
              checked={draft.minimizeToTray}
              onChange={(e) => setDraft({ ...draft, minimizeToTray: e.target.checked })}
              className="w-4 h-4 rounded accent-emerald-500"
            />
            <span>{APP_STRINGS.settings.minimizeToTrayLabel}</span>
          </label>
        </div>

        <div className="flex flex-wrap items-center gap-3 pt-2">
          <button
            type="button"
            disabled={saving}
            onClick={() => void handleSave()}
            className="inline-flex items-center gap-2 min-h-[44px] px-5 py-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-45 text-white text-sm font-semibold transition-colors cursor-pointer"
          >
            <Save className="w-4 h-4" />
            <span>{APP_STRINGS.actions.saveSettings}</span>
          </button>

          <button
            type="button"
            disabled={saving}
            onClick={() => void handleResetDefaults()}
            className="inline-flex items-center gap-2 min-h-[44px] px-4 py-2.5 rounded-xl bg-[#162026] hover:bg-[#1c2830] disabled:opacity-45 border border-white/[0.08] text-xs font-medium text-[#ecf3f0] cursor-pointer"
          >
            <RotateCcw className="w-4 h-4 text-[#9cb3aa]" />
            <span>استعادة الافتراضي</span>
          </button>

          <button
            type="button"
            onClick={() => void handlePreviewReminder()}
            className="inline-flex items-center gap-2 min-h-[44px] px-4 py-2.5 rounded-xl bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-xs font-medium text-[#ecf3f0] cursor-pointer"
          >
            <Bell className="w-4 h-4 text-emerald-400" />
            <span>{APP_STRINGS.actions.testReminder}</span>
          </button>

          <button
            type="button"
            onClick={() => void handlePreviewCelebration()}
            className="inline-flex items-center gap-2 min-h-[44px] px-4 py-2.5 rounded-xl bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-xs font-medium text-[#f3c872] cursor-pointer"
          >
            <PartyPopper className="w-4 h-4" />
            <span>{APP_STRINGS.actions.testCelebration}</span>
          </button>

          {savedNotice && (
            <span className="text-xs font-medium text-emerald-400">
              {APP_STRINGS.settings.savedMessage}
            </span>
          )}
        </div>
      </section>
    </div>
  );
}
