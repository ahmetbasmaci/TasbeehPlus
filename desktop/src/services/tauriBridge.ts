import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppSettings,
  AudioDeviceInfo,
  DashboardSnapshot,
  HabitsReport,
  HudSettings,
  PipelineStatus,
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
  listMicrophones: () => invoke<AudioDeviceInfo[]>('list_microphones'),
  startListening: () => invoke<PipelineStatus>('start_listening'),
  pauseListening: () => invoke<PipelineStatus>('pause_listening'),
  resumeListening: () => invoke<PipelineStatus>('resume_listening'),
  stopListening: () => invoke<PipelineStatus>('stop_listening'),
  incrementDhikrManual: (dhikrId: number) =>
    invoke<DashboardSnapshot>('increment_dhikr_manual', { dhikrId }),
  createWirdGoal: (phrase: string, dailyTarget: number, targetDays: number, celebrationEnabled: boolean) =>
    invoke<DashboardSnapshot>('create_wird_goal', {
      phrase,
      dailyTarget,
      targetDays,
      celebrationEnabled,
    }),
  deleteWirdGoal: (goalId: number) =>
    invoke<DashboardSnapshot>('delete_wird_goal', { goalId }),
  enrollVoiceProfile: (durationSecs: number, mode: 'normal' | 'whisper' = 'normal') =>
    invoke<PipelineStatus>('enroll_voice_profile', { durationSecs, mode }),
  clearVoiceProfile: () => invoke<PipelineStatus>('clear_voice_profile'),
  getNextReminder: () => invoke<import('../types/models').ReminderPayload | null>('get_next_reminder'),
  getStatsReport: (period: string, startDate?: string | null, endDate?: string | null) =>
    invoke<import('../types/models').StatsReport>('get_stats_report', {
      period,
      startDate: startDate ?? null,
      endDate: endDate ?? null,
    }),
  previewReminderOverlay: () => invoke<void>('preview_reminder_overlay'),
  previewCelebrationOverlay: () => invoke<void>('preview_celebration_overlay'),
  hideOverlay: () => invoke<void>('hide_overlay'),
  reportFalsePositive: (clipId: number) =>
    invoke<import('../types/models').FeedbackReportResult>('report_false_positive', { clipId }),
  reportMissedDhikr: (clipId: number, dhikrId: number) =>
    invoke<import('../types/models').FeedbackReportResult>('report_missed_dhikr', {
      clipId,
      dhikrId,
    }),
  restoreWirdGoal: (goalId: number) => invoke<DashboardSnapshot>('restore_wird_goal', { goalId }),
  undoLastCount: (dhikrId: number | null = null) => invoke<UndoResult>('undo_last_count', { dhikrId }),
  getHabitsReport: () => invoke<HabitsReport>('get_habits_report'),
  getUpdateState: () => invoke<UpdateState>('get_update_state'),
  checkForUpdates: () => invoke<UpdateState>('check_for_updates'),
  installUpdate: () => invoke<void>('install_update'),
  exportBackup: () => invoke<string | null>('export_backup'),
  importBackup: () => invoke<DashboardSnapshot | null>('import_backup'),
  restoreDefaultWirds: () => invoke<DashboardSnapshot>('restore_default_wirds'),
  openLogsFolder: () => invoke<void>('open_logs_folder'),
  openIssuePage: () => invoke<void>('open_issue_page'),
  showMainWindow: () => invoke<void>('show_main_window'),
  onEvent: <T>(eventName: string, handler: (payload: T) => void): Promise<UnlistenFn> =>
    listen<T>(eventName, (e) => handler(e.payload)),
};
