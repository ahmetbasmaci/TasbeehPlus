import { useCallback, useEffect, useRef, useState } from 'react';
import { Award, Bell, CheckCircle2, X } from 'lucide-react';
import { TAURI_EVENTS, UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import type { CelebrationPayload, ReminderPayload } from '../types/models';

type OverlayState =
  | { kind: 'idle' }
  | { kind: 'reminder'; id: number; data: ReminderPayload }
  | { kind: 'celebration'; id: number; data: CelebrationPayload };

const RING_RADIUS = 14;
const RING_CIRCUMFERENCE = 2 * Math.PI * RING_RADIUS;

export function OverlayPage() {
  const [state, setState] = useState<OverlayState>({ kind: 'idle' });
  const [remainingMs, setRemainingMs] = useState<number>(UI_LIMITS.OVERLAY_AUTO_DISMISS_MS);
  const fireworksRef = useRef<HTMLCanvasElement | null>(null);

  // Make WebView2 window background completely transparent on the /overlay route
  useEffect(() => {
    document.documentElement.classList.add('overlay-mode');
    document.body.classList.add('overlay-mode');
    return () => {
      document.documentElement.classList.remove('overlay-mode');
      document.body.classList.remove('overlay-mode');
    };
  }, []);

  const dismiss = useCallback(() => {
    setState({ kind: 'idle' });
    void tauriBridge.hideOverlay();
  }, []);

  // Listen to desktop overlay events from Rust backend (fires even when main window is closed!)
  useEffect(() => {
    const subs = Promise.all([
      tauriBridge.onEvent<ReminderPayload>(TAURI_EVENTS.OVERLAY_REMINDER, (data) => {
        setState({ kind: 'reminder', id: Date.now(), data });
      }),
      tauriBridge.onEvent<CelebrationPayload>(TAURI_EVENTS.OVERLAY_CELEBRATION, (data) => {
        setState({ kind: 'celebration', id: Date.now(), data });
      }),
    ]);
    return () => {
      void subs.then((fns) => fns.forEach((f) => f()));
    };
  }, []);

  // Smooth 10-second circular countdown & automatic hide
  useEffect(() => {
    if (state.kind === 'idle') return;
    const duration = UI_LIMITS.OVERLAY_AUTO_DISMISS_MS;
    setRemainingMs(duration);
    const start = performance.now();
    let rafId = 0;

    const tick = (now: number) => {
      const left = Math.max(0, duration - (now - start));
      setRemainingMs(left);
      if (left <= 0) {
        dismiss();
        return;
      }
      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [state, dismiss]);

  // Live golden-emerald celebration particles inside the floating overlay
  useEffect(() => {
    if (state.kind !== 'celebration') return;
    const canvas = fireworksRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    canvas.width = 430;
    canvas.height = 290;

    const colors = ['#10b981', '#34d399', '#d4a853', '#f3c872', '#ecf3f0'];
    const particles = Array.from({ length: 65 }, () => {
      const a = Math.random() * Math.PI * 2;
      const spd = 1.6 + Math.random() * 4.5;
      return {
        x: canvas.width / 2,
        y: canvas.height * 0.42,
        vx: Math.cos(a) * spd,
        vy: Math.sin(a) * spd - 1.5,
        r: 1.8 + Math.random() * 2.6,
        color: colors[Math.floor(Math.random() * colors.length)],
        life: 1,
      };
    });

    let rafId = 0;
    const draw = () => {
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      let alive = false;
      for (const p of particles) {
        p.x += p.vx;
        p.y += p.vy;
        p.vy += 0.08;
        p.vx *= 0.99;
        p.life -= 0.008;
        if (p.life > 0) {
          alive = true;
          ctx.globalAlpha = p.life;
          ctx.fillStyle = p.color;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      if (alive) rafId = requestAnimationFrame(draw);
    };
    rafId = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(rafId);
  }, [state]);

  if (state.kind === 'idle') {
    return <div className="w-full h-full bg-transparent" />;
  }

  const ratio = Math.max(0, Math.min(1, remainingMs / UI_LIMITS.OVERLAY_AUTO_DISMISS_MS));
  const strokeDashoffset = RING_CIRCUMFERENCE * (1 - ratio);
  const secondsLeft = Math.ceil(remainingMs / 1000);

  const countdownBadge = (
    <div className="flex items-center gap-2">
      <div className="relative w-9 h-9 flex items-center justify-center" aria-hidden="true">
        <svg width="36" height="36" className="-rotate-90">
          <circle
            cx="18"
            cy="18"
            r={RING_RADIUS}
            fill="none"
            stroke="rgba(236, 243, 240, 0.14)"
            strokeWidth="2.5"
          />
          <circle
            cx="18"
            cy="18"
            r={RING_RADIUS}
            fill="none"
            stroke={state.kind === 'celebration' ? '#d4a853' : '#10b981'}
            strokeWidth="2.5"
            strokeLinecap="round"
            strokeDasharray={RING_CIRCUMFERENCE}
            strokeDashoffset={strokeDashoffset}
          />
        </svg>
        <span className="absolute text-xs font-bold tabular-nums text-[#ecf3f0]">
          {secondsLeft}
        </span>
      </div>
      <button
        type="button"
        onClick={dismiss}
        aria-label={APP_STRINGS.actions.close}
        className="p-1.5 rounded-lg text-[#9cb3aa] hover:text-[#ecf3f0] hover:bg-[#1c2830] transition-colors cursor-pointer"
      >
        <X className="w-4 h-4" />
      </button>
    </div>
  );

  if (state.kind === 'celebration') {
    const { data } = state;
    const body = APP_STRINGS.celebration.bodyTemplate
      .replace('{dhikr}', data.dhikrName)
      .replace('{target}', String(data.dailyTarget));

    return (
      <div className="w-full h-full p-2.5 bg-transparent flex items-center justify-center">
        <div className="relative w-full h-full rounded-2xl bg-[#0e171b]/95 border border-[#d4a853]/55 shadow-2xl p-5 flex flex-col justify-between overflow-hidden">
          <canvas
            ref={fireworksRef}
            className="absolute inset-0 w-full h-full pointer-events-none"
            aria-hidden="true"
          />

          <div className="relative flex items-center justify-between">
            <div className="flex items-center gap-2 text-[#f3c872] text-xs font-bold">
              {data.allWirdsCompleted ? (
                <Award className="w-4 h-4" strokeWidth={2} />
              ) : (
                <CheckCircle2 className="w-4 h-4" strokeWidth={2} />
              )}
              <span>
                {data.allWirdsCompleted ? 'إتمام جميع الأوراد اليومية' : 'إتمام الورد اليومي'}
              </span>
            </div>
            {countdownBadge}
          </div>

          <div className="relative text-center space-y-2 my-auto py-2">
            <h2 className="text-2xl font-bold text-[#f3c872]">{APP_STRINGS.celebration.title}</h2>
            <p className="font-dhikr text-xl font-bold text-[#ecf3f0]">{data.dhikrName}</p>
            <p className="text-xs text-[#9cb3aa] leading-relaxed">{body}</p>
            {data.allWirdsCompleted && (
              <div className="inline-block mt-1 px-3 py-1 rounded-full bg-emerald-500/15 border border-emerald-500/35 text-xs font-semibold text-emerald-300">
                أتممت جميع أورادك اليومية بحمد الله
              </div>
            )}
          </div>

          <div className="relative flex justify-center">
            <button
              type="button"
              onClick={dismiss}
              className="px-5 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold transition-colors cursor-pointer"
            >
              {APP_STRINGS.actions.alhamdulillahClose}
            </button>
          </div>
        </div>
      </div>
    );
  }

  // Reminder Overlay Card
  const { data } = state;
  const hasWirdTarget = data.dailyTarget !== null && data.dailyTarget > 0;
  const wirdPct = hasWirdTarget
    ? Math.min(100, Math.round(((data.todayCount ?? 0) / (data.dailyTarget ?? 1)) * 100))
    : 0;

  return (
    <div className="w-full h-full p-2.5 bg-transparent flex items-center justify-center">
      <div className="w-full h-full rounded-2xl bg-[#0e171b]/95 border border-emerald-500/45 shadow-2xl p-4 flex flex-col justify-between space-y-2.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 text-[#f3c872] text-xs font-semibold">
            <Bell className="w-4 h-4" strokeWidth={1.8} />
            <span>{APP_STRINGS.reminder.header}</span>
          </div>
          {countdownBadge}
        </div>

        <p className="font-dhikr text-2xl font-bold text-[#ecf3f0] leading-snug truncate">
          {data.phrase}
        </p>

        <p className="text-xs text-emerald-300 font-medium leading-relaxed">{data.subtitle}</p>

        {hasWirdTarget && (
          <div className="space-y-1">
            <div className="h-1.5 w-full rounded-full bg-[#090d10] overflow-hidden">
              <div
                className="h-full rounded-full bg-emerald-500 transition-all duration-300"
                style={{ width: `${wirdPct}%` }}
              />
            </div>
            <div className="flex items-center justify-between text-[11px] text-[#9cb3aa] tabular-nums">
              <span>
                {data.todayCount ?? 0} / {data.dailyTarget}
              </span>
              <span>{wirdPct}%</span>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
