import { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowLeftRight,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  GripVertical,
  Lock,
  Pause,
  Sparkles,
  VolumeX,
} from 'lucide-react';
import { DEFAULT_HUD_SETTINGS, TAURI_EVENTS, UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import type {
  DashboardSnapshot,
  HudAccent,
  HudSettings,
  PipelineStatus,
  RecognitionEvent,
} from '../types/models';

type LiveBanner =
  | { kind: 'idle' }
  | {
      kind: 'hit';
      id: number;
      dhikrId: number;
      dhikrName: string;
      count: number;
      latencyMs: number;
    }
  | { kind: 'ignored'; id: number; transcript: string }
  | { kind: 'speaker_rejected'; id: number };

interface ThemePalette {
  bgRgb: string;
  borderIdle: string;
  borderHit: string;
  accentText: string;
  barFill: string;
  barComplete: string;
  hitBg: string;
  hitBorder: string;
  hitText: string;
  badgeBg: string;
}

const HUD_THEMES: Record<HudAccent, ThemePalette> = {
  emerald: {
    bgRgb: '9, 15, 18',
    borderIdle: 'rgba(16, 185, 129, 0.28)',
    borderHit: 'rgba(52, 211, 153, 0.92)',
    accentText: '#34d399',
    barFill: '#10b981',
    barComplete: '#f3c872',
    hitBg: 'rgba(16, 185, 129, 0.22)',
    hitBorder: 'rgba(52, 211, 153, 0.55)',
    hitText: '#6ee7b7',
    badgeBg: 'rgba(16, 185, 129, 0.16)',
  },
  gold: {
    bgRgb: '15, 13, 9',
    borderIdle: 'rgba(212, 168, 83, 0.30)',
    borderHit: 'rgba(243, 200, 114, 0.94)',
    accentText: '#f3c872',
    barFill: '#d4a853',
    barComplete: '#34d399',
    hitBg: 'rgba(212, 168, 83, 0.22)',
    hitBorder: 'rgba(243, 200, 114, 0.58)',
    hitText: '#fde68a',
    badgeBg: 'rgba(212, 168, 83, 0.18)',
  },
  obsidian: {
    bgRgb: '7, 9, 11',
    borderIdle: 'rgba(236, 243, 240, 0.16)',
    borderHit: 'rgba(52, 211, 153, 0.85)',
    accentText: '#ecf3f0',
    barFill: '#34d399',
    barComplete: '#f3c872',
    hitBg: 'rgba(52, 211, 153, 0.18)',
    hitBorder: 'rgba(52, 211, 153, 0.50)',
    hitText: '#a7f3d0',
    badgeBg: 'rgba(236, 243, 240, 0.10)',
  },
};

const BAR_WEIGHTS = [0.42, 0.78, 1.0, 0.72, 0.48] as const;
const TEXT_CRISP_SHADOW = { textShadow: '0 1px 2px rgba(0, 0, 0, 0.85)' } as const;

export function HudPage() {
  const [hud, setHud] = useState<HudSettings>(DEFAULT_HUD_SETTINGS);
  const [snapshot, setSnapshot] = useState<DashboardSnapshot | null>(null);
  const [status, setStatus] = useState<PipelineStatus | null>(null);
  const [audioLevel, setAudioLevel] = useState<number>(0);
  const [banner, setBanner] = useState<LiveBanner>({ kind: 'idle' });
  const [lastCaught, setLastCaught] = useState<{ name: string; time: string } | null>(null);

  const bannerTimerRef = useRef<number | null>(null);

  useEffect(() => {
    document.documentElement.classList.add('overlay-mode');
    document.body.classList.add('overlay-mode');
    return () => {
      document.documentElement.classList.remove('overlay-mode');
      document.body.classList.remove('overlay-mode');
    };
  }, []);

  useEffect(() => {
    const hydrate = async () => {
      for (let attempt = 0; attempt < 4; attempt++) {
        try {
          const [settings, snap, st] = await Promise.all([
            tauriBridge.getSettings(),
            tauriBridge.getDashboardSnapshot(),
            tauriBridge.getPipelineStatus(),
          ]);
          if (settings?.hud) setHud(settings.hud);
          setSnapshot(snap);
          setStatus(st);
          return;
        } catch {
          await new Promise((resolve) => setTimeout(resolve, 200));
        }
      }
    };
    void hydrate();

    const scheduleBannerClear = (ms: number) => {
      if (bannerTimerRef.current !== null) {
        window.clearTimeout(bannerTimerRef.current);
      }
      bannerTimerRef.current = window.setTimeout(() => {
        setBanner({ kind: 'idle' });
        bannerTimerRef.current = null;
      }, ms);
    };

    const subsPromise = Promise.all([
      tauriBridge.onEvent<HudSettings>(TAURI_EVENTS.HUD_CONFIG, (nextHud) => {
        setHud(nextHud);
      }),
      tauriBridge.onEvent<DashboardSnapshot>(TAURI_EVENTS.SNAPSHOT_UPDATED, (snap) => {
        setSnapshot(snap);
      }),
      tauriBridge.onEvent<PipelineStatus>(TAURI_EVENTS.PIPELINE_STATUS, (st) => {
        setStatus(st);
      }),
      tauriBridge.onEvent<number>(TAURI_EVENTS.AUDIO_LEVEL, (lvl) => {
        setAudioLevel(lvl);
      }),
      tauriBridge.onEvent<RecognitionEvent>(TAURI_EVENTS.SPEECH_PROCESSED, (ev) => {
        setStatus((prev) => (prev ? { ...prev, lastLatencyMs: ev.latencyMs } : prev));
        if (ev.hits.length > 0) {
          const totalHits = ev.hits.reduce((acc, h) => acc + h.count, 0);
          const lead = ev.hits[0];
          setBanner({
            kind: 'hit',
            id: Date.now(),
            dhikrId: lead.dhikrId,
            dhikrName: lead.displayName,
            count: totalHits,
            latencyMs: ev.latencyMs,
          });
          setLastCaught({ name: lead.displayName, time: ev.timestamp });
          scheduleBannerClear(UI_LIMITS.HUD_HIT_FLASH_MS);
          void tauriBridge
            .getDashboardSnapshot()
            .then((snap) => setSnapshot(snap))
            .catch(() => {});
        } else if (!ev.speakerAccepted) {
          setBanner({ kind: 'speaker_rejected', id: Date.now() });
          scheduleBannerClear(UI_LIMITS.HUD_IGNORE_FLASH_MS);
        } else if (ev.transcript.trim().length > 0) {
          setBanner({
            kind: 'ignored',
            id: Date.now(),
            transcript: ev.transcript.trim(),
          });
          scheduleBannerClear(UI_LIMITS.HUD_IGNORE_FLASH_MS);
        }
      }),
    ]);

    return () => {
      if (bannerTimerRef.current !== null) {
        window.clearTimeout(bannerTimerRef.current);
      }
      void subsPromise.then((fns) => fns.forEach((fn) => fn()));
    };
  }, []);

  const theme = HUD_THEMES[hud.accent] ?? HUD_THEMES.emerald;
  const opacity = Math.min(1, Math.max(0.25, hud.opacity ?? 0.84));
  const scaleFactor = hud.scale === 'sm' ? 0.88 : hud.scale === 'lg' ? 1.14 : 1;

  const isListening = Boolean(status?.isListening && !status?.isPaused);
  const isPaused = Boolean(status?.isListening && status?.isPaused);
  const isHitActive = banner.kind === 'hit';

  const statusText = isListening
    ? APP_STRINGS.hud.liveListening
    : isPaused
      ? APP_STRINGS.hud.livePaused
      : APP_STRINGS.hud.liveStopped;

  const visibleWirds = useMemo(
    () => (snapshot?.wirds ?? []).slice(0, UI_LIMITS.HUD_MAX_WIRDS),
    [snapshot],
  );

  const focusWird = useMemo(() => {
    if (!visibleWirds.length) return null;
    if (banner.kind === 'hit') {
      const hitWird = visibleWirds.find((w) => w.dhikrId === banner.dhikrId);
      if (hitWird) return hitWird;
    }
    return visibleWirds.find((w) => !w.isCompletedToday) ?? visibleWirds[0];
  }, [visibleWirds, banner]);

  const handleToggleCollapse = () => {
    void tauriBridge.toggleHudCollapse();
  };

  const handleFlipSide = () => {
    void tauriBridge.flipHudSide();
  };

  const handleLockClickThrough = () => {
    void tauriBridge.lockHudCurrentPosition();
  };

  const audioBars = (compactCount = 5) => (
    <div className="flex items-end gap-[2px] h-3.5 flex-shrink-0" aria-hidden="true">
      {BAR_WEIGHTS.slice(0, compactCount).map((weight, i) => {
        const level = isListening ? Math.min(1, audioLevel * 1.35 * weight) : 0;
        const heightPx = Math.max(3, Math.round(3 + level * 11));
        return (
          <span
            key={i}
            className="w-[2.5px] rounded-full transition-all duration-75"
            style={{
              height: `${heightPx}px`,
              backgroundColor:
                isListening && level > 0.12 ? theme.accentText : 'rgba(156, 179, 170, 0.35)',
            }}
          />
        );
      })}
    </div>
  );

  const statusDot = (
    <span className="relative flex h-2 w-2 flex-shrink-0">
      {isListening && (
        <span
          className="animate-ping absolute inline-flex h-full w-full rounded-full opacity-60"
          style={{ backgroundColor: theme.barFill }}
        />
      )}
      <span
        className="relative inline-flex rounded-full h-2 w-2"
        style={{
          backgroundColor: isListening
            ? theme.barFill
            : isPaused
              ? '#d4a853'
              : '#6c857c',
        }}
      />
    </span>
  );

  // Compact interactive controls right on the HUD (visible when unlocked)
  const microControls = !hud.clickThrough ? (
    <div className="flex items-center gap-0.5 flex-shrink-0">
      <button
        type="button"
        onClick={handleFlipSide}
        title={APP_STRINGS.hud.flipSideBtn}
        aria-label={APP_STRINGS.hud.flipSideBtn}
        className="p-1 rounded-md text-[#9cb3aa] hover:text-white hover:bg-white/10 transition-colors cursor-pointer"
      >
        <ArrowLeftRight className="w-3 h-3" strokeWidth={2} />
      </button>
      {hud.layout !== 'minimal' && (
        <button
          type="button"
          onClick={handleToggleCollapse}
          title={hud.collapsed ? APP_STRINGS.hud.expandBtn : APP_STRINGS.hud.collapseBtn}
          aria-label={hud.collapsed ? APP_STRINGS.hud.expandBtn : APP_STRINGS.hud.collapseBtn}
          className="p-1 rounded-md text-[#9cb3aa] hover:text-white hover:bg-white/10 transition-colors cursor-pointer"
        >
          {hud.collapsed ? (
            <ChevronDown className="w-3.5 h-3.5" strokeWidth={2.2} />
          ) : (
            <ChevronUp className="w-3.5 h-3.5" strokeWidth={2.2} />
          )}
        </button>
      )}
      <button
        type="button"
        onClick={handleLockClickThrough}
        title={APP_STRINGS.hud.lockClickBtn}
        aria-label={APP_STRINGS.hud.lockClickBtn}
        className="p-1 rounded-md text-[#9cb3aa] hover:text-[#f3c872] hover:bg-white/10 transition-colors cursor-pointer"
      >
        <Lock className="w-3 h-3" strokeWidth={2} />
      </button>
    </div>
  ) : null;

  const surfaceStyle = {
    backgroundColor: `rgba(${theme.bgRgb}, ${opacity})`,
    borderColor: isHitActive ? theme.borderHit : theme.borderIdle,
    boxShadow: isHitActive
      ? `0 0 18px -2px ${theme.hitBorder}, 0 8px 20px rgba(0, 0, 0, 0.45)`
      : '0 6px 18px rgba(0, 0, 0, 0.35)',
    backdropFilter: 'blur(12px)',
  } as const;

  const dragProp = !hud.clickThrough ? { 'data-tauri-drag-region': '' } : {};

  // --- COLLAPSED OR MINIMAL PILL MODE ---
  if (hud.collapsed || hud.layout === 'minimal') {
    return (
      <div
        dir="rtl"
        className="w-full h-full p-1.5 bg-transparent select-none overflow-hidden"
        style={{ zoom: scaleFactor }}
      >
        <div
          {...dragProp}
          className={`w-full rounded-2xl border px-2.5 py-2 flex items-center justify-between gap-2 transition-all duration-200 ${
            !hud.clickThrough ? 'cursor-move' : ''
          }`}
          style={surfaceStyle}
        >
          <div {...dragProp} className="flex items-center gap-1.5 min-w-0">
            {!hud.clickThrough && (
              <GripVertical
                className="w-3 h-3 text-[#6c857c] flex-shrink-0 pointer-events-none"
                strokeWidth={2}
              />
            )}
            {statusDot}
            {audioBars(4)}
            {banner.kind === 'hit' ? (
              <div
                key={banner.id}
                className="flex items-center gap-1 min-w-0 animate-count-pulse"
              >
                <span
                  className="px-1.5 py-0.5 rounded-md text-[10px] font-bold tabular-nums flex-shrink-0"
                  style={{ backgroundColor: theme.hitBg, color: theme.hitText }}
                >
                  +{banner.count}
                </span>
                <span
                  className="font-dhikr text-sm font-bold text-[#ecf3f0] truncate"
                  style={TEXT_CRISP_SHADOW}
                >
                  {banner.dhikrName}
                </span>
              </div>
            ) : (
              <span
                className="text-[11px] font-semibold text-[#9cb3aa] truncate pointer-events-none"
                style={TEXT_CRISP_SHADOW}
              >
                {statusText}
              </span>
            )}
          </div>

          <div className="flex items-center gap-1.5 flex-shrink-0">
            <div
              className="flex items-center gap-1 px-2 py-0.5 rounded-lg text-xs font-bold tabular-nums"
              style={{
                backgroundColor: theme.badgeBg,
                color: theme.accentText,
                ...TEXT_CRISP_SHADOW,
              }}
            >
              <span>{snapshot?.todayTotal ?? 0}</span>
            </div>
            {microControls}
          </div>
        </div>
      </div>
    );
  }

  // --- COMPACT (MSI Afterburner Horizontal Telemetry Strip) ---
  if (hud.layout === 'compact') {
    const focusPct = focusWird
      ? Math.min(100, Math.round((focusWird.todayCount / Math.max(1, focusWird.dailyTarget)) * 100))
      : 0;

    return (
      <div
        dir="rtl"
        className="w-full h-full p-1.5 bg-transparent select-none overflow-hidden"
        style={{ zoom: scaleFactor }}
      >
        <div
          className="w-full rounded-2xl border px-3 py-2.5 space-y-2 transition-all duration-200"
          style={surfaceStyle}
        >
          {/* Row 1: Draggable Telemetry Header + Micro Controls */}
          <div className="flex items-center justify-between gap-2 text-[11px]">
            <div
              {...dragProp}
              className={`flex items-center gap-1.5 min-w-0 flex-1 ${
                !hud.clickThrough ? 'cursor-move' : ''
              }`}
            >
              {!hud.clickThrough && (
                <GripVertical className="w-3 h-3 text-[#6c857c] flex-shrink-0 pointer-events-none" />
              )}
              {statusDot}
              <span
                className="font-bold text-[#ecf3f0] pointer-events-none"
                style={TEXT_CRISP_SHADOW}
              >
                {statusText}
              </span>
              {audioBars(5)}
              {status && status.lastLatencyMs > 0 && (
                <span
                  className="text-[10px] font-semibold text-[#9cb3aa] tabular-nums pointer-events-none"
                  style={TEXT_CRISP_SHADOW}
                >
                  {status.lastLatencyMs}ms
                </span>
              )}
            </div>

            <div className="flex items-center gap-1.5 tabular-nums flex-shrink-0">
              <span
                className="px-2 py-0.5 rounded-md text-[11px] font-bold"
                style={{
                  backgroundColor: theme.badgeBg,
                  color: theme.accentText,
                  ...TEXT_CRISP_SHADOW,
                }}
              >
                {APP_STRINGS.hud.todayShort} {snapshot?.todayTotal ?? 0}
              </span>
              {microControls}
            </div>
          </div>

          {/* Row 2: Live Detection Banner OR Next Active Wird Bar */}
          {banner.kind === 'hit' ? (
            <div
              key={banner.id}
              className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-xl border animate-count-pulse"
              style={{
                backgroundColor: theme.hitBg,
                borderColor: theme.hitBorder,
              }}
            >
              <div className="flex items-center gap-1.5 min-w-0">
                <CheckCircle2
                  className="w-3.5 h-3.5 flex-shrink-0"
                  style={{ color: theme.hitText }}
                />
                <span
                  className="text-[11px] font-bold tabular-nums flex-shrink-0"
                  style={{ color: theme.hitText }}
                >
                  +{banner.count}
                </span>
                <span
                  className="font-dhikr text-sm font-bold text-[#ecf3f0] truncate"
                  style={TEXT_CRISP_SHADOW}
                >
                  {banner.dhikrName}
                </span>
              </div>
              {focusWird && (
                <span
                  className="text-[11px] font-bold tabular-nums flex-shrink-0"
                  style={{ color: theme.hitText }}
                >
                  {focusWird.todayCount}/{focusWird.dailyTarget}
                </span>
              )}
            </div>
          ) : banner.kind === 'ignored' && hud.showTranscript ? (
            <div className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-xl bg-white/[0.04] border border-white/[0.08] text-[11px] text-[#9cb3aa]">
              <span className="inline-flex items-center gap-1.5 flex-shrink-0">
                <VolumeX className="w-3 h-3 text-[#6c857c]" />
                <span>{APP_STRINGS.hud.ignoredCasual}</span>
              </span>
              <span className="truncate opacity-80">«{banner.transcript}»</span>
            </div>
          ) : banner.kind === 'speaker_rejected' && hud.showTranscript ? (
            <div className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl bg-white/[0.04] border border-white/[0.08] text-[11px] text-[#9cb3aa]">
              <VolumeX className="w-3 h-3 text-[#6c857c]" />
              <span>{APP_STRINGS.hud.ignoredSpeaker}</span>
            </div>
          ) : focusWird ? (
            <div className="space-y-1">
              <div className="flex items-center justify-between gap-2 text-[11px]">
                <span className="font-semibold text-[#ecf3f0] truncate" style={TEXT_CRISP_SHADOW}>
                  {focusWird.dhikrName}
                </span>
                <span
                  className="font-bold tabular-nums flex-shrink-0"
                  style={{
                    color: focusWird.isCompletedToday ? theme.barComplete : theme.accentText,
                    ...TEXT_CRISP_SHADOW,
                  }}
                >
                  {focusWird.todayCount} / {focusWird.dailyTarget}
                </span>
              </div>
              <div className="h-[3px] w-full rounded-full bg-white/[0.10] overflow-hidden">
                <div
                  className="h-full rounded-full transition-all duration-300"
                  style={{
                    width: `${focusPct}%`,
                    backgroundColor: focusWird.isCompletedToday ? theme.barComplete : theme.barFill,
                  }}
                />
              </div>
            </div>
          ) : (
            <div className="text-[11px] text-[#9cb3aa] truncate" style={TEXT_CRISP_SHADOW}>
              {APP_STRINGS.hud.waitingIdle}
            </div>
          )}
        </div>
      </div>
    );
  }

  // --- DETAILED (Full Afterburner Spiritual Telemetry Stack) ---
  return (
    <div
      dir="rtl"
      className="w-full h-full p-1.5 bg-transparent select-none overflow-hidden"
      style={{ zoom: scaleFactor }}
    >
      <div
        className="w-full rounded-2xl border p-3 space-y-2.5 transition-all duration-200"
        style={surfaceStyle}
      >
        {/* Header: Draggable Live Engine Status + Mic Spectrum + Today Total + Controls */}
        <div className="flex items-center justify-between gap-2">
          <div
            {...dragProp}
            className={`flex items-center gap-1.5 min-w-0 flex-1 ${
              !hud.clickThrough ? 'cursor-move' : ''
            }`}
          >
            {!hud.clickThrough && (
              <GripVertical className="w-3 h-3 text-[#6c857c] flex-shrink-0 pointer-events-none" />
            )}
            {statusDot}
            <span
              className="text-[11px] font-bold text-[#ecf3f0] pointer-events-none"
              style={TEXT_CRISP_SHADOW}
            >
              {statusText}
            </span>
            {audioBars(5)}
            {status && status.lastLatencyMs > 0 && (
              <span
                className="text-[10px] font-semibold text-[#9cb3aa] tabular-nums pointer-events-none"
                style={TEXT_CRISP_SHADOW}
              >
                {status.lastLatencyMs}ms
              </span>
            )}
          </div>

          <div className="flex items-center gap-1.5 tabular-nums flex-shrink-0">
            <span
              className="px-2 py-0.5 rounded-md text-[11px] font-bold"
              style={{
                backgroundColor: theme.badgeBg,
                color: theme.accentText,
                ...TEXT_CRISP_SHADOW,
              }}
            >
              {APP_STRINGS.hud.todayShort} {snapshot?.todayTotal ?? 0}
            </span>
            {microControls}
          </div>
        </div>

        {/* Live Detection Status Banner */}
        <div
          key={banner.kind === 'idle' ? 'idle' : banner.id}
          className={`rounded-xl border px-2.5 py-2 transition-all duration-200 ${
            isHitActive ? 'animate-count-pulse' : ''
          }`}
          style={
            isHitActive
              ? {
                  backgroundColor: theme.hitBg,
                  borderColor: theme.hitBorder,
                }
              : {
                  backgroundColor: 'rgba(255, 255, 255, 0.035)',
                  borderColor: 'rgba(255, 255, 255, 0.07)',
                }
          }
        >
          {banner.kind === 'hit' ? (
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 min-w-0">
                <Sparkles className="w-3.5 h-3.5 flex-shrink-0" style={{ color: theme.hitText }} />
                <span
                  className="font-dhikr text-sm font-bold text-[#ecf3f0] truncate"
                  style={TEXT_CRISP_SHADOW}
                >
                  {banner.dhikrName}
                </span>
              </div>
              <span
                className="px-1.5 py-0.5 rounded-md text-[11px] font-bold tabular-nums flex-shrink-0"
                style={{
                  backgroundColor: 'rgba(0, 0, 0, 0.28)',
                  color: theme.hitText,
                }}
              >
                +{banner.count} {APP_STRINGS.hud.caughtBadge}
              </span>
            </div>
          ) : banner.kind === 'ignored' && hud.showTranscript ? (
            <div className="flex items-center justify-between gap-2 text-[11px] text-[#9cb3aa]">
              <span className="inline-flex items-center gap-1 flex-shrink-0">
                <VolumeX className="w-3 h-3 text-[#6c857c]" />
                <span>{APP_STRINGS.hud.ignoredCasual}</span>
              </span>
              <span className="truncate text-[10px] opacity-80">«{banner.transcript}»</span>
            </div>
          ) : banner.kind === 'speaker_rejected' && hud.showTranscript ? (
            <div className="flex items-center gap-1.5 text-[11px] text-[#9cb3aa]">
              <VolumeX className="w-3 h-3 text-[#6c857c]" />
              <span>{APP_STRINGS.hud.ignoredSpeaker}</span>
            </div>
          ) : isPaused ? (
            <div className="flex items-center gap-1.5 text-[11px] text-[#d4a853]">
              <Pause className="w-3 h-3" />
              <span>{APP_STRINGS.status.paused}</span>
            </div>
          ) : lastCaught ? (
            <div className="flex items-center justify-between gap-2 text-[11px]">
              <span className="text-[#9cb3aa] truncate" style={TEXT_CRISP_SHADOW}>
                {APP_STRINGS.hud.lastCaughtPrefix}{' '}
                <strong className="text-[#ecf3f0] font-semibold">{lastCaught.name}</strong>
              </span>
              <span className="text-[10px] text-[#6c857c] tabular-nums flex-shrink-0">
                {lastCaught.time}
              </span>
            </div>
          ) : (
            <div className="text-[11px] text-[#9cb3aa]" style={TEXT_CRISP_SHADOW}>
              {APP_STRINGS.hud.waitingIdle}
            </div>
          )}
        </div>

        {/* Active Daily Wirds Live Telemetry Rows */}
        {hud.showWirds && (
          <div className="space-y-2 pt-0.5">
            {visibleWirds.length === 0 ? (
              <div className="text-[11px] text-[#9cb3aa] text-center py-1">
                {APP_STRINGS.hud.noWirdsActive}
              </div>
            ) : (
              visibleWirds.map((wird) => {
                const pct = Math.min(
                  100,
                  Math.round((wird.todayCount / Math.max(1, wird.dailyTarget)) * 100),
                );
                const isJustHit = banner.kind === 'hit' && banner.dhikrId === wird.dhikrId;
                return (
                  <div key={wird.goalId} className="space-y-1">
                    <div className="flex items-center justify-between gap-2 text-[11px]">
                      <div className="flex items-center gap-1.5 min-w-0">
                        {wird.isCompletedToday && (
                          <Check
                            className="w-3 h-3 flex-shrink-0"
                            style={{ color: theme.barComplete }}
                            strokeWidth={2.5}
                          />
                        )}
                        <span
                          className={`truncate transition-colors ${
                            isJustHit
                              ? 'font-bold text-white'
                              : wird.isCompletedToday
                                ? 'text-[#9cb3aa] font-medium'
                                : 'text-[#ecf3f0] font-medium'
                          }`}
                          style={TEXT_CRISP_SHADOW}
                        >
                          {wird.dhikrName}
                        </span>
                      </div>
                      <span
                        className={`tabular-nums flex-shrink-0 font-bold ${
                          isJustHit ? 'animate-count-pulse' : ''
                        }`}
                        style={{
                          color: isJustHit
                            ? theme.hitText
                            : wird.isCompletedToday
                              ? theme.barComplete
                              : theme.accentText,
                          ...TEXT_CRISP_SHADOW,
                        }}
                      >
                        {wird.todayCount} / {wird.dailyTarget}
                      </span>
                    </div>

                    <div className="h-[3px] w-full rounded-full bg-white/[0.10] overflow-hidden">
                      <div
                        className="h-full rounded-full transition-all duration-300"
                        style={{
                          width: `${pct}%`,
                          backgroundColor: wird.isCompletedToday ? theme.barComplete : theme.barFill,
                        }}
                      />
                    </div>
                  </div>
                );
              })
            )}
          </div>
        )}
      </div>
    </div>
  );
}
