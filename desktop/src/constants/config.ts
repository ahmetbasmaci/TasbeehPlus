export const APP_ROUTES = {
  SANCTUARY: '/',
  WIRD: '/wird',
  STATS: '/stats',
  VOICE: '/voice',
  SETTINGS: '/settings',
  OVERLAY: '/overlay',
} as const;

export const TAURI_EVENTS = {
  AUDIO_LEVEL: 'tasbeeh://audio-level',
  PIPELINE_STATUS: 'tasbeeh://pipeline-status',
  SPEECH_PROCESSED: 'tasbeeh://speech-processed',
  WIRD_CELEBRATION: 'tasbeeh://wird-celebration',
  REMINDER_TICK: 'tasbeeh://reminder-tick',
  OVERLAY_REMINDER: 'tasbeeh://overlay-reminder',
  OVERLAY_CELEBRATION: 'tasbeeh://overlay-celebration',
  ENROLL_PROGRESS: 'tasbeeh://enroll-progress',
  DHIKR_ENROLL_PROGRESS: 'tasbeeh://dhikr-enroll-progress',
} as const;

export const ENGINE_MODES = {
  TURBO_GPU: 'turbo',
  FINETUNED_BASE: 'base',
} as const;

export const UI_LIMITS = {
  MAX_LIVE_FEED_ITEMS: 40,
  VOICE_ENROLL_SECONDS: 8,
  DHIKR_PROTOTYPE_ENROLL_SECONDS: 9,
  OVERLAY_AUTO_DISMISS_MS: 10000,
  REMINDER_AUTO_DISMISS_MS: 10000,
} as const;

export const DEFAULT_APP_SETTINGS = {
  engineMode: 'base' as const,
  speakerVerificationEnabled: true,
  speakerThreshold: 0.42,
  vadThreshold: 0.35,
  vadMinSilenceMs: 220,
  fuzzyMatchThreshold: 0.72,
  remindersEnabled: true,
  reminderPriority: 1,
  celebrationsEnabled: true,
  minimizeToTray: true,
} as const;
