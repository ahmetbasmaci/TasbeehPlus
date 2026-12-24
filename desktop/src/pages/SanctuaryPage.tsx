import { useState } from 'react';
import { Link } from 'react-router-dom';
import {
  BookOpenCheck,
  CheckCircle2,
  Clock,
  Plus,
  RotateCcw,
  ShieldCheck,
  Sparkles,
} from 'lucide-react';
import { AcousticSanctuaryOrb } from '../components/AcousticSanctuaryOrb';
import { APP_ROUTES } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';

function decisionLabel(source: string): string {
  switch (source) {
    case 'fastconformer':
      return APP_STRINGS.sanctuary.decisionFastConformer;
    case 'whisper-turbo-pro':
      return APP_STRINGS.sanctuary.decisionWhisperTurboPro;
    case 'ctc-open-vocab':
      return APP_STRINGS.sanctuary.decisionCtcOpenVocab;
    case 'low-conf-reject':
      return APP_STRINGS.sanctuary.decisionLowConf;
    case 'filler-veto':
      return APP_STRINGS.sanctuary.decisionFillerVeto;
    case 'consensus':
      return APP_STRINGS.sanctuary.decisionConsensus;
    case 'acoustic-classifier':
      return APP_STRINGS.sanctuary.decisionAcoustic;
    case 'classifier-veto':
      return APP_STRINGS.sanctuary.decisionVeto;
    case 'voice-prototype':
      return APP_STRINGS.sanctuary.decisionVoicePrototype;
    case 'whisper-custom':
      return APP_STRINGS.sanctuary.decisionCustom;
    default:
      return '';
  }
}

export function SanctuaryPage() {
  const {
    snapshot,
    status,
    audioLevel,
    lastPulseId,
    lastHighlightedDhikrId,
    liveFeed,
    reportedClipIds,
    feedbackNotice,
    incrementManual,
    reportFalsePositive,
    reportMissedDhikr,
  } = useTasbeehStore();

  const [missedPickerClipId, setMissedPickerClipId] = useState<number | null>(null);

  // Strictly show ONLY active daily Wirds on the Live Tasbeeh page
  const activeWirds = snapshot?.wirds ?? [];
  const latestEvent = liveFeed[0] ?? null;

  return (
    <div className="space-y-6">
      {/* Acoustic Sanctuary Stage */}
      <section className="p-6 rounded-2xl bg-[#10171c] border border-white/[0.08] flex flex-col md:flex-row items-center gap-6">
        <AcousticSanctuaryOrb
          todayTotal={snapshot?.todayTotal ?? 0}
          audioLevel={audioLevel}
          isListening={status.isListening}
          isPaused={status.isPaused}
          pulseId={lastPulseId}
        />

        <div className="flex-1 min-w-0 w-full space-y-3.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-lg font-bold text-[#ecf3f0]">
              {APP_STRINGS.sanctuary.liveStageTitle}
            </h2>
            <div className="flex items-center gap-3 text-xs text-[#9cb3aa] tabular-nums">
              <span>
                {APP_STRINGS.sanctuary.weekLabel}:{' '}
                <strong className="text-[#ecf3f0]">{snapshot?.weekTotal ?? 0}</strong>
              </span>
              <span>
                {APP_STRINGS.sanctuary.monthLabel}:{' '}
                <strong className="text-[#ecf3f0]">{snapshot?.monthTotal ?? 0}</strong>
              </span>
            </div>
          </div>

          <div className="px-4 py-3.5 rounded-xl bg-[#090d10] border border-white/[0.08] min-h-[54px] flex items-center justify-between gap-3">
            {latestEvent ? (
              <>
                <span className="text-sm font-medium text-[#ecf3f0] leading-relaxed">
                  {latestEvent.transcript
                    ? `«${latestEvent.transcript}»`
                    : APP_STRINGS.sanctuary.ignoredNormalSpeech}
                </span>
                <span
                  className={`text-xs font-semibold tabular-nums whitespace-nowrap px-2.5 py-1 rounded-full ${
                    latestEvent.hits.length > 0
                      ? 'bg-emerald-500/15 text-emerald-400'
                      : 'bg-white/[0.05] text-[#9cb3aa]'
                  }`}
                >
                  {latestEvent.hits.length > 0
                    ? `+${latestEvent.hits.reduce((s, h) => s + h.count, 0)} • ${latestEvent.latencyMs}ms`
                    : `${latestEvent.latencyMs}ms`}
                </span>
              </>
            ) : (
              <span className="text-sm text-[#9cb3aa]">{APP_STRINGS.sanctuary.waitingPrompt}</span>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-5 text-xs text-[#9cb3aa] tabular-nums">
            <span>
              {APP_STRINGS.sanctuary.latencyLabel}:{' '}
              <strong className="text-emerald-400">
                {status.lastLatencyMs > 0 ? `${status.lastLatencyMs} ms` : '—'}
              </strong>
            </span>
            <span>
              {APP_STRINGS.sanctuary.providerLabel}:{' '}
              <strong className="text-[#ecf3f0]">{status.executionProvider.toUpperCase()}</strong>
            </span>
          </div>
        </div>
      </section>

      {/* Active Daily Wirds Counter Grid (Strictly Daily Wirds Only) */}
      <section className="space-y-3">
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <h2 className="text-base font-bold text-[#ecf3f0]">
            {APP_STRINGS.sanctuary.activeDhikrsTitle}
          </h2>
          <p className="text-xs text-[#9cb3aa]">{APP_STRINGS.sanctuary.activeDhikrsHint}</p>
        </div>

        {activeWirds.length === 0 ? (
          <div className="p-8 rounded-2xl bg-[#10171c] border border-white/[0.08] text-center space-y-3">
            <p className="text-sm text-[#9cb3aa]">{APP_STRINGS.sanctuary.emptyWirdsPrompt}</p>
            <Link
              to={APP_ROUTES.WIRD}
              className="inline-flex items-center gap-2 px-4 py-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold transition-colors"
            >
              <BookOpenCheck className="w-4 h-4" />
              <span>{APP_STRINGS.sanctuary.goToWirdsAction}</span>
            </Link>
          </div>
        ) : (
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3.5">
            {activeWirds.map((wird) => {
              const pct = Math.min(
                100,
                Math.round((wird.todayCount / Math.max(1, wird.dailyTarget)) * 100),
              );
              const isComplete = wird.isCompletedToday;
              const isRecent = lastHighlightedDhikrId === wird.dhikrId;

              return (
                <button
                  key={wird.goalId}
                  type="button"
                  onClick={() => void incrementManual(wird.dhikrId)}
                  className={`group text-right p-4 rounded-2xl bg-[#10171c] hover:bg-[#162026] border transition-colors space-y-3.5 cursor-pointer ${
                    isComplete
                      ? 'border-[#d4a853]/40'
                      : isRecent
                        ? 'border-emerald-500/45'
                        : 'border-white/[0.08] hover:border-emerald-500/35'
                  }`}
                >
                  <div className="flex items-start justify-between gap-3">
                    <div className="min-w-0">
                      <div className="font-dhikr text-xl font-bold text-[#ecf3f0] leading-snug truncate">
                        {wird.dhikrName}
                      </div>
                      <div className="text-xs text-[#9cb3aa] tabular-nums mt-0.5">
                        {APP_STRINGS.sanctuary.allTimeLabel}: {wird.allTimeCount}
                      </div>
                    </div>
                    <div className="flex items-center gap-1.5 flex-shrink-0">
                      <span
                        className={`text-2xl font-bold tabular-nums ${
                          isComplete ? 'text-[#f3c872]' : 'text-emerald-400'
                        }`}
                      >
                        {wird.todayCount}
                      </span>
                      <span className="w-6 h-6 rounded-lg bg-white/[0.05] group-hover:bg-emerald-500/20 flex items-center justify-center text-[#9cb3aa] group-hover:text-emerald-300 transition-colors">
                        <Plus className="w-3.5 h-3.5" />
                      </span>
                    </div>
                  </div>

                  <div className="space-y-1.5">
                    <div className="h-1.5 w-full rounded-full bg-[#090d10] overflow-hidden">
                      <div
                        className={`h-full rounded-full transition-all duration-300 ${
                          isComplete ? 'bg-[#d4a853]' : 'bg-emerald-500'
                        }`}
                        style={{ width: `${pct}%` }}
                      />
                    </div>
                    <div className="flex items-center justify-between text-xs text-[#9cb3aa] tabular-nums">
                      <span>الهدف {wird.dailyTarget}</span>
                      <span>{pct}%</span>
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </section>

      {/* Live Voice Recognition Feed */}
      <section className="p-5 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-sm font-bold text-[#ecf3f0] flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-emerald-400" strokeWidth={1.8} />
            <span>{APP_STRINGS.sanctuary.liveFeedTitle}</span>
          </h3>
          <span className="inline-flex items-center gap-1.5 text-[11px] font-medium text-emerald-300/90 bg-emerald-500/10 border border-emerald-500/20 px-2.5 py-1 rounded-full">
            <ShieldCheck className="w-3.5 h-3.5" />
            <span>{APP_STRINGS.sanctuary.classifierBadge}</span>
          </span>
        </div>

        {feedbackNotice && (
          <div className="px-3.5 py-2 rounded-xl bg-emerald-500/10 border border-emerald-500/25 text-xs text-emerald-300 flex items-center gap-2">
            <CheckCircle2 className="w-3.5 h-3.5 flex-shrink-0" />
            <span>{feedbackNotice}</span>
          </div>
        )}

        {liveFeed.length === 0 ? (
          <p className="text-xs text-[#9cb3aa] py-4 text-center">
            {APP_STRINGS.sanctuary.liveFeedEmpty}
          </p>
        ) : (
          <div className="divide-y divide-white/[0.06] max-h-72 overflow-y-auto">
            {liveFeed.map((ev, idx) => {
              const summary = !ev.speakerAccepted
                ? APP_STRINGS.sanctuary.ignoredOtherSpeaker
                : ev.hits.length > 0
                  ? ev.hits.map((h) => `+${h.count} ${h.displayName}`).join(' • ')
                  : APP_STRINGS.sanctuary.ignoredNormalSpeech;

              const isReported = ev.clipId !== null && reportedClipIds.includes(ev.clipId);
              const isPickingMissed = ev.clipId !== null && missedPickerClipId === ev.clipId;
              const srcTag = decisionLabel(ev.decisionSource);
              const confPct =
                ev.classifierConfidence !== null
                  ? Math.round(ev.classifierConfidence * 100)
                  : null;

              return (
                <div key={`${ev.timestamp}-${ev.clipId ?? idx}`} className="py-2.5 space-y-2 text-xs">
                  <div className="flex items-center justify-between gap-4">
                    <div className="min-w-0">
                      <div className="font-semibold text-[#ecf3f0] truncate">
                        {ev.transcript || (ev.hits.length > 0 ? ev.hits[0].displayName : '—')}
                      </div>
                      <div className="mt-0.5 flex flex-wrap items-center gap-2">
                        <span
                          className={
                            ev.hits.length > 0 ? 'text-emerald-400 font-medium' : 'text-[#9cb3aa]'
                          }
                        >
                          {summary}
                        </span>
                        {srcTag && (
                          <span className="text-[11px] text-[#9cb3aa] bg-white/[0.04] px-2 py-0.5 rounded-md tabular-nums">
                            {srcTag}
                            {confPct !== null && ev.hits.length > 0 ? ` • ${confPct}%` : ''}
                          </span>
                        )}
                      </div>
                    </div>

                    <div className="flex items-center gap-2.5 text-[#9cb3aa] tabular-nums whitespace-nowrap flex-shrink-0">
                      {ev.clipId !== null && !ev.isPartial && (
                        isReported ? (
                          <span className="inline-flex items-center gap-1 text-[11px] text-emerald-400 bg-emerald-500/10 px-2 py-1 rounded-lg">
                            <CheckCircle2 className="w-3 h-3" />
                            <span>{APP_STRINGS.sanctuary.reportedBadge}</span>
                          </span>
                        ) : ev.hits.length > 0 ? (
                          <button
                            type="button"
                            onClick={() => void reportFalsePositive(ev.clipId!)}
                            className="inline-flex items-center gap-1 text-[11px] font-medium text-amber-300 bg-amber-500/10 hover:bg-amber-500/20 border border-amber-500/25 px-2 py-1 rounded-lg transition-colors cursor-pointer"
                          >
                            <RotateCcw className="w-3 h-3" />
                            <span>{APP_STRINGS.sanctuary.reportFalsePositive}</span>
                          </button>
                        ) : activeWirds.length > 0 ? (
                          <button
                            type="button"
                            onClick={() =>
                              setMissedPickerClipId(isPickingMissed ? null : ev.clipId)
                            }
                            className="inline-flex items-center gap-1 text-[11px] font-medium text-[#cfe0d9] bg-white/[0.05] hover:bg-white/[0.1] border border-white/[0.1] px-2 py-1 rounded-lg transition-colors cursor-pointer"
                          >
                            <Plus className="w-3 h-3" />
                            <span>{APP_STRINGS.sanctuary.reportMissedDhikr}</span>
                          </button>
                        ) : null
                      )}
                      <span>{ev.latencyMs}ms</span>
                      <span className="inline-flex items-center gap-1">
                        <Clock className="w-3 h-3" />
                        {ev.timestamp}
                      </span>
                    </div>
                  </div>

                  {isPickingMissed && ev.clipId !== null && !isReported && (
                    <div className="flex flex-wrap items-center gap-2 pt-1">
                      {activeWirds.map((w) => (
                        <button
                          key={w.goalId}
                          type="button"
                          onClick={() => {
                            setMissedPickerClipId(null);
                            void reportMissedDhikr(ev.clipId!, w.dhikrId);
                          }}
                          className="text-[11px] font-medium px-2.5 py-1 rounded-lg bg-emerald-600/20 hover:bg-emerald-600/35 text-emerald-300 border border-emerald-500/30 transition-colors cursor-pointer"
                        >
                          {w.dhikrName}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
