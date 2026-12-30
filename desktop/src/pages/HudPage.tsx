import { useEffect, useRef, useState } from 'react';
import { AppWindow, ArrowLeftRight, Check, ChevronDown, ChevronUp, GripVertical, ListChecks, Lock, Mic, MicOff, Undo2 } from 'lucide-react';
import { isLive, statusText } from '../components/ListenControl';
import { cx, HudFrame, IconButton, LevelMeter, ProgressBar, ReorderList } from '../components/ui';
import { DEFAULT_HUD_SETTINGS, TAURI_EVENTS, UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { subscribeEvents, tauriBridge } from '../services/tauriBridge';
import { syncAppearance } from '../services/theme';
import { byCloseness } from '../services/wirds';
import { useTransparentWindow } from '../services/useTransparentWindow';
import type { AppSettings, DashboardSnapshot, HudSettings, PipelineStatus, RecognitionEvent, WirdProgress } from '../types/models';

const text = APP_STRINGS.hud;
const withShortcut = (label: string, shortcut: string) => (shortcut.trim() ? `${label} (${shortcut.trim()})` : label);

interface Flash {
  id: number;
  dhikrId: number | null;
  text: string;
  count: number;
}

let flashSeq = 1;

function flashFrom(ev: RecognitionEvent): Flash | null {
  const id = ++flashSeq;
  const lead = ev.hits[0];
  if (lead) {
    return { id, dhikrId: lead.dhikrId, text: lead.displayName, count: ev.hits.reduce((n, h) => n + h.count, 0) };
  }
  if (!ev.speakerAccepted) return { id, dhikrId: null, text: APP_STRINGS.today.otherVoice, count: 0 };
  if (ev.untrackedDhikr) {
    return { id, dhikrId: null, text: `${APP_STRINGS.today.untracked}: ${ev.untrackedDhikr}`, count: 0 };
  }
  return ev.transcript.trim() ? { id, dhikrId: null, text: APP_STRINGS.today.notDhikr, count: 0 } : null;
}

function useHudData() {
  const [hud, setHud] = useState<HudSettings>(DEFAULT_HUD_SETTINGS);
  const [snapshot, setSnapshot] = useState<DashboardSnapshot | null>(null);
  const [status, setStatus] = useState<PipelineStatus | null>(null);
  const [level, setLevel] = useState(0);
  const [flash, setFlash] = useState<Flash | null>(null);
  const [lastName, setLastName] = useState<string | null>(null);
  const timer = useRef(0);
  const disposed = useRef(false);

  const showFlash = (next: Flash, ms: number) => {
    if (disposed.current) return;
    setFlash(next);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      if (!disposed.current) setFlash(null);
    }, ms);
  };

  useEffect(() => {
    disposed.current = false;
    const hydrate = async () => {
      for (let attempt = 0; attempt < 4; attempt++) {
        try {
          const [settings, snap, st] = await Promise.all([
            tauriBridge.getSettings(),
            tauriBridge.getDashboardSnapshot(),
            tauriBridge.getPipelineStatus(),
          ]);
          if (disposed.current) return;
          setHud(settings.hud);
          setSnapshot(snap);
          setStatus(st);
          return;
        } catch {
          await new Promise((resolve) => setTimeout(resolve, 200));
        }
      }
    };
    void hydrate();

    const unsub = subscribeEvents([
      () => tauriBridge.onEvent<HudSettings>(TAURI_EVENTS.HUD_CONFIG, setHud),
      () =>
        tauriBridge.onEvent<AppSettings>(TAURI_EVENTS.SETTINGS_UPDATED, (s) => {
          syncAppearance(s.theme, s.palette);
          setHud(s.hud);
        }),
      () => tauriBridge.onEvent<DashboardSnapshot>(TAURI_EVENTS.SNAPSHOT_UPDATED, setSnapshot),
      () => tauriBridge.onEvent<PipelineStatus>(TAURI_EVENTS.PIPELINE_STATUS, setStatus),
      () => tauriBridge.onEvent<number>(TAURI_EVENTS.AUDIO_LEVEL, setLevel),
      () =>
        tauriBridge.onEvent<RecognitionEvent>(TAURI_EVENTS.SPEECH_PROCESSED, (ev) => {
          const next = flashFrom(ev);
          if (!next) return;
          showFlash(next, next.count > 0 ? UI_LIMITS.HUD_HIT_FLASH_MS : UI_LIMITS.HUD_IGNORE_FLASH_MS);
          if (next.count > 0) setLastName(next.text);
        }),
    ]);

    return () => {
      disposed.current = true;
      window.clearTimeout(timer.current);
      unsub();
    };
  }, []);

  const toggleMic = async () => {
    if (!status) return;
    try {
      const next = isLive(status) ? await tauriBridge.stopListening() : await tauriBridge.startListening();
      setStatus(next);
    } catch (err) {
      showFlash({ id: ++flashSeq, dhikrId: null, text: String(err), count: 0 }, UI_LIMITS.HUD_HIT_FLASH_MS);
    }
  };

  const undoLast = async (dhikrId: number | null) => {
    try {
      const res = await tauriBridge.undoLastCount(dhikrId);
      setSnapshot(res.snapshot);
      if (res.dhikrName) {
        showFlash({ id: ++flashSeq, dhikrId: null, text: text.undone, count: 0 }, UI_LIMITS.HUD_IGNORE_FLASH_MS);
      }
    } catch (err) {
      showFlash({ id: ++flashSeq, dhikrId: null, text: String(err), count: 0 }, UI_LIMITS.HUD_HIT_FLASH_MS);
    }
  };

  return { hud, snapshot, status, level, flash, lastName, toggleMic, undoLast };
}

function WirdLine({ wird, justCounted }: { wird: WirdProgress; justCounted: boolean }) {
  return (
    <div className="space-y-1">
      <p className="flex items-baseline justify-between gap-2 text-caption">
        <span className={cx('truncate py-0.5 font-dhikr font-semibold', justCounted ? 'text-accent' : 'text-ink')}>
          {wird.dhikrName}
        </span>
        <span className="flex shrink-0 items-center gap-1 text-ink-2 tabular-nums">
          {wird.isCompletedToday && <Check className="size-3 text-done" aria-label={APP_STRINGS.today.done} />}
          <strong key={wird.todayCount} className={cx('text-ink', justCounted && 'animate-tick')}>
            {wird.todayCount}
          </strong>
          {APP_STRINGS.today.ofTarget(wird.dailyTarget)}
        </span>
      </p>
      <ProgressBar thin value={wird.todayCount} target={wird.dailyTarget} label={wird.dhikrName} />
    </div>
  );
}

export function HudPage() {
  useTransparentWindow();
  const { hud, snapshot, status, level, flash, lastName, toggleMic, undoLast } = useHudData();
  const live = status !== null && isLive(status);
  const activeQueue = snapshot?.activeQueue;
  const activeStep = activeQueue?.steps[activeQueue.currentStep];
  const wirds = [...(snapshot?.wirds ?? [])].sort(byCloseness);
  const hit = flash !== null && flash.count > 0;
  const notice = flash && (hit || hud.showTranscript) ? flash : null;
  const focus = snapshot?.wirds.find((w) => hit && w.dhikrId === flash.dhikrId) ?? wirds[0];
  const small = hud.collapsed || hud.layout === 'minimal';
  const drag = hud.clickThrough ? {} : { 'data-tauri-drag-region': '' };

  const noticeLine = notice && (
    <span key={notice.id} className={cx('flex min-w-0 items-center gap-1.5', hit ? 'animate-tick text-accent' : 'text-ink-2')}>
      {hit && <strong className="shrink-0 tabular-nums">+{notice.count}</strong>}
      <span className="truncate font-semibold">{notice.text}</span>
    </span>
  );

  const header = (
    <div className="flex h-8 items-center justify-between gap-2 text-caption">
      <div {...drag} className={cx('flex h-full min-w-0 flex-1 items-center gap-2', !hud.clickThrough && 'cursor-move')}>
        {!hud.clickThrough && <GripVertical className="pointer-events-none size-3.5 shrink-0 text-ink-3" aria-hidden />}
        <LevelMeter level={level} live={live} />
        {small && noticeLine ? (
          noticeLine
        ) : (
          <span className="pointer-events-none truncate font-semibold text-ink">
            {status ? statusText(status) : APP_STRINGS.status.loading}
          </span>
        )}
      </div>
      <span className="shrink-0 text-ink-2 tabular-nums">
        {!small && `${text.today} `}
        <strong className="text-ink">{snapshot?.todayTotal ?? 0}</strong>
      </span>
      {!hud.clickThrough && (
        <div className="flex shrink-0 items-center gap-1">
          <IconButton size="sm" icon={AppWindow} label={text.openApp} onClick={() => void tauriBridge.showMainWindow()} />
          <IconButton
            size="sm"
            icon={live ? Mic : MicOff}
            label={withShortcut(live ? text.micOff : text.micOn, hud.micShortcut)}
            disabled={!status?.modelsReady}
            onClick={() => void toggleMic()}
          />
          <IconButton
            size="sm"
            icon={Undo2}
            label={APP_STRINGS.today.undoLast}
            disabled={!snapshot?.todayTotal}
            onClick={() => void undoLast(activeStep?.dhikrId ?? focus?.dhikrId ?? null)}
          />
          {!small && (
            <IconButton size="sm" icon={ArrowLeftRight} label={text.flip} onClick={() => void tauriBridge.flipHudSide()} />
          )}
          {hud.layout !== 'minimal' && (
            <IconButton
              size="sm"
              icon={hud.collapsed ? ChevronDown : ChevronUp}
              label={hud.collapsed ? text.expand : text.collapse}
              onClick={() => void tauriBridge.toggleHudCollapse()}
            />
          )}
          <IconButton size="sm" icon={Lock} label={withShortcut(text.lock, hud.lockShortcut)} onClick={() => void tauriBridge.lockHudCurrentPosition()} />
        </div>
      )}
    </div>
  );

  return (
    <HudFrame tint={hud.accent} opacity={Math.max(hud.opacity, UI_LIMITS.HUD_SAFE_MIN_OPACITY)} zoom={UI_LIMITS.HUD_ZOOM[hud.scale]} flash={hit}>
      {header}
      {!small && activeStep && (
        <div className="mt-1 space-y-1 rounded-control bg-accent-soft px-2.5 py-1.5 text-caption">
          <p className="flex items-center justify-between gap-2">
            <span className="flex min-w-0 items-center gap-1 font-dhikr font-semibold text-accent">
              <ListChecks className="size-3.5 shrink-0" aria-hidden />
              <span className="truncate">{activeStep.phrase}</span>
            </span>
            <span className="shrink-0 text-ink tabular-nums">
              {activeStep.count} {APP_STRINGS.today.ofTarget(activeStep.target)}
            </span>
          </p>
          <ProgressBar thin value={activeStep.count} target={activeStep.target} label={activeStep.phrase} />
        </div>
      )}
      {!small && !activeStep && (
        <div className="mt-1 flex h-7 items-center text-caption text-ink-2">
          {noticeLine ?? <span className="truncate">{lastName ? `${text.last}: ${lastName}` : text.waiting}</span>}
        </div>
      )}
      {!small && !activeStep && hud.layout === 'compact' && focus && <WirdLine wird={focus} justCounted={hit} />}
      {!small && !activeStep && hud.layout === 'detailed' && hud.showWirds && (
        <div className="pb-1">
          {wirds.length === 0 && <p className="text-caption text-ink-2">{text.noWirds}</p>}
          <ReorderList
            visibleRows={UI_LIMITS.HUD_VISIBLE_WIRDS}
            returnsToTop
            rows={wirds.map((w) => ({
              key: w.goalId,
              content: <WirdLine wird={w} justCounted={hit && w.dhikrId === flash.dhikrId} />,
            }))}
          />
        </div>
      )}
    </HudFrame>
  );
}
