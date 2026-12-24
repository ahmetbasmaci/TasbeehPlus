import { useEffect, useState } from 'react';
import {
  ArrowLeftRight,
  Bell,
  ChevronDown,
  ChevronUp,
  Cpu,
  Keyboard,
  Layers,
  Lock,
  Move,
  PartyPopper,
  RefreshCw,
  RotateCcw,
  Save,
} from 'lucide-react';
import { DEFAULT_APP_SETTINGS, DEFAULT_HUD_SETTINGS, ENGINE_MODES } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type {
  AppSettings,
  HudAccent,
  HudLayout,
  HudPosition,
  HudScale,
  HudSettings,
} from '../types/models';

type SectionId = 'hud' | 'engine' | 'reminders';

const SETTINGS_SECTIONS_STORAGE_KEY = 'tasbeehplus.settings.openSections';

const HUD_LAYOUT_OPTIONS: ReadonlyArray<{
  value: HudLayout;
  title: string;
  desc: string;
}> = [
  {
    value: 'detailed',
    title: APP_STRINGS.hud.layoutDetailedTitle,
    desc: APP_STRINGS.hud.layoutDetailedDesc,
  },
  {
    value: 'compact',
    title: APP_STRINGS.hud.layoutCompactTitle,
    desc: APP_STRINGS.hud.layoutCompactDesc,
  },
  {
    value: 'minimal',
    title: APP_STRINGS.hud.layoutMinimalTitle,
    desc: APP_STRINGS.hud.layoutMinimalDesc,
  },
];

// Ordered visually for RTL 2x2 grid: Col 1 = Right side of monitor, Col 2 = Left side of monitor
const HUD_CORNER_OPTIONS: ReadonlyArray<{ value: HudPosition; label: string }> = [
  { value: 'top-right', label: APP_STRINGS.hud.posTopRight },
  { value: 'top-left', label: APP_STRINGS.hud.posTopLeft },
  { value: 'bottom-right', label: APP_STRINGS.hud.posBottomRight },
  { value: 'bottom-left', label: APP_STRINGS.hud.posBottomLeft },
];

const HUD_SCALE_OPTIONS: ReadonlyArray<{ value: HudScale; label: string }> = [
  { value: 'sm', label: APP_STRINGS.hud.scaleSm },
  { value: 'md', label: APP_STRINGS.hud.scaleMd },
  { value: 'lg', label: APP_STRINGS.hud.scaleLg },
];

const HUD_ACCENT_OPTIONS: ReadonlyArray<{ value: HudAccent; label: string; swatch: string }> = [
  { value: 'emerald', label: APP_STRINGS.hud.accentEmerald, swatch: '#10b981' },
  { value: 'gold', label: APP_STRINGS.hud.accentGold, swatch: '#d4a853' },
  { value: 'obsidian', label: APP_STRINGS.hud.accentObsidian, swatch: '#cbd5e1' },
];

function loadInitialOpenSections(): Record<SectionId, boolean> {
  try {
    const raw = localStorage.getItem(SETTINGS_SECTIONS_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<Record<SectionId, boolean>>;
      return {
        hud: parsed.hud ?? true,
        engine: parsed.engine ?? true,
        reminders: parsed.reminders ?? true,
      };
    }
  } catch {
    // Ignore storage errors
  }
  return { hud: true, engine: true, reminders: true };
}

function formatKeyEventToShortcut(e: KeyboardEvent): string | null {
  const ignoreCodes = new Set([
    'ControlLeft',
    'ControlRight',
    'ShiftLeft',
    'ShiftRight',
    'AltLeft',
    'AltRight',
    'MetaLeft',
    'MetaRight',
  ]);
  if (ignoreCodes.has(e.code)) return null;

  let keyPart: string | null = null;
  if (/^Digit[0-9]$/.test(e.code)) {
    keyPart = e.code.slice(5);
  } else if (/^Numpad[0-9]$/.test(e.code)) {
    keyPart = e.code.slice(6);
  } else if (/^Key[A-Z]$/.test(e.code)) {
    keyPart = e.code.slice(3);
  } else if (/^F([1-9]|1[0-2])$/.test(e.code)) {
    keyPart = e.code;
  } else if (
    ['Space', 'Tab', 'Home', 'End', 'Insert', 'Delete', 'PageUp', 'PageDown'].includes(e.code)
  ) {
    keyPart = e.code;
  }

  if (!keyPart) return null;

  const parts: string[] = [];
  if (e.ctrlKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push('Shift');

  const isFnKey = /^F([1-9]|1[0-2])$/.test(keyPart);
  if (!isFnKey && parts.length === 0) return null;

  parts.push(keyPart);
  return parts.join('+');
}

export function SettingsPage() {
  const {
    settings,
    microphones,
    hydrate,
    refreshMicrophones,
    saveSettings,
    updateHudSettings,
    showReminder,
    triggerCelebration,
  } = useTasbeehStore();

  const [draft, setDraft] = useState<AppSettings | null>(settings);
  const [saving, setSaving] = useState(false);
  const [refreshingMics, setRefreshingMics] = useState(false);
  const [savedNotice, setSavedNotice] = useState(false);
  const [recordingShortcut, setRecordingShortcut] = useState(false);
  const [shortcutError, setShortcutError] = useState<string | null>(null);
  const [openSections, setOpenSections] = useState<Record<SectionId, boolean>>(
    loadInitialOpenSections,
  );

  useEffect(() => {
    if (settings) {
      setDraft({
        ...settings,
        hud: { ...DEFAULT_HUD_SETTINGS, ...(settings.hud ?? {}) },
      });
    } else {
      void hydrate();
    }
  }, [settings, hydrate]);

  useEffect(() => {
    void refreshMicrophones();
  }, [refreshMicrophones]);

  useEffect(() => {
    try {
      localStorage.setItem(SETTINGS_SECTIONS_STORAGE_KEY, JSON.stringify(openSections));
    } catch {
      // Ignore storage errors
    }
  }, [openSections]);

  // Interactive global shortcut capture listener
  useEffect(() => {
    if (!recordingShortcut || !draft) return;

    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.key === 'Escape') {
        setRecordingShortcut(false);
        setShortcutError(null);
        return;
      }

      const formatted = formatKeyEventToShortcut(e);
      if (!formatted) return;

      setRecordingShortcut(false);
      setShortcutError(null);

      const nextHud: HudSettings = {
        ...DEFAULT_HUD_SETTINGS,
        ...(draft.hud ?? {}),
        toggleShortcut: formatted,
      };
      setDraft((prev) => (prev ? { ...prev, hud: nextHud } : prev));
      void updateHudSettings(nextHud).catch((err) => {
        setShortcutError(String(err));
      });
    };

    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [recordingShortcut, draft, updateHudSettings]);

  if (!draft) {
    return (
      <div className="p-8 rounded-2xl bg-[#10171c] border border-white/[0.08] text-center space-y-2">
        <p className="text-sm font-semibold text-[#ecf3f0]">{APP_STRINGS.status.initializing}</p>
        <button
          type="button"
          onClick={() => void hydrate()}
          className="px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold cursor-pointer"
        >
          إعادة المحاولة
        </button>
      </div>
    );
  }

  const hud: HudSettings = { ...DEFAULT_HUD_SETTINGS, ...(draft.hud ?? {}) };

  const toggleSection = (id: SectionId) => {
    setOpenSections((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  const setAllSections = (open: boolean) => {
    setOpenSections({ hud: open, engine: open, reminders: open });
  };

  const patchHudLive = (patch: Partial<HudSettings>) => {
    setShortcutError(null);
    const nextHud: HudSettings = { ...hud, ...patch };
    setDraft((prev) => (prev ? { ...prev, hud: nextHud } : prev));
    void updateHudSettings(nextHud).catch((err) => {
      setShortcutError(String(err));
    });
  };

  const handleFlipHudSide = async () => {
    try {
      const updated = await tauriBridge.flipHudSide();
      setDraft(updated);
    } catch {
      // Ignore transient error
    }
  };

  const handleToggleHudCollapse = async () => {
    try {
      const updated = await tauriBridge.toggleHudCollapse();
      setDraft(updated);
    } catch {
      // Ignore transient error
    }
  };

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
    setShortcutError(null);
    try {
      await saveSettings(draft);
      setSavedNotice(true);
    } catch (err) {
      setShortcutError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleResetDefaults = async () => {
    const reset: AppSettings = {
      ...DEFAULT_APP_SETTINGS,
      hud: { ...DEFAULT_HUD_SETTINGS },
      microphoneDeviceIndex: draft.microphoneDeviceIndex,
    };
    setDraft(reset);
    setSaving(true);
    setSavedNotice(false);
    setShortcutError(null);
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

  const shortcutKeys = hud.toggleShortcut
    ? hud.toggleShortcut.split('+').map((k) => k.trim()).filter(Boolean)
    : [];

  return (
    <div className="space-y-4">
      {/* Settings Layout Customization Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 px-1">
        <p className="text-xs text-[#9cb3aa]">{APP_STRINGS.hud.settingsCustomizeHint}</p>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setAllSections(true)}
            className="px-2.5 py-1 rounded-lg bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-[11px] font-medium text-[#9cb3aa] hover:text-[#ecf3f0] transition-colors cursor-pointer"
          >
            {APP_STRINGS.hud.expandAllSections}
          </button>
          <button
            type="button"
            onClick={() => setAllSections(false)}
            className="px-2.5 py-1 rounded-lg bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-[11px] font-medium text-[#9cb3aa] hover:text-[#ecf3f0] transition-colors cursor-pointer"
          >
            {APP_STRINGS.hud.collapseAllSections}
          </button>
        </div>
      </div>

      {/* SECTION 1: Always-on-Top Desktop Live HUD (Instant Real-Time Customization) */}
      <section className="rounded-2xl bg-[#10171c] border border-emerald-500/20 overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-3 px-6 py-4 bg-[#121c22]/60">
          <button
            type="button"
            onClick={() => toggleSection('hud')}
            className="flex items-center gap-3 text-right flex-1 min-w-0 cursor-pointer"
          >
            <div className="w-9 h-9 rounded-xl bg-emerald-500/15 border border-emerald-500/30 flex items-center justify-center text-emerald-400 flex-shrink-0">
              <Layers className="w-4 h-4" strokeWidth={1.9} />
            </div>
            <div className="min-w-0">
              <h2 className="text-base font-bold text-[#ecf3f0] truncate">
                {APP_STRINGS.hud.sectionTitle}
              </h2>
              <p className="text-xs text-[#9cb3aa] truncate">{APP_STRINGS.hud.sectionSubtitle}</p>
            </div>
            <span className="p-1.5 rounded-lg text-[#9cb3aa] hover:text-[#ecf3f0] flex-shrink-0">
              {openSections.hud ? (
                <ChevronUp className="w-4 h-4" />
              ) : (
                <ChevronDown className="w-4 h-4" />
              )}
            </span>
          </button>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void handleFlipHudSide()}
              title={APP_STRINGS.hud.flipSideBtn}
              className="inline-flex items-center gap-1.5 min-h-[36px] px-3 py-1.5 rounded-xl bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-xs font-semibold text-[#ecf3f0] transition-colors cursor-pointer"
            >
              <ArrowLeftRight className="w-3.5 h-3.5 text-emerald-400" />
              <span>يمين / يسار</span>
            </button>

            <button
              type="button"
              onClick={() => void handleToggleHudCollapse()}
              className="inline-flex items-center gap-1.5 min-h-[36px] px-3 py-1.5 rounded-xl bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-xs font-semibold text-[#ecf3f0] transition-colors cursor-pointer"
            >
              {hud.collapsed ? (
                <ChevronDown className="w-3.5 h-3.5 text-[#f3c872]" />
              ) : (
                <ChevronUp className="w-3.5 h-3.5 text-[#f3c872]" />
              )}
              <span>{hud.collapsed ? 'توسيع' : 'طي'}</span>
            </button>

            <button
              type="button"
              onClick={() => patchHudLive({ enabled: !hud.enabled })}
              className={`inline-flex items-center gap-2 min-h-[36px] px-3.5 py-1.5 rounded-xl border text-xs font-bold transition-colors cursor-pointer ${
                hud.enabled
                  ? 'bg-emerald-600 hover:bg-emerald-500 border-emerald-400/40 text-white'
                  : 'bg-[#162026] hover:bg-[#1c2830] border-white/[0.10] text-[#9cb3aa]'
              }`}
            >
              <span
                className={`w-2 h-2 rounded-full ${hud.enabled ? 'bg-white' : 'bg-[#6c857c]'}`}
              />
              <span>
                {hud.enabled ? APP_STRINGS.hud.toggleBtnOn : APP_STRINGS.hud.toggleBtnOff}
              </span>
            </button>
          </div>
        </div>

        {openSections.hud && (
          <div className="p-6 pt-5 border-t border-white/[0.06] space-y-5">
            {/* Global Show/Hide Keyboard Shortcut Recorder */}
            <div className="p-4 rounded-xl bg-[#090d10] border border-white/[0.08] space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-center gap-2 text-xs font-bold text-[#ecf3f0]">
                  <Keyboard className="w-4 h-4 text-emerald-400" />
                  <span>{APP_STRINGS.hud.shortcutLabel}</span>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  {/* Current Shortcut Keycap Display */}
                  <div
                    dir="ltr"
                    className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-[#10171c] border border-white/[0.12] min-w-[96px] justify-center"
                  >
                    {recordingShortcut ? (
                      <span dir="rtl" className="text-[11px] font-bold text-[#f3c872] animate-pulse">
                        {APP_STRINGS.hud.shortcutListening}
                      </span>
                    ) : shortcutKeys.length > 0 ? (
                      shortcutKeys.map((k, idx) => (
                        <span key={idx} className="inline-flex items-center gap-1">
                          <kbd className="px-1.5 py-0.5 rounded bg-[#162026] border border-white/15 text-[11px] font-bold text-emerald-300 font-mono">
                            {k}
                          </kbd>
                          {idx < shortcutKeys.length - 1 && (
                            <span className="text-[10px] text-[#6c857c]">+</span>
                          )}
                        </span>
                      ))
                    ) : (
                      <span dir="rtl" className="text-[11px] text-[#9cb3aa]">
                        {APP_STRINGS.hud.shortcutDisabledBadge}
                      </span>
                    )}
                  </div>

                  <button
                    type="button"
                    onClick={() => {
                      setShortcutError(null);
                      setRecordingShortcut((prev) => !prev);
                    }}
                    className={`px-3 py-1.5 rounded-lg border text-xs font-semibold transition-colors cursor-pointer ${
                      recordingShortcut
                        ? 'bg-[#d4a853]/20 border-[#d4a853]/50 text-[#f3c872]'
                        : 'bg-emerald-600/20 hover:bg-emerald-600/30 border-emerald-500/35 text-emerald-300'
                    }`}
                  >
                    {recordingShortcut ? 'إلغاء' : APP_STRINGS.hud.shortcutRecordBtn}
                  </button>

                  <button
                    type="button"
                    onClick={() => {
                      setRecordingShortcut(false);
                      patchHudLive({ toggleShortcut: DEFAULT_HUD_SETTINGS.toggleShortcut });
                    }}
                    className="px-2.5 py-1.5 rounded-lg bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-[11px] font-medium text-[#9cb3aa] hover:text-[#ecf3f0] cursor-pointer"
                  >
                    {APP_STRINGS.hud.shortcutResetBtn}
                  </button>

                  <button
                    type="button"
                    onClick={() => {
                      setRecordingShortcut(false);
                      patchHudLive({ toggleShortcut: '' });
                    }}
                    className="px-2.5 py-1.5 rounded-lg bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-[11px] font-medium text-[#9cb3aa] hover:text-red-300 cursor-pointer"
                  >
                    {APP_STRINGS.hud.shortcutDisableBtn}
                  </button>
                </div>
              </div>

              <p className="text-[11px] text-[#9cb3aa]">{APP_STRINGS.hud.shortcutHint}</p>

              {shortcutError && (
                <div className="text-xs font-medium text-red-300 bg-red-500/10 border border-red-500/25 rounded-lg px-3 py-2">
                  {shortcutError}
                </div>
              )}
            </div>

            {/* Layout Selector Cards */}
            <div className="space-y-2">
              <span className="block text-xs font-medium text-[#9cb3aa]">
                {APP_STRINGS.hud.layoutLabel}
              </span>
              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                {HUD_LAYOUT_OPTIONS.map((opt) => {
                  const selected = hud.layout === opt.value;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      onClick={() =>
                        patchHudLive({ layout: opt.value, enabled: true, collapsed: false })
                      }
                      className={`text-right p-3.5 rounded-xl border transition-colors space-y-2 cursor-pointer ${
                        selected
                          ? 'bg-emerald-500/12 border-emerald-500/45'
                          : 'bg-[#090d10] border-white/[0.08] hover:border-white/20'
                      }`}
                    >
                      <div className="h-9 rounded-lg bg-[#0d1418] border border-white/[0.07] p-1.5 flex flex-col justify-center gap-1">
                        {opt.value === 'detailed' && (
                          <>
                            <div className="flex justify-between items-center">
                              <span className="h-1.5 w-10 rounded-full bg-emerald-400/70" />
                              <span className="h-1.5 w-5 rounded-full bg-[#d4a853]/70" />
                            </div>
                            <span className="h-1.5 w-full rounded-full bg-white/15" />
                            <span className="h-1 w-3/4 rounded-full bg-emerald-500/50" />
                          </>
                        )}
                        {opt.value === 'compact' && (
                          <>
                            <div className="flex justify-between items-center">
                              <span className="h-1.5 w-12 rounded-full bg-emerald-400/70" />
                              <span className="h-1.5 w-7 rounded-full bg-[#d4a853]/70" />
                            </div>
                            <span className="h-1.5 w-5/6 rounded-full bg-emerald-500/45" />
                          </>
                        )}
                        {opt.value === 'minimal' && (
                          <div className="flex justify-between items-center px-1">
                            <span className="h-2 w-2 rounded-full bg-emerald-400" />
                            <span className="h-1.5 w-12 rounded-full bg-white/25" />
                            <span className="h-2 w-6 rounded-md bg-emerald-500/40" />
                          </div>
                        )}
                      </div>
                      <div
                        className={`text-xs font-bold ${
                          selected ? 'text-emerald-300' : 'text-[#ecf3f0]'
                        }`}
                      >
                        {opt.title}
                      </div>
                      <p className="text-[11px] text-[#9cb3aa] leading-relaxed">{opt.desc}</p>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Position, Opacity, Scale, and Theme Grid */}
            <div className="grid grid-cols-1 md:grid-cols-2 gap-5">
              {/* 2x2 Physical Screen Corner Picker */}
              <div className="space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-medium text-[#9cb3aa]">
                    {APP_STRINGS.hud.positionLabel}
                  </span>
                  {hud.position === 'custom' && (
                    <span className="text-[10px] font-semibold px-2 py-0.5 rounded-full bg-[#d4a853]/15 text-[#f3c872] border border-[#d4a853]/30">
                      {APP_STRINGS.hud.posCustomBadge}
                    </span>
                  )}
                </div>
                <div className="grid grid-cols-2 gap-2 p-2.5 rounded-xl bg-[#090d10] border border-white/[0.08]">
                  {HUD_CORNER_OPTIONS.map((corner) => {
                    const selected = hud.position === corner.value;
                    return (
                      <button
                        key={corner.value}
                        type="button"
                        onClick={() => patchHudLive({ position: corner.value, enabled: true })}
                        className={`px-3 py-2 rounded-lg text-xs font-semibold border transition-colors cursor-pointer ${
                          selected
                            ? 'bg-emerald-500/15 border-emerald-500/45 text-emerald-300'
                            : 'bg-[#10171c] border-white/[0.06] text-[#9cb3aa] hover:text-[#ecf3f0] hover:border-white/15'
                        }`}
                      >
                        {corner.label}
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Opacity + Scale + Theme Accent */}
              <div className="space-y-4">
                <label className="block space-y-2 text-xs">
                  <div className="flex justify-between">
                    <span className="text-[#ecf3f0] font-medium">
                      {APP_STRINGS.hud.opacityLabel}
                    </span>
                    <span className="font-bold tabular-nums text-emerald-400">
                      {Math.round(hud.opacity * 100)}%
                    </span>
                  </div>
                  <input
                    type="range"
                    min={0.25}
                    max={1.0}
                    step={0.05}
                    value={hud.opacity}
                    onChange={(e) => patchHudLive({ opacity: Number(e.target.value) })}
                    className="w-full"
                  />
                </label>

                <div className="grid grid-cols-2 gap-3">
                  <div className="space-y-1.5">
                    <span className="block text-xs font-medium text-[#9cb3aa]">
                      {APP_STRINGS.hud.scaleLabel}
                    </span>
                    <div className="grid grid-cols-3 gap-1 p-1 rounded-xl bg-[#090d10] border border-white/[0.08]">
                      {HUD_SCALE_OPTIONS.map((opt) => (
                        <button
                          key={opt.value}
                          type="button"
                          onClick={() => patchHudLive({ scale: opt.value })}
                          className={`py-1.5 rounded-lg text-[11px] font-semibold transition-colors cursor-pointer ${
                            hud.scale === opt.value
                              ? 'bg-emerald-600 text-white'
                              : 'text-[#9cb3aa] hover:text-[#ecf3f0]'
                          }`}
                        >
                          {opt.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="space-y-1.5">
                    <span className="block text-xs font-medium text-[#9cb3aa]">
                      {APP_STRINGS.hud.accentLabel}
                    </span>
                    <div className="grid grid-cols-3 gap-1 p-1 rounded-xl bg-[#090d10] border border-white/[0.08]">
                      {HUD_ACCENT_OPTIONS.map((opt) => (
                        <button
                          key={opt.value}
                          type="button"
                          onClick={() => patchHudLive({ accent: opt.value })}
                          className={`inline-flex items-center justify-center gap-1 py-1.5 px-1 rounded-lg text-[10px] font-semibold transition-colors cursor-pointer ${
                            hud.accent === opt.value
                              ? 'bg-[#162026] text-[#ecf3f0] border border-white/15'
                              : 'text-[#9cb3aa] hover:text-[#ecf3f0] border border-transparent'
                          }`}
                        >
                          <span
                            className="w-2 h-2 rounded-full flex-shrink-0"
                            style={{ backgroundColor: opt.swatch }}
                          />
                          <span className="truncate">{opt.label.split(' ')[0]}</span>
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              </div>
            </div>

            {/* Click-through Lock + Telemetry Display Toggles */}
            <div className="space-y-3 pt-2 border-t border-white/[0.06]">
              <div className="space-y-1">
                <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={hud.clickThrough}
                    onChange={(e) => patchHudLive({ clickThrough: e.target.checked })}
                    className="w-4 h-4 rounded accent-emerald-500"
                  />
                  <span className="inline-flex items-center gap-1.5">
                    {hud.clickThrough ? (
                      <Lock className="w-3.5 h-3.5 text-emerald-400" />
                    ) : (
                      <Move className="w-3.5 h-3.5 text-[#f3c872]" />
                    )}
                    <span>{APP_STRINGS.hud.clickThroughLabel}</span>
                  </span>
                </label>
                <p className="text-[11px] text-[#9cb3aa] pr-7">{APP_STRINGS.hud.clickThroughHint}</p>
              </div>

              <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
                <input
                  type="checkbox"
                  checked={hud.collapsed}
                  onChange={(e) => patchHudLive({ collapsed: e.target.checked })}
                  className="w-4 h-4 rounded accent-emerald-500"
                />
                <span>{APP_STRINGS.hud.collapsedLabel}</span>
              </label>

              <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
                <input
                  type="checkbox"
                  checked={hud.showTranscript}
                  onChange={(e) => patchHudLive({ showTranscript: e.target.checked })}
                  className="w-4 h-4 rounded accent-emerald-500"
                />
                <span>{APP_STRINGS.hud.showTranscriptLabel}</span>
              </label>

              {hud.layout === 'detailed' && (
                <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={hud.showWirds}
                    onChange={(e) => patchHudLive({ showWirds: e.target.checked })}
                    className="w-4 h-4 rounded accent-emerald-500"
                  />
                  <span>{APP_STRINGS.hud.showWirdsLabel}</span>
                </label>
              )}
            </div>
          </div>
        )}
      </section>

      {/* SECTION 2: AI & Audio Engine Section (Collapsible) */}
      <section className="rounded-2xl bg-[#10171c] border border-white/[0.08] overflow-hidden">
        <button
          type="button"
          onClick={() => toggleSection('engine')}
          className="w-full flex items-center justify-between gap-3 px-6 py-4 text-right hover:bg-white/[0.02] transition-colors cursor-pointer"
        >
          <div className="flex items-center gap-3">
            <div className="w-9 h-9 rounded-xl bg-[#162026] border border-white/[0.08] flex items-center justify-center text-emerald-400 flex-shrink-0">
              <Cpu className="w-4 h-4" strokeWidth={1.8} />
            </div>
            <h2 className="text-base font-bold text-[#ecf3f0]">
              {APP_STRINGS.settings.engineSectionTitle}
            </h2>
          </div>
          <span className="p-1.5 rounded-lg text-[#9cb3aa]">
            {openSections.engine ? (
              <ChevronUp className="w-4 h-4" />
            ) : (
              <ChevronDown className="w-4 h-4" />
            )}
          </span>
        </button>

        {openSections.engine && (
          <div className="p-6 pt-5 border-t border-white/[0.06] space-y-5">
            {/* Engine Mode Cards */}
            <div className="space-y-2">
              <span className="block text-xs font-medium text-[#9cb3aa]">
                {APP_STRINGS.settings.engineModeLabel}
              </span>
              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                <button
                  type="button"
                  onClick={() => setDraft({ ...draft, engineMode: ENGINE_MODES.PRO_HYBRID })}
                  className={`text-right p-4 rounded-xl border transition-colors space-y-1 cursor-pointer ${
                    draft.engineMode === ENGINE_MODES.PRO_HYBRID
                      ? 'bg-emerald-500/12 border-emerald-500/50'
                      : 'bg-[#090d10] border-white/[0.08] hover:border-white/20'
                  }`}
                >
                  <div className="text-sm font-bold text-emerald-400">
                    {APP_STRINGS.settings.engineProHybridTitle}
                  </div>
                  <p className="text-xs text-[#9cb3aa] leading-relaxed">
                    {APP_STRINGS.settings.engineProHybridDesc}
                  </p>
                </button>

                <button
                  type="button"
                  onClick={() =>
                    setDraft({ ...draft, engineMode: ENGINE_MODES.FASTCONFORMER_UNIVERSAL })
                  }
                  className={`text-right p-4 rounded-xl border transition-colors space-y-1 cursor-pointer ${
                    draft.engineMode === ENGINE_MODES.FASTCONFORMER_UNIVERSAL
                      ? 'bg-emerald-500/12 border-emerald-500/50'
                      : 'bg-[#090d10] border-white/[0.08] hover:border-white/20'
                  }`}
                >
                  <div className="text-sm font-bold text-[#ecf3f0]">
                    {APP_STRINGS.settings.engineFastConformerTitle}
                  </div>
                  <p className="text-xs text-[#9cb3aa] leading-relaxed">
                    {APP_STRINGS.settings.engineFastConformerDesc}
                  </p>
                </button>

                <button
                  type="button"
                  onClick={() =>
                    setDraft({ ...draft, engineMode: ENGINE_MODES.WHISPER_TURBO_PRO })
                  }
                  className={`text-right p-4 rounded-xl border transition-colors space-y-1 cursor-pointer ${
                    draft.engineMode === ENGINE_MODES.WHISPER_TURBO_PRO
                      ? 'bg-[#d4a853]/12 border-[#d4a853]/50'
                      : 'bg-[#090d10] border-white/[0.08] hover:border-white/20'
                  }`}
                >
                  <div className="text-sm font-bold text-[#f3c872]">
                    {APP_STRINGS.settings.engineWhisperTurboTitle}
                  </div>
                  <p className="text-xs text-[#9cb3aa] leading-relaxed">
                    {APP_STRINGS.settings.engineWhisperTurboDesc}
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
                onChange={(e) =>
                  setDraft({ ...draft, microphoneDeviceIndex: Number(e.target.value) })
                }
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

            {/* Sliders */}
            <div className="grid grid-cols-1 md:grid-cols-2 gap-5">
              <label className="space-y-2 text-xs">
                <div className="flex justify-between">
                  <span className="text-[#ecf3f0] font-medium">
                    {APP_STRINGS.settings.vadSilenceLabel}
                  </span>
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
                  <span className="text-[#ecf3f0] font-medium">
                    {APP_STRINGS.settings.vadThresholdLabel}
                  </span>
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
                  <span className="text-[#ecf3f0] font-medium">
                    {APP_STRINGS.settings.speakerThresholdLabel}
                  </span>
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
                  onChange={(e) =>
                    setDraft({ ...draft, speakerThreshold: Number(e.target.value) })
                  }
                  className="w-full"
                />
                <p className="text-[11px] text-[#9cb3aa]">
                  تشدد مطابقة بصمتك الصوتية: خفّضها قليلاً (~0.34) عند استخدام سماعة بلوتوث.
                </p>
              </label>

              <label className="space-y-2 text-xs">
                <div className="flex justify-between">
                  <span className="text-[#ecf3f0] font-medium">
                    {APP_STRINGS.settings.fuzzyThresholdLabel}
                  </span>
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
                  onChange={(e) =>
                    setDraft({ ...draft, fuzzyMatchThreshold: Number(e.target.value) })
                  }
                  className="w-full"
                />
                <p className="text-[11px] text-[#9cb3aa]">
                  مرونة المطابقة الصوتية والمعنوية: الافتراضي 0.76 متوازن بين الدقة والسرعة.
                </p>
              </label>
            </div>

            <div className="space-y-3">
              <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
                <input
                  type="checkbox"
                  checked={draft.denoiserEnabled ?? true}
                  onChange={(e) => setDraft({ ...draft, denoiserEnabled: e.target.checked })}
                  className="w-4 h-4 rounded accent-emerald-500"
                />
                <span>{APP_STRINGS.settings.denoiserEnabledLabel}</span>
              </label>

              <label className="flex items-center gap-3 text-sm text-[#ecf3f0] cursor-pointer">
                <input
                  type="checkbox"
                  checked={draft.speakerVerificationEnabled}
                  onChange={(e) =>
                    setDraft({ ...draft, speakerVerificationEnabled: e.target.checked })
                  }
                  className="w-4 h-4 rounded accent-emerald-500"
                />
                <span>{APP_STRINGS.settings.speakerVerifyLabel}</span>
              </label>
            </div>
          </div>
        )}
      </section>

      {/* SECTION 3: Reminders & Tray Section (Collapsible) */}
      <section className="rounded-2xl bg-[#10171c] border border-white/[0.08] overflow-hidden">
        <button
          type="button"
          onClick={() => toggleSection('reminders')}
          className="w-full flex items-center justify-between gap-3 px-6 py-4 text-right hover:bg-white/[0.02] transition-colors cursor-pointer"
        >
          <div className="flex items-center gap-3">
            <div className="w-9 h-9 rounded-xl bg-[#162026] border border-white/[0.08] flex items-center justify-center text-[#f3c872] flex-shrink-0">
              <Bell className="w-4 h-4" strokeWidth={1.8} />
            </div>
            <h2 className="text-base font-bold text-[#ecf3f0]">
              {APP_STRINGS.settings.remindersSectionTitle}
            </h2>
          </div>
          <span className="p-1.5 rounded-lg text-[#9cb3aa]">
            {openSections.reminders ? (
              <ChevronUp className="w-4 h-4" />
            ) : (
              <ChevronDown className="w-4 h-4" />
            )}
          </span>
        </button>

        {openSections.reminders && (
          <div className="p-6 pt-5 border-t border-white/[0.06] space-y-4">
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
                  onChange={(e) =>
                    setDraft({ ...draft, reminderPriority: Number(e.target.value) })
                  }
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
          </div>
        )}
      </section>

      {/* Always-accessible Save / Reset / Preview Action Bar */}
      <div className="p-4 rounded-2xl bg-[#10171c] border border-white/[0.08] flex flex-wrap items-center gap-3">
        <button
          type="button"
          disabled={saving}
          onClick={() => void handleSave()}
          className="inline-flex items-center gap-2 min-h-[42px] px-5 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-45 text-white text-sm font-semibold transition-colors cursor-pointer"
        >
          <Save className="w-4 h-4" />
          <span>{APP_STRINGS.actions.saveSettings}</span>
        </button>

        <button
          type="button"
          disabled={saving}
          onClick={() => void handleResetDefaults()}
          className="inline-flex items-center gap-2 min-h-[42px] px-4 py-2 rounded-xl bg-[#162026] hover:bg-[#1c2830] disabled:opacity-45 border border-white/[0.08] text-xs font-medium text-[#ecf3f0] cursor-pointer"
        >
          <RotateCcw className="w-4 h-4 text-[#9cb3aa]" />
          <span>استعادة الافتراضي</span>
        </button>

        <button
          type="button"
          onClick={() => void handlePreviewReminder()}
          className="inline-flex items-center gap-2 min-h-[42px] px-4 py-2 rounded-xl bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-xs font-medium text-[#ecf3f0] cursor-pointer"
        >
          <Bell className="w-4 h-4 text-emerald-400" />
          <span>{APP_STRINGS.actions.testReminder}</span>
        </button>

        <button
          type="button"
          onClick={() => void handlePreviewCelebration()}
          className="inline-flex items-center gap-2 min-h-[42px] px-4 py-2 rounded-xl bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-xs font-medium text-[#f3c872] cursor-pointer"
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
    </div>
  );
}
