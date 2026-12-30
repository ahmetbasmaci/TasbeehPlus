import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  ActiveQueueSession,
  AppSettings,
  AudioDeviceInfo,
  DashboardSnapshot,
  FeedbackReportResult,
  FeedbackStorageInfo,
  HabitsReport,
  HudSettings,
  OverlayItem,
  PipelineStatus,
  QueueTemplate,
  ReminderPayload,
  StatsReport,
  UndoResult,
  UpdateState,
} from '../types/models';

export const tauriBridge = {
  getDashboardSnapshot: () => invoke<DashboardSnapshot>('get_dashboard_snapshot'),
  getPipelineStatus: () => invoke<PipelineStatus>('get_pipeline_status'),
  getSettings: () => invoke<AppSettings>('get_settings'),
  saveSettings: (settings: AppSettings) => invoke<PipelineStatus>('save_settings', { settings }),
  updateHudSettings: (hud: HudSettings) => invoke<AppSettings>('update_hud_settings', { hud }),
  toggleHud: () => invoke<AppSettings>('toggle_hud'),
  toggleHudCollapse: () => invoke<AppSettings>('toggle_hud_collapse'),
  flipHudSide: () => invoke<AppSettings>('flip_hud_side'),
  lockHudCurrentPosition: () => invoke<AppSettings>('lock_hud_current_position'),
  unlockHudPosition: () => invoke<AppSettings>('unlock_hud_position'),
  listMicrophones: () => invoke<AudioDeviceInfo[]>('list_microphones'),
  startListening: () => invoke<PipelineStatus>('start_listening'),
  pauseListening: () => invoke<PipelineStatus>('pause_listening'),
  resumeListening: () => invoke<PipelineStatus>('resume_listening'),
  stopListening: () => invoke<PipelineStatus>('stop_listening'),
  snoozeListening: (minutes: number) => invoke<PipelineStatus>('snooze_listening', { minutes }),
  cancelSnooze: () => invoke<PipelineStatus>('cancel_snooze'),
  incrementDhikrManual: (dhikrId: number) =>
    invoke<DashboardSnapshot>('increment_dhikr_manual', { dhikrId }),
  createWirdGoal: (phrase: string, dailyTarget: number, targetDays: number, celebrationEnabled: boolean) =>
    invoke<DashboardSnapshot>('create_wird_goal', {
      phrase,
      dailyTarget,
      targetDays,
      celebrationEnabled,
    }),
  renewWirdGoal: (goalId: number) => invoke<DashboardSnapshot>('renew_wird_goal', { goalId }),
  deleteWirdGoal: (goalId: number) => invoke<DashboardSnapshot>('delete_wird_goal', { goalId }),
  enrollVoiceProfile: (durationSecs: number, mode: 'normal' | 'whisper' = 'normal') =>
    invoke<PipelineStatus>('enroll_voice_profile', { durationSecs, mode }),
  clearVoiceProfile: () => invoke<PipelineStatus>('clear_voice_profile'),
  getNextReminder: () => invoke<ReminderPayload | null>('get_next_reminder'),
  getStatsReport: (period: string, startDate?: string | null, endDate?: string | null) =>
    invoke<StatsReport>('get_stats_report', {
      period,
      startDate: startDate ?? null,
      endDate: endDate ?? null,
    }),
  previewReminderOverlay: () => invoke<void>('preview_reminder_overlay'),
  previewCelebrationOverlay: () => invoke<void>('preview_celebration_overlay'),
  getPendingOverlay: () => invoke<OverlayItem | null>('get_pending_overlay'),
  hideOverlay: () => invoke<void>('hide_overlay'),
  reportFalsePositive: (clipId: number) =>
    invoke<FeedbackReportResult>('report_false_positive', { clipId }),
  reportMissedDhikr: (clipId: number, dhikrId: number) =>
    invoke<FeedbackReportResult>('report_missed_dhikr', { clipId, dhikrId }),
  getFeedbackStorageInfo: () => invoke<FeedbackStorageInfo>('get_feedback_storage_info'),
  clearFeedbackClips: () => invoke<FeedbackStorageInfo>('clear_feedback_clips'),
  restoreWirdGoal: (goalId: number) => invoke<DashboardSnapshot>('restore_wird_goal', { goalId }),
  undoLastCount: (dhikrId: number | null = null) => invoke<UndoResult>('undo_last_count', { dhikrId }),
  getHabitsReport: () => invoke<HabitsReport>('get_habits_report'),
  getUpdateState: () => invoke<UpdateState>('get_update_state'),
  checkForUpdates: () => invoke<UpdateState>('check_for_updates'),
  installUpdate: () => invoke<void>('install_update'),
  exportBackup: () => invoke<string | null>('export_backup'),
  importBackup: () => invoke<DashboardSnapshot | null>('import_backup'),
  exportSyncBundle: () => invoke<string | null>('export_sync_bundle'),
  importSyncBundle: () => invoke<number | null>('import_sync_bundle'),
  savePngCard: (bytes: number[]) => invoke<string | null>('save_png_card', { bytes }),
  listQueueTemplates: () => invoke<QueueTemplate[]>('list_queue_templates'),
  startQueue: (queueId: string) => invoke<ActiveQueueSession | null>('start_queue', { queueId }),
  skipQueueStep: () => invoke<ActiveQueueSession | null>('skip_queue_step'),
  stopQueue: () => invoke<void>('stop_queue'),
  restoreDefaultWirds: () => invoke<DashboardSnapshot>('restore_default_wirds'),
  openLogsFolder: () => invoke<void>('open_logs_folder'),
  openIssuePage: () => invoke<void>('open_issue_page'),
  showMainWindow: () => invoke<void>('show_main_window'),
  onEvent: <T>(eventName: string, handler: (payload: T) => void): Promise<UnlistenFn> =>
    listen<T>(eventName, (e) => handler(e.payload)),
};

/** Safe StrictMode-proof batch subscription: never leaks listeners even if one fails or unmounts mid-flight. */
export function subscribeEvents(
  registrations: ReadonlyArray<() => Promise<UnlistenFn>>,
): () => void {
  let disposed = false;
  const unsubs: UnlistenFn[] = [];
  void Promise.allSettled(registrations.map((register) => register())).then((results) => {
    for (const r of results) {
      if (r.status === 'fulfilled') {
        if (disposed) {
          r.value();
        } else {
          unsubs.push(r.value);
        }
      }
    }
  });
  return () => {
    disposed = true;
    while (unsubs.length > 0) {
      unsubs.pop()?.();
    }
  };
}
