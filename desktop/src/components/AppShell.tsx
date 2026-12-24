import { NavLink, Outlet } from 'react-router-dom';
import {
  Activity,
  BarChart3,
  BookOpenCheck,
  Cpu,
  Fingerprint,
  Layers,
  Mic,
  Pause,
  Play,
  Settings,
  Square,
} from 'lucide-react';
import { APP_ROUTES } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';
import { CelebrationOverlay } from './CelebrationOverlay';
import { ReminderToast } from './ReminderToast';

const NAV_ITEMS = [
  { to: APP_ROUTES.SANCTUARY, label: APP_STRINGS.nav.sanctuary, icon: Mic },
  { to: APP_ROUTES.WIRD, label: APP_STRINGS.nav.wird, icon: BookOpenCheck },
  { to: APP_ROUTES.STATS, label: APP_STRINGS.nav.stats, icon: BarChart3 },
  { to: APP_ROUTES.VOICE, label: APP_STRINGS.nav.voice, icon: Fingerprint },
  { to: APP_ROUTES.SETTINGS, label: APP_STRINGS.nav.settings, icon: Settings },
] as const;

export function AppShell() {
  const {
    snapshot,
    status,
    settings,
    audioLevel,
    celebration,
    reminder,
    errorMessage,
    togglePrimaryListening,
    stopListening,
    toggleHud,
    dismissCelebration,
    dismissReminder,
  } = useTasbeehStore();

  const hudEnabled = settings?.hud?.enabled ?? true;

  const isActive = status.isListening && !status.isPaused;
  const primaryLabel = !status.isListening
    ? APP_STRINGS.actions.startListening
    : status.isPaused
      ? APP_STRINGS.actions.resumeListening
      : APP_STRINGS.actions.pauseListening;

  const providerLabel =
    status.executionProvider.toLowerCase() === 'cuda'
      ? 'CUDA GPU'
      : status.executionProvider.toLowerCase() === 'directml'
        ? 'DirectML GPU'
        : 'CPU';

  return (
    <div className="h-screen flex flex-col bg-[#090d10] text-[#ecf3f0]">
      {/* Top Application Bar */}
      <header className="flex-shrink-0 flex flex-wrap items-center justify-between gap-4 px-5 py-3.5 bg-[#10171c] border-b border-white/[0.08]">
        <div className="flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-emerald-500/15 border border-emerald-500/30 flex items-center justify-center text-emerald-400">
            <Activity className="w-5 h-5" strokeWidth={1.8} />
          </div>
          <div>
            <h1 className="text-base font-bold leading-tight text-[#ecf3f0]">
              {APP_STRINGS.appTitle}
            </h1>
            <p className="text-xs text-[#9cb3aa]">{APP_STRINGS.appSubtitle}</p>
          </div>
        </div>

        {/* Live Telemetry Pill */}
        <div className="flex items-center gap-3 px-4 py-2 rounded-full bg-[#090d10] border border-white/[0.08] text-xs">
          <span
            className={`w-2.5 h-2.5 rounded-full ${
              isActive
                ? 'bg-emerald-400'
                : status.isPaused
                  ? 'bg-[#d4a853]'
                  : 'bg-[#6c857c]'
            }`}
          />
          <span className="font-semibold text-[#ecf3f0]">{status.statusMessage}</span>

          <span className="h-3.5 w-px bg-white/10" />

          {/* Mini live audio level bar */}
          <div className="w-16 h-1.5 rounded-full bg-[#162026] overflow-hidden" aria-hidden="true">
            <div
              className="h-full rounded-full bg-emerald-400 transition-all duration-75"
              style={{ width: `${Math.min(100, Math.round(audioLevel * 100))}%` }}
            />
          </div>

          <span className="h-3.5 w-px bg-white/10" />

          <span className="inline-flex items-center gap-1.5 text-emerald-400 font-semibold tabular-nums">
            <Cpu className="w-3.5 h-3.5" strokeWidth={1.8} />
            <span>
              {status.activeEngine === 'pro_hybrid'
                ? 'Pro Hybrid'
                : status.activeEngine === 'whisper_turbo'
                  ? 'Whisper Turbo'
                  : status.activeEngine === 'whisper'
                    ? 'Whisper'
                    : 'FastConformer'}
            </span>
            <span>•</span>
            <span>{providerLabel}</span>
            {status.lastLatencyMs > 0 && <span>• {status.lastLatencyMs}ms</span>}
          </span>
        </div>

        {/* Quick Mic & Live HUD Controls */}
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void toggleHud()}
            title={hudEnabled ? APP_STRINGS.hud.toggleBtnOn : APP_STRINGS.hud.toggleBtnOff}
            className={`inline-flex items-center gap-1.5 min-h-[40px] px-3 py-2 rounded-xl border text-xs font-semibold transition-colors cursor-pointer ${
              hudEnabled
                ? 'bg-emerald-500/15 border-emerald-500/35 text-emerald-300 hover:bg-emerald-500/20'
                : 'bg-[#162026] border-white/[0.08] text-[#9cb3aa] hover:bg-[#1c2830] hover:text-[#ecf3f0]'
            }`}
          >
            <Layers className="w-3.5 h-3.5" strokeWidth={1.9} />
            <span>HUD</span>
          </button>

          <button
            type="button"
            disabled={!status.modelsReady}
            onClick={() => void togglePrimaryListening()}
            className="inline-flex items-center gap-2 min-h-[40px] px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-45 disabled:cursor-not-allowed text-white text-xs font-semibold transition-colors cursor-pointer"
          >
            {isActive ? (
              <Pause className="w-4 h-4" strokeWidth={2} />
            ) : (
              <Play className="w-4 h-4" strokeWidth={2} />
            )}
            <span>{primaryLabel}</span>
          </button>

          <button
            type="button"
            disabled={!status.isListening}
            onClick={() => void stopListening()}
            aria-label={APP_STRINGS.actions.stopListening}
            className="inline-flex items-center gap-1.5 min-h-[40px] px-3 py-2 rounded-xl bg-[#162026] hover:bg-[#1c2830] disabled:opacity-40 disabled:cursor-not-allowed border border-white/[0.08] text-xs font-medium text-[#ecf3f0] transition-colors cursor-pointer"
          >
            <Square className="w-3.5 h-3.5" strokeWidth={2} />
            <span>{APP_STRINGS.actions.stopListening}</span>
          </button>
        </div>
      </header>

      {errorMessage && (
        <div
          role="alert"
          className="px-5 py-2.5 bg-red-500/15 border-b border-red-500/30 text-xs text-red-200"
        >
          {errorMessage}
        </div>
      )}

      {/* Body Grid: Right RTL Rail + Scrollable Page */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        <aside className="w-56 flex-shrink-0 bg-[#0d1317] border-l border-white/[0.07] p-3 flex flex-col justify-between">
          <nav aria-label="التنقل الرئيسي" className="space-y-1">
            {NAV_ITEMS.map(({ to, label, icon: Icon }) => (
              <NavLink
                key={to}
                to={to}
                end={to === APP_ROUTES.SANCTUARY}
                className={({ isActive: navActive }) =>
                  `flex items-center gap-3 min-h-[44px] px-3.5 py-2.5 rounded-xl text-sm transition-colors ${
                    navActive
                      ? 'bg-emerald-500/15 text-emerald-300 font-semibold border border-emerald-500/25'
                      : 'text-[#9cb3aa] hover:bg-[#162026] hover:text-[#ecf3f0] font-medium border border-transparent'
                  }`
                }
              >
                <Icon className="w-[18px] h-[18px] flex-shrink-0" strokeWidth={1.8} />
                <span>{label}</span>
              </NavLink>
            ))}
          </nav>

          {/* Compact Daily KPI Summary in Rail */}
          <div className="p-3.5 rounded-xl bg-[#10171c] border border-white/[0.07] space-y-2.5 text-xs">
            <div className="flex items-center justify-between">
              <span className="text-[#9cb3aa]">{APP_STRINGS.sanctuary.todayLabel}</span>
              <span className="text-base font-bold tabular-nums text-emerald-400">
                {snapshot?.todayTotal ?? 0}
              </span>
            </div>
            <div className="flex items-center justify-between">
              <span className="text-[#9cb3aa]">{APP_STRINGS.sanctuary.allTimeLabel}</span>
              <span className="text-sm font-bold tabular-nums text-[#f3c872]">
                {snapshot?.allTimeTotal ?? 0}
              </span>
            </div>
            <div className="pt-2 border-t border-white/[0.07] text-[#9cb3aa] leading-relaxed">
              {status.hasVoiceProfile
                ? APP_STRINGS.status.voiceEnrolled
                : APP_STRINGS.status.voiceNotEnrolled}
            </div>
          </div>
        </aside>

        <main className="flex-1 min-w-0 overflow-y-auto p-6">
          <div className="max-w-5xl mx-auto">
            <Outlet />
          </div>
        </main>
      </div>

      {celebration && <CelebrationOverlay payload={celebration} onClose={dismissCelebration} />}
      {reminder && <ReminderToast payload={reminder} onDismiss={dismissReminder} />}
    </div>
  );
}
