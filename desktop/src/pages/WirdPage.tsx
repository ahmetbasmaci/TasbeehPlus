import { useState, type FormEvent } from 'react';
import {
  CheckCircle2,
  Infinity as InfinityIcon,
  Mic,
  PartyPopper,
  Plus,
  RotateCcw,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import { useTasbeehStore } from '../store/useTasbeehStore';

export function WirdPage() {
  const {
    snapshot,
    createWird,
    deleteWird,
    triggerCelebration,
    enrollingDhikrId,
    dhikrEnrollProgress,
    enrollDhikrPrototype,
    clearDhikrPrototype,
  } = useTasbeehStore();

  const [phrase, setPhrase] = useState('');
  const [dailyTarget, setDailyTarget] = useState(100);
  const [isUnlimitedDays, setIsUnlimitedDays] = useState(true);
  const [customDays, setCustomDays] = useState(30);
  const [celebrate, setCelebrate] = useState(true);
  const [submitting, setSubmitting] = useState(false);

  const wirds = snapshot?.wirds ?? [];
  const coreDhikrs = (snapshot?.dhikrs ?? []).filter((d) => !d.isCustom);
  const activeDhikrIds = new Set(wirds.map((w) => w.dhikrId));

  const resolvedTargetDays = isUnlimitedDays ? 0 : Math.max(1, customDays);

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    const cleaned = phrase.trim();
    if (!cleaned || submitting) return;
    setSubmitting(true);
    try {
      await createWird(cleaned, Math.max(1, dailyTarget), resolvedTargetDays, celebrate);
      setPhrase('');
    } finally {
      setSubmitting(false);
    }
  };

  const handleQuickAddCore = async (canonicalPhrase: string) => {
    if (submitting) return;
    setSubmitting(true);
    try {
      await createWird(canonicalPhrase, Math.max(1, dailyTarget), resolvedTargetDays, celebrate);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="space-y-6">
      {/* Persistent Built-in Core Adhkar Quick-Add Shelf */}
      <section className="p-5 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-3">
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <h2 className="text-base font-bold text-[#ecf3f0] flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-emerald-400" strokeWidth={1.8} />
            <span>{APP_STRINGS.wird.coreCatalogTitle}</span>
          </h2>
          <p className="text-xs text-[#9cb3aa]">{APP_STRINGS.wird.coreCatalogHint}</p>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
          {coreDhikrs.map((core) => {
            const isAdded = activeDhikrIds.has(core.id);
            return (
              <button
                key={core.id}
                type="button"
                disabled={isAdded || submitting}
                onClick={() => void handleQuickAddCore(core.canonicalPhrase)}
                className={`text-right px-4 py-3 rounded-xl border transition-colors flex items-center justify-between gap-3 ${
                  isAdded
                    ? 'bg-emerald-500/8 border-emerald-500/25 cursor-default'
                    : 'bg-[#090d10] hover:bg-[#162026] border-white/[0.08] hover:border-emerald-500/40 cursor-pointer'
                }`}
              >
                <span className="font-dhikr text-base font-bold text-[#ecf3f0] truncate">
                  {core.displayName}
                </span>
                {isAdded ? (
                  <span className="inline-flex items-center gap-1 text-[11px] font-semibold text-emerald-400 whitespace-nowrap flex-shrink-0">
                    <CheckCircle2 className="w-3.5 h-3.5" />
                    <span>{APP_STRINGS.wird.alreadyInWirdBadge}</span>
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-1 text-[11px] font-semibold text-emerald-300 bg-emerald-500/15 px-2.5 py-1 rounded-lg whitespace-nowrap flex-shrink-0">
                    <Plus className="w-3 h-3" />
                    <span>{APP_STRINGS.wird.quickAddAction}</span>
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </section>

      {/* Add Custom / Any Dhikr Form */}
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="p-6 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-4"
      >
        <h2 className="text-base font-bold text-[#ecf3f0]">{APP_STRINGS.wird.createTitle}</h2>

        <div className="space-y-1.5">
          <label htmlFor="dhikr-phrase" className="block text-xs font-medium text-[#9cb3aa]">
            {APP_STRINGS.wird.phraseLabel}
          </label>
          <input
            id="dhikr-phrase"
            type="text"
            value={phrase}
            onChange={(e) => setPhrase(e.target.value)}
            placeholder={APP_STRINGS.wird.phrasePlaceholder}
            className="w-full px-3.5 py-2.5 rounded-xl bg-[#090d10] border border-white/[0.12] text-sm text-[#ecf3f0] placeholder:text-[#6c857c]"
          />
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
          <div className="space-y-1.5">
            <label htmlFor="daily-target" className="block text-xs font-medium text-[#9cb3aa]">
              {APP_STRINGS.wird.dailyTargetLabel}
            </label>
            <input
              id="daily-target"
              type="number"
              min={1}
              max={100000}
              value={dailyTarget}
              onChange={(e) => setDailyTarget(Number(e.target.value))}
              className="w-full px-3.5 py-2.5 rounded-xl bg-[#090d10] border border-white/[0.12] text-sm tabular-nums text-[#ecf3f0]"
            />
          </div>

          <div className="space-y-1.5">
            <span className="block text-xs font-medium text-[#9cb3aa]">
              {APP_STRINGS.wird.targetDaysLabel}
            </span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => setIsUnlimitedDays(true)}
                className={`flex-1 inline-flex items-center justify-center gap-1.5 min-h-[42px] px-3 py-2 rounded-xl border text-xs font-semibold transition-colors cursor-pointer ${
                  isUnlimitedDays
                    ? 'bg-emerald-600/20 border-emerald-500/50 text-emerald-300'
                    : 'bg-[#090d10] border-white/[0.12] text-[#9cb3aa] hover:text-[#ecf3f0]'
                }`}
              >
                <InfinityIcon className="w-3.5 h-3.5" />
                <span>{APP_STRINGS.wird.unlimitedDaysOption}</span>
              </button>
              <button
                type="button"
                onClick={() => setIsUnlimitedDays(false)}
                className={`min-h-[42px] px-3 py-2 rounded-xl border text-xs font-medium transition-colors cursor-pointer ${
                  !isUnlimitedDays
                    ? 'bg-emerald-600/20 border-emerald-500/50 text-emerald-300'
                    : 'bg-[#090d10] border-white/[0.12] text-[#9cb3aa] hover:text-[#ecf3f0]'
                }`}
              >
                {APP_STRINGS.wird.customDaysOption}
              </button>
            </div>
            {!isUnlimitedDays && (
              <input
                id="target-days"
                type="number"
                min={1}
                max={3650}
                value={customDays}
                onChange={(e) => setCustomDays(Number(e.target.value))}
                className="w-full mt-2 px-3.5 py-2 rounded-xl bg-[#090d10] border border-white/[0.12] text-sm tabular-nums text-[#ecf3f0]"
              />
            )}
          </div>

          <div className="flex items-end">
            <label className="flex items-center gap-2.5 text-xs text-[#ecf3f0] cursor-pointer py-2.5">
              <input
                type="checkbox"
                checked={celebrate}
                onChange={(e) => setCelebrate(e.target.checked)}
                className="w-4 h-4 rounded accent-emerald-500"
              />
              <span>{APP_STRINGS.wird.celebrateLabel}</span>
            </label>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2.5 pt-1">
          <button
            type="submit"
            disabled={!phrase.trim() || submitting}
            className="inline-flex items-center gap-2 min-h-[42px] px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-45 text-white text-xs font-semibold transition-colors cursor-pointer"
          >
            <Plus className="w-4 h-4" />
            <span>{APP_STRINGS.actions.addWird}</span>
          </button>

          <button
            type="button"
            onClick={() => {
              void tauriBridge.previewCelebrationOverlay().catch(() => {
                triggerCelebration({
                  dhikrName: wirds[0]?.dhikrName ?? 'أستغفر الله وأتوب إليه',
                  dailyTarget: wirds[0]?.dailyTarget ?? 100,
                });
              });
            }}
            className="inline-flex items-center gap-2 min-h-[42px] px-4 py-2 rounded-xl bg-[#162026] hover:bg-[#1c2830] border border-white/[0.08] text-[#f3c872] text-xs font-medium transition-colors cursor-pointer"
          >
            <PartyPopper className="w-4 h-4" />
            <span>{APP_STRINGS.actions.testCelebration}</span>
          </button>
        </div>
      </form>

      {/* Active Daily Wirds List */}
      <section className="space-y-3">
        <h2 className="text-base font-bold text-[#ecf3f0]">{APP_STRINGS.wird.activeListTitle}</h2>

        {wirds.length === 0 ? (
          <div className="p-6 rounded-2xl bg-[#10171c] border border-white/[0.08] text-xs text-[#9cb3aa] text-center">
            {APP_STRINGS.wird.emptyList}
          </div>
        ) : (
          <div className="space-y-3">
            {wirds.map((w) => {
              const isRecordingThis = enrollingDhikrId === w.dhikrId;
              const anyRecording = enrollingDhikrId !== null;

              return (
                <div
                  key={w.goalId}
                  className="p-5 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-3"
                >
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex flex-wrap items-center gap-2.5">
                      <span className="font-dhikr text-xl font-bold text-[#ecf3f0]">
                        {w.dhikrName}
                      </span>
                      <span
                        className={`text-xs font-semibold px-2.5 py-0.5 rounded-full ${
                          w.isCompletedToday
                            ? 'bg-[#d4a853]/15 text-[#f3c872]'
                            : 'bg-emerald-500/15 text-emerald-400'
                        }`}
                      >
                        {w.isCompletedToday
                          ? APP_STRINGS.wird.completedBadge
                          : APP_STRINGS.wird.inProgressBadge}
                      </span>
                      {w.hasVoicePrototype && (
                        <span className="inline-flex items-center gap-1 text-[11px] font-medium text-emerald-300 bg-emerald-500/10 border border-emerald-500/25 px-2 py-0.5 rounded-full tabular-nums">
                          <CheckCircle2 className="w-3 h-3" />
                          <span>
                            {APP_STRINGS.wird.trainedVoiceBadge} ({w.prototypeSampleCount}{' '}
                            {APP_STRINGS.wird.samplesSuffix})
                          </span>
                        </span>
                      )}
                    </div>

                    <div className="flex items-center gap-2">
                      {!w.hasVoicePrototype ? (
                        <button
                          type="button"
                          disabled={anyRecording}
                          onClick={() => void enrollDhikrPrototype(w.dhikrId)}
                          className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium text-emerald-300 bg-emerald-500/10 hover:bg-emerald-500/20 border border-emerald-500/25 disabled:opacity-45 transition-colors cursor-pointer"
                        >
                          <Mic className="w-3.5 h-3.5" />
                          <span>{APP_STRINGS.wird.trainVoiceBtn}</span>
                        </button>
                      ) : (
                        <>
                          <button
                            type="button"
                            disabled={anyRecording}
                            onClick={() => void enrollDhikrPrototype(w.dhikrId)}
                            className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs text-[#9cb3aa] hover:text-emerald-300 hover:bg-white/[0.06] disabled:opacity-45 transition-colors cursor-pointer"
                          >
                            <RotateCcw className="w-3.5 h-3.5" />
                            <span>{APP_STRINGS.wird.retrainVoiceBtn}</span>
                          </button>
                          <button
                            type="button"
                            disabled={anyRecording}
                            onClick={() => void clearDhikrPrototype(w.dhikrId)}
                            className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs text-[#9cb3aa] hover:text-amber-300 hover:bg-white/[0.06] disabled:opacity-45 transition-colors cursor-pointer"
                          >
                            <span>{APP_STRINGS.wird.clearVoiceBtn}</span>
                          </button>
                        </>
                      )}

                      <button
                        type="button"
                        onClick={() => void deleteWird(w.goalId)}
                        aria-label={APP_STRINGS.actions.deleteWird}
                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs text-[#9cb3aa] hover:text-red-300 hover:bg-red-500/15 transition-colors cursor-pointer"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                        <span>{APP_STRINGS.actions.deleteWird}</span>
                      </button>
                    </div>
                  </div>

                  {isRecordingThis && (
                    <div className="p-3 rounded-xl bg-emerald-500/10 border border-emerald-500/30 space-y-2">
                      <div className="flex items-center justify-between text-xs text-emerald-300">
                        <span className="font-medium">
                          {APP_STRINGS.wird.trainingPromptPrefix}{' '}
                          <strong className="font-dhikr text-sm text-white">«{w.dhikrName}»</strong>
                        </span>
                        <span className="tabular-nums font-bold">
                          {Math.round(dhikrEnrollProgress * 100)}%
                        </span>
                      </div>
                      <div className="h-1.5 rounded-full bg-[#090d10] overflow-hidden">
                        <div
                          className="h-full rounded-full bg-emerald-400 transition-all duration-100"
                          style={{ width: `${Math.round(dhikrEnrollProgress * 100)}%` }}
                        />
                      </div>
                    </div>
                  )}

                  <div className="h-2 rounded-full bg-[#090d10] overflow-hidden">
                    <div
                      className={`h-full rounded-full transition-all duration-300 ${
                        w.isCompletedToday ? 'bg-[#d4a853]' : 'bg-emerald-500'
                      }`}
                      style={{ width: `${Math.min(100, w.progressPercent)}%` }}
                    />
                  </div>

                  <div className="flex items-center justify-between text-xs text-[#9cb3aa] tabular-nums">
                    <span>
                      {w.todayCount} / {w.dailyTarget} ({Math.round(w.progressPercent)}%)
                    </span>
                    <span className="inline-flex items-center gap-1.5">
                      {w.targetDays <= 0 ? (
                        <>
                          <InfinityIcon className="w-3.5 h-3.5 text-emerald-400" />
                          <span>{APP_STRINGS.wird.unlimitedDaysBadge}</span>
                        </>
                      ) : (
                        <span>
                          اليوم {w.daysElapsed} من {w.targetDays} {APP_STRINGS.wird.daysSuffix}
                        </span>
                      )}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
