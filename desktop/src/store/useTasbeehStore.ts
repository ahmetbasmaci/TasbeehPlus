import { create } from 'zustand';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import { syncAppearance } from '../services/theme';
import type {
  AppSettings,
  AudioDeviceInfo,
  DashboardSnapshot,
  FeedbackStorageInfo,
  HudSettings,
  PipelineStatus,
  QueueTemplate,
  RecognitionEvent,
  UpdateState,
  WirdProgress,
} from '../types/models';

export interface Notice {
  id: number;
  text: string;
  undo?: () => Promise<void>;
}

let noticeSeq = 1;
let snapshotReqSeq = 0;

interface TasbeehState {
  snapshot: DashboardSnapshot | null;
  status: PipelineStatus;
  settings: AppSettings | null;
  microphones: AudioDeviceInfo[];
  queueTemplates: QueueTemplate[];
  feedbackInfo: FeedbackStorageInfo | null;
  audioLevel: number;
  focusDhikrId: number | null;
  liveFeed: RecognitionEvent[];
  reportedClipIds: number[];
  notice: Notice | null;
  enrollProgress: number;
  isEnrolling: boolean;
  errorMessage: string | null;
  update: UpdateState | null;
  isUpdating: boolean;

  hydrate: () => Promise<void>;
  refreshSnapshot: () => Promise<void>;
  refreshMicrophones: () => Promise<void>;
  refreshFeedbackInfo: () => Promise<void>;
  clearFeedbackClips: () => Promise<void>;
  setAudioLevel: (level: number) => void;
  setStatus: (status: PipelineStatus) => void;
  setSettings: (settings: AppSettings) => void;
  pushRecognition: (ev: RecognitionEvent) => void;
  setEnrollProgress: (progress: number) => void;
  setSnapshot: (snapshot: DashboardSnapshot) => void;
  setUpdateReady: (version: string) => void;
  setUpdateState: (update: UpdateState) => void;
  checkForUpdates: () => Promise<void>;
  installUpdate: () => Promise<void>;
  exportBackup: () => Promise<void>;
  importBackup: () => Promise<void>;
  exportSyncBundle: () => Promise<void>;
  importSyncBundle: () => Promise<void>;
  savePngCard: (bytes: number[]) => Promise<void>;
  restoreDefaultWirds: () => Promise<void>;
  startQueue: (queueId: string) => Promise<void>;
  skipQueueStep: () => Promise<void>;
  stopQueue: () => Promise<void>;
  setFocus: (dhikrId: number) => void;
  showNotice: (text: string, undo?: () => Promise<void>) => void;
  dismissNotice: () => void;
  dismissError: () => void;
  undoLast: (dhikrId: number) => Promise<void>;
  togglePrimaryListening: () => Promise<void>;
  snoozeListening: (minutes: number) => Promise<void>;
  cancelSnooze: () => Promise<void>;
  stopListening: () => Promise<void>;
  incrementManual: (dhikrId: number) => Promise<void>;
  createWird: (phrase: string, dailyTarget: number, targetDays: number, celebrationEnabled: boolean) => Promise<void>;
  renewWird: (wird: WirdProgress) => Promise<void>;
  deleteWird: (wird: WirdProgress) => Promise<void>;
  saveSettings: (next: AppSettings) => Promise<void>;
  updateHudSettings: (hud: HudSettings) => Promise<void>;
  toggleHud: () => Promise<void>;
  unlockHud: () => Promise<void>;
  startVoiceEnrollment: (mode?: 'normal' | 'whisper') => Promise<void>;
  clearVoiceProfile: () => Promise<void>;
  reportFalsePositive: (clipId: number) => Promise<void>;
  reportMissedDhikr: (clipId: number, dhikrId: number) => Promise<void>;
}

const DEFAULT_STATUS: PipelineStatus = {
  isListening: false,
  isPaused: false,
  modelsReady: false,
  hasVoiceProfile: false,
  accurateAvailable: false,
  activeEngine: 'fastconformer',
  executionProvider: 'cpu',
  lastLatencyMs: 0,
  statusMessage: APP_STRINGS.status.loading,
};

export const useTasbeehStore = create<TasbeehState>((set, get) => ({
  snapshot: null,
  status: DEFAULT_STATUS,
  settings: null,
  microphones: [],
  queueTemplates: [],
  feedbackInfo: null,
  audioLevel: 0,
  focusDhikrId: null,
  liveFeed: [],
  reportedClipIds: [],
  notice: null,
  enrollProgress: 0,
  isEnrolling: false,
  errorMessage: null,
  update: null,
  isUpdating: false,

  hydrate: async () => {
    let lastErr: unknown = null;
    for (let attempt = 0; attempt < 4; attempt++) {
      try {
        const [snapshot, status, settings, microphones, update, queueTemplates, feedbackInfo] = await Promise.all([
          tauriBridge.getDashboardSnapshot(),
          tauriBridge.getPipelineStatus(),
          tauriBridge.getSettings(),
          tauriBridge.listMicrophones(),
          tauriBridge.getUpdateState(),
          tauriBridge.listQueueTemplates(),
          tauriBridge.getFeedbackStorageInfo(),
        ]);
        syncAppearance(settings.theme, settings.palette);
        set({ snapshot, status, settings, microphones, update, queueTemplates, feedbackInfo, errorMessage: null });
        return;
      } catch (err) {
        lastErr = err;
        await new Promise((resolve) => setTimeout(resolve, 200));
      }
    }
    set({ errorMessage: String(lastErr) });
  },

  refreshSnapshot: async () => {
    const seq = ++snapshotReqSeq;
    try {
      const snapshot = await tauriBridge.getDashboardSnapshot();
      if (seq === snapshotReqSeq) {
        set({ snapshot });
      }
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

  refreshFeedbackInfo: async () => {
    try {
      const feedbackInfo = await tauriBridge.getFeedbackStorageInfo();
      set({ feedbackInfo });
    } catch {
      // Ignore transient error
    }
  },

  clearFeedbackClips: async () => {
    try {
      const feedbackInfo = await tauriBridge.clearFeedbackClips();
      set({ feedbackInfo });
      get().showNotice(APP_STRINGS.settings.feedbackCleared);
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  setAudioLevel: (audioLevel) => {
    if (document.hidden) return;
    set({ audioLevel });
  },

  setStatus: (status) => set({ status }),

  setSettings: (settings) => {
    syncAppearance(settings.theme, settings.palette);
    set({ settings });
  },

  pushRecognition: (ev) => {
    set((state) => {
      const hasHits = ev.hits.length > 0;
      const nextFeed = [ev, ...state.liveFeed].slice(0, UI_LIMITS.MAX_LIVE_FEED_ITEMS);
      return {
        liveFeed: nextFeed,
        focusDhikrId: hasHits ? ev.hits[0].dhikrId : state.focusDhikrId,
        status: {
          ...state.status,
          lastLatencyMs: ev.latencyMs,
        },
      };
    });
    // Authoritative snapshot is now pushed directly from Rust on hits (`tasbeeh://snapshot-updated`).
  },

  setEnrollProgress: (enrollProgress) => set({ enrollProgress }),

  setSnapshot: (snapshot) => {
    ++snapshotReqSeq;
    set({ snapshot });
  },

  setUpdateReady: (readyVersion) =>
    set(({ update }) => ({
      update: {
        currentVersion: update?.currentVersion ?? '',
        status: 'ready',
        availableVersion: readyVersion,
        readyVersion,
        progressPercent: 100,
        errorMessage: null,
      },
    })),

  setUpdateState: (update) => set({ update }),

  checkForUpdates: async () => {
    try {
      const update = await tauriBridge.checkForUpdates();
      set({ update });
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  exportBackup: async () => {
    try {
      const saved = await tauriBridge.exportBackup();
      if (saved) get().showNotice(APP_STRINGS.settings.backupExported);
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  importBackup: async () => {
    try {
      const snapshot = await tauriBridge.importBackup();
      if (snapshot) {
        set({ snapshot });
        get().showNotice(APP_STRINGS.settings.backupRestored);
      }
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  exportSyncBundle: async () => {
    try {
      const saved = await tauriBridge.exportSyncBundle();
      if (saved) get().showNotice(APP_STRINGS.settings.syncExported);
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  importSyncBundle: async () => {
    try {
      const merged = await tauriBridge.importSyncBundle();
      if (merged !== null) {
        get().showNotice(APP_STRINGS.settings.syncImported(merged));
      }
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  savePngCard: async (bytes) => {
    try {
      const saved = await tauriBridge.savePngCard(bytes);
      if (saved) get().showNotice(APP_STRINGS.stats.shareSaved);
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  restoreDefaultWirds: async () => {
    try {
      const snapshot = await tauriBridge.restoreDefaultWirds();
      set({ snapshot });
      get().showNotice(APP_STRINGS.wird.restoredDefaults);
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  startQueue: async (queueId) => {
    try {
      const session = await tauriBridge.startQueue(queueId);
      if (session) get().showNotice(APP_STRINGS.wird.queueStarted(session.title));
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  skipQueueStep: async () => {
    try {
      await tauriBridge.skipQueueStep();
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  stopQueue: async () => {
    try {
      await tauriBridge.stopQueue();
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  installUpdate: async () => {
    set({ isUpdating: true, errorMessage: null });
    try {
      await tauriBridge.installUpdate();
    } catch (err) {
      console.error(err);
      set({ isUpdating: false, errorMessage: APP_STRINGS.update.failed });
    }
  },

  setFocus: (focusDhikrId) => set({ focusDhikrId }),
  showNotice: (text, undo) => set({ notice: { id: ++noticeSeq, text, undo } }),
  dismissNotice: () => set({ notice: null }),
  dismissError: () => set({ errorMessage: null }),

  undoLast: async (dhikrId) => {
    try {
      const { dhikrName, count, snapshot } = await tauriBridge.undoLastCount(dhikrId);
      set({ snapshot });
      get().showNotice(
        dhikrName ? APP_STRINGS.today.undone(count, dhikrName) : APP_STRINGS.today.nothingToUndo,
      );
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  togglePrimaryListening: async () => {
    const { status } = get();
    try {
      const next = status.isListening
        ? await tauriBridge.stopListening()
        : await tauriBridge.startListening();
      set({ status: next, errorMessage: null, audioLevel: next.isListening ? get().audioLevel : 0 });
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  snoozeListening: async (minutes) => {
    try {
      const next = await tauriBridge.snoozeListening(minutes);
      set({ status: next, audioLevel: 0, errorMessage: null });
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  cancelSnooze: async () => {
    try {
      const next = await tauriBridge.cancelSnooze();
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
      set({ snapshot, focusDhikrId: dhikrId });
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

  renewWird: async (wird) => {
    try {
      const snapshot = await tauriBridge.renewWirdGoal(wird.goalId);
      set({ snapshot });
      get().showNotice(APP_STRINGS.wird.renewed(wird.dhikrName));
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },

  deleteWird: async (wird) => {
    set({ snapshot: await tauriBridge.deleteWirdGoal(wird.goalId) });
    get().showNotice(APP_STRINGS.wird.removed(wird.dhikrName), async () => {
      set({ snapshot: await tauriBridge.restoreWirdGoal(wird.goalId), notice: null });
    });
  },

  saveSettings: async (next) => {
    syncAppearance(next.theme, next.palette);
    const status = await tauriBridge.saveSettings(next);
    set({ settings: next, status });
  },

  updateHudSettings: async (hud) => {
    const prev = get().settings?.hud;
    const updated = await tauriBridge.updateHudSettings(hud);
    set({ settings: updated });
    if (!prev?.clickThrough && updated.hud.clickThrough) {
      get().showNotice(APP_STRINGS.settings.lockedToast(updated.hud.lockShortcut));
    }
  },

  toggleHud: async () => {
    const updated = await tauriBridge.toggleHud();
    set({ settings: updated });
  },

  unlockHud: async () => {
    try {
      const updated = await tauriBridge.unlockHudPosition();
      set({ settings: updated });
    } catch (err) {
      set({ errorMessage: String(err) });
    }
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
        notice: { id: ++noticeSeq, text: APP_STRINGS.today.corrected },
        errorMessage: null,
      }));
      void get().refreshFeedbackInfo();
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
        focusDhikrId: dhikrId,
        notice: { id: ++noticeSeq, text: APP_STRINGS.today.corrected },
        errorMessage: null,
      }));
      void get().refreshFeedbackInfo();
    } catch (err) {
      set({ errorMessage: String(err) });
    }
  },
}));
