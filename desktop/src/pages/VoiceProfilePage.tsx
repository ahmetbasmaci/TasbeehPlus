import { useState } from 'react';
import { Fingerprint, Headphones, Trash2 } from 'lucide-react';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';

export function VoiceProfilePage() {
  const { status, isEnrolling, enrollProgress, startVoiceEnrollment, clearVoiceProfile } =
    useTasbeehStore();
  const [feedback, setFeedback] = useState<string | null>(null);

  const handleEnrollNormal = async () => {
    setFeedback(APP_STRINGS.voice.enrolling);
    try {
      await startVoiceEnrollment('normal');
      setFeedback(APP_STRINGS.voice.enrolledSuccess);
    } catch (err) {
      setFeedback(String(err));
    }
  };

  const handleEnrollWhisper = async () => {
    setFeedback(APP_STRINGS.voice.enrollingWhisper);
    try {
      await startVoiceEnrollment('whisper');
      setFeedback(APP_STRINGS.voice.enrolledWhisperSuccess);
    } catch (err) {
      setFeedback(String(err));
    }
  };

  const handleClear = async () => {
    await clearVoiceProfile();
    setFeedback(APP_STRINGS.voice.clearedSuccess);
  };

  return (
    <section className="p-6 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-5">
      <div className="flex items-start justify-between gap-4">
        <div className="space-y-1.5">
          <h2 className="text-lg font-bold text-[#ecf3f0]">{APP_STRINGS.voice.title}</h2>
          <p className="text-sm text-[#9cb3aa] leading-relaxed max-w-2xl">
            {APP_STRINGS.voice.description}
          </p>
        </div>
        <span
          className={`text-xs font-semibold px-3 py-1 rounded-full whitespace-nowrap ${
            status.hasVoiceProfile
              ? 'bg-emerald-500/15 text-emerald-400'
              : 'bg-white/[0.06] text-[#9cb3aa]'
          }`}
        >
          {status.hasVoiceProfile
            ? APP_STRINGS.status.voiceEnrolled
            : APP_STRINGS.status.voiceNotEnrolled}
        </span>
      </div>

      <div className="p-5 rounded-xl bg-[#090d10] border border-emerald-500/30 text-center space-y-2">
        <p className="font-dhikr text-2xl text-[#ecf3f0] leading-loose">
          {APP_STRINGS.voice.samplePrompt}
        </p>
        <p className="text-xs text-[#9cb3aa]">{APP_STRINGS.voice.whisperHint}</p>
      </div>

      <div className="space-y-2">
        <div className="h-2.5 w-full rounded-full bg-[#090d10] overflow-hidden">
          <div
            className="h-full rounded-full bg-emerald-500 transition-all duration-150"
            style={{ width: `${Math.round(enrollProgress * 100)}%` }}
          />
        </div>
        {feedback && <p className="text-xs text-emerald-400 font-medium">{feedback}</p>}
      </div>

      <div className="flex flex-wrap items-center gap-3">
        <button
          type="button"
          disabled={isEnrolling || !status.modelsReady}
          onClick={() => void handleEnrollNormal()}
          className="inline-flex items-center gap-2 min-h-[44px] px-5 py-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-45 text-white text-sm font-semibold transition-colors cursor-pointer"
        >
          <Fingerprint className="w-4 h-4" />
          <span>{APP_STRINGS.actions.enrollVoice}</span>
        </button>

        <button
          type="button"
          disabled={isEnrolling || !status.modelsReady}
          onClick={() => void handleEnrollWhisper()}
          className="inline-flex items-center gap-2 min-h-[44px] px-4 py-2.5 rounded-xl bg-[#162026] hover:bg-emerald-500/15 disabled:opacity-45 border border-emerald-500/30 text-sm font-medium text-emerald-300 transition-colors cursor-pointer"
        >
          <Headphones className="w-4 h-4" />
          <span>{APP_STRINGS.actions.enrollWhisperVoice}</span>
        </button>

        <button
          type="button"
          disabled={isEnrolling || !status.hasVoiceProfile}
          onClick={() => void handleClear()}
          className="inline-flex items-center gap-2 min-h-[44px] px-4 py-2.5 rounded-xl bg-[#162026] hover:bg-red-500/15 disabled:opacity-40 border border-white/[0.08] text-sm text-[#ecf3f0] hover:text-red-300 transition-colors cursor-pointer"
        >
          <Trash2 className="w-4 h-4" />
          <span>{APP_STRINGS.actions.clearVoice}</span>
        </button>
      </div>
    </section>
  );
}
