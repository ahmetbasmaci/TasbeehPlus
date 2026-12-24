import { create } from 'zustand';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import type {
  AppSettings,
  AudioDeviceInfo,
  CelebrationPayload,
  DashboardSnapshot,
  HudSettings,
  PipelineStatus,
  RecognitionEvent,
  ReminderPayload,
} from '../types/models';

interface TasbeehState {
  snapshot: DashboardSnapshot | null;
  status: PipelineStatus;
  settings: AppSettings | null;
  microphones: AudioDeviceInfo[];
  audioLevel: number;
  lastPulseId: number;
  lastHighlightedDhikrId: number | null;
  liveFeed: RecognitionEvent[];
  reportedClipIds: number[];
  feedbackNotice: string | null;
  celebration: CelebrationPayload | null;
  reminder: ReminderPayload | null;
  enrollProgress: number;
  isEnrolling: boolean;
  enrollingDhikrId: number | null;
  dhikrEnrollProgress: number;
  errorMessage: string | null;

  hydrate: () => Promise<void>;
  refreshSnapshot: () => Promise<void>;
  refreshMicrophones: () => Promise<void>;
  setAudioLevel: (level: number) => void;
  setStatus: (status: PipelineStatus) => void;
  setSettings: (settings: AppSettings) => void;
  pushRecognition: (ev: RecognitionEvent) => void;
  setEnrollProgress: (progress: number) => void;
  setDhikrEnrollProgress: (payload: { dhikrId: number; progress: number }) => void;
  triggerCelebration: (payload: CelebrationPayload) => void;
  dismissCelebration: () => void;
  showReminder: (payload: ReminderPayload) => void;
  dismissReminder: () => void;
  togglePrimaryListening: () => Promise<void>;
  stopListening: () => Promise<void>;
  incrementManual: (dhikrId: number) => Promise<void>;
  createWird: (phrase: string, dailyTarget: number, targetDays: number, celebrationEnabled: boolean) => Promise<void>;
  deleteWird: (goalId: number) => Promise<void>;
  saveSettings: (next: AppSettings) => Promise<void>;
  updateHudSettings: (hud: HudSettings) => Promise<void>;
  toggleHud: () => Promise<void>;
  startVoiceEnrollment: (mode?: 'normal' | 'whisper') => Promise<void>;
  clearVoiceProfile: () => Promise<void>;
  reportFalsePositive: (clipId: number) => Promise<void>;
  reportMissedDhikr: (clipId: number, dhikrId: number) => Promise<void>;
  enrollDhikrPrototype: (dhikrId: number) => Promise<void>;
  clearDhikrPrototype: (dhikrId: number) => Promise<void>;
}

const DEFAULT_STATUS: PipelineStatus = {
  isListening: false,
  isPaused: false,
  modelsReady: false,
  hasVoiceProfile: false,
  activeEngine: 'fastconformer',
  executionProvider: 'cpu',
  lastLatencyMs: 0,
  statusMessage: APP_STRINGS.status.initializing,
};

export const useTasbeehStore = create<TasbeehState>((set, get) => ({
  snapshot: null,
  status: DEFAULT_STATUS,
  settings: null,
  microphones: [],
  audioLevel: 0,
  lastPulseId: 0,
  lastHighlightedDhikrId: null,
  liveFeed: [],
  reportedClipIds: [],
  feedbackNotice: null,
  celebration: null,
  reminder: null,
  enrollProgress: 0,
  isEnrolling: false,
  enrollingDhikrId: null,
  dhikrEnrollProgress: 0,
  errorMessage: null,

  hydrate: async () => {
    let lastErr: unknown = null;
    for (let attempt = 0; attempt < 4; attempt++) {
      try {
        const [snapshot, status, settings, microphones] = await Promise.all([
          tauriBridge.getDashboardSnapshot(),
          tauriBridge.getPipelineStatus(),
          tauriBridge.getSettings(),
          tauriBridge.listMicrophones(),
        ]);
        set({ snapshot, status, settings, microphones, errorMessage: null });
        return;
      } catch (err) {
        lastErr = err;
        await new Promise((resolve) => setTimeout(resolve, 200));
      }
    }
    set({ errorMessage: String(lastErr) });
  },

  refreshSnapshot: async () => {
    try {
      const snapshot = await tauriBridge.getDashboardSnapshot();
      set({ snapshot });
    } catch {
      // Ignore transient refresh error
    }
  },

  refreshMicrophones: async () => {
    try {
      const microphones = await tauriBridge.listMicrophones();
      set({ microphones });
    } catch {
      // Ignore device enumeration error
    }
  },

  setAudioLevel: (audioLevel) => set({ audioLevel }),

  setStatus: (status) => set({ status }),

  setSettings: (settings) => set({ settings }),

  pushRecognition: (ev) => {
    set((state) => {
      const hasHits = ev.hits.length > 0;
      const nextFeed = [ev, ...state.liveFeed].slice(0, UI_LIMITS.MAX_LIVE_FEED_ITEMS);
      return {
        liveFeed: nextFeed,
        lastPulseId: hasHits ? state.lastPulseId + 1 : state.lastPulseId,
        lastHighlightedDhikrId: hasHits ? ev.hits[0].dhikrId : state.lastHighlightedDhikrId,
        status: {
          ...state.status,
          lastLatencyMs: ev.latencyMs,
        },
      };
    });
    if (ev.hits.length > 0) {
      void get().refreshSnapshot();
    }
  },

  setEnrollProgress: (enrollProgress) => set({ enrollProgress }),

  setDhikrEnrollProgress: ({ dhikrId, progress }) =>
    set((state) =>
      state.enrollingDhikrId === dhikrId ? { dhikrEnrollProgress: progress } : state,
    ),

  triggerCelebration: (celebration) => set({ celebration }),
  dismissCelebration: () => set({ celebration: null }),

  showReminder: (reminder) => set({ reminder }),
  dismissReminder: () => set({ reminder: null }),

  togglePrimaryListening: async () => {
    const { status } = get();
    try {
      let next: PipelineStatus;
      if (!status.isListening) {
        next = await tauriBridge.startListening();
      } else if (status.isPaused) {
        next = await tauriBridge.resumeListening();
      } else {
        next = await tauriBridge.pauseListening();
      }
      set({ status: next, errorMessage: null });
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  stopListening: async () => {
    try {
      const next = await tauriBridge.stopListening();
      set({ status: next, audioLevel: 0 });
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  incrementManual: async (dhikrId) => {
    try {
      const snapshot = await tauriBridge.incrementDhikrManual(dhikrId);
      set((state) => ({
        snapshot,
        lastPulseId: state.lastPulseId + 1,
        lastHighlightedDhikrId: dhikrId,
      }));
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  createWird: async (phrase, dailyTarget, targetDays, celebrationEnabled) => {
    const snapshot = await tauriBridge.createWirdGoal(
      phrase,
      dailyTarget,
      targetDays,
      celebrationEnabled,
    );
    set({ snapshot });
  },

  deleteWird: async (goalId) => {
    const snapshot = await tauriBridge.deleteWirdGoal(goalId);
    set({ snapshot });
  },

  saveSettings: async (next) => {
    const status = await tauriBridge.saveSettings(next);
    set({ settings: next, status });
  },

  updateHudSettings: async (hud) => {
    const updated = await tauriBridge.updateHudSettings(hud);
    set({ settings: updated });
  },

  toggleHud: async () => {
    const updated = await tauriBridge.toggleHud();
    set({ settings: updated });
  },

  startVoiceEnrollment: async (mode = 'normal') => {
    set({ isEnrolling: true, enrollProgress: 0, errorMessage: null });
    try {
      const secs =
        mode === 'whisper'
          ? UI_LIMITS.WHISPER_ENROLL_SECONDS
          : UI_LIMITS.VOICE_ENROLL_SECONDS;
      const status = await tauriBridge.enrollVoiceProfile(secs, mode);
      const snapshot = await tauriBridge.getDashboardSnapshot();
      set({ status, snapshot, isEnrolling: false, enrollProgress: 1 });
    } catch (err) {
      set({ isEnrolling: false, errorMessage: String(err) });
      throw err;
    }
  },

  clearVoiceProfile: async () => {
    const status = await tauriBridge.clearVoiceProfile();
    const snapshot = await tauriBridge.getDashboardSnapshot();
    set({ status, snapshot });
  },

  reportFalsePositive: async (clipId) => {
    try {
      const res = await tauriBridge.reportFalsePositive(clipId);
      set((state) => ({
        snapshot: res.snapshot,
        reportedClipIds: [...state.reportedClipIds, clipId],
        feedbackNotice: `${APP_STRINGS.sanctuary.feedbackSavedPrefix} ${res.totalFeedbackClips}`,
        errorMessage: null,
      }));
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  reportMissedDhikr: async (clipId, dhikrId) => {
    try {
      const res = await tauriBridge.reportMissedDhikr(clipId, dhikrId);
      set((state) => ({
        snapshot: res.snapshot,
        reportedClipIds: [...state.reportedClipIds, clipId],
        lastPulseId: state.lastPulseId + 1,
        lastHighlightedDhikrId: dhikrId,
        feedbackNotice: `${APP_STRINGS.sanctuary.feedbackSavedPrefix} ${res.totalFeedbackClips}`,
        errorMessage: null,
      }));
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  enrollDhikrPrototype: async (dhikrId) => {
    set({ enrollingDhikrId: dhikrId, dhikrEnrollProgress: 0, errorMessage: null });
    try {
      const snapshot = await tauriBridge.enrollDhikrPrototype(
        dhikrId,
        UI_LIMITS.DHIKR_PROTOTYPE_ENROLL_SECONDS,
      );
      set({ snapshot, enrollingDhikrId: null, dhikrEnrollProgress: 1, errorMessage: null });
    } catch (err) {
      set({ enrollingDhikrId: null, dhikrEnrollProgress: 0, errorMessage: String(err) });
    }
  },

  clearDhikrPrototype: async (dhikrId) => {
    try {
      const snapshot = await tauriBridge.clearDhikrPrototype(dhikrId);
      set({ snapshot, errorMessage: null });
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },
}));
