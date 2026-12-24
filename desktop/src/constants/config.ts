export const APP_ROUTES = {
  SANCTUARY: '/',
  WIRD: '/wird',
  STATS: '/stats',
  VOICE: '/voice',
  SETTINGS: '/settings',
  OVERLAY: '/overlay',
  HUD: '/hud',
} as const;

export const TAURI_EVENTS = {
  AUDIO_LEVEL: 'tasbeeh://audio-level',
  PIPELINE_STATUS: 'tasbeeh://pipeline-status',
  SPEECH_PROCESSED: 'tasbeeh://speech-processed',
  WIRD_CELEBRATION: 'tasbeeh://wird-celebration',
  REMINDER_TICK: 'tasbeeh://reminder-tick',
  OVERLAY_REMINDER: 'tasbeeh://overlay-reminder',
  OVERLAY_CELEBRATION: 'tasbeeh://overlay-celebration',
  HUD_CONFIG: 'tasbeeh://hud-config',
  SNAPSHOT_UPDATED: 'tasbeeh://snapshot-updated',
  SETTINGS_UPDATED: 'tasbeeh://settings-updated',
  ENROLL_PROGRESS: 'tasbeeh://enroll-progress',
  DHIKR_ENROLL_PROGRESS: 'tasbeeh://dhikr-enroll-progress',
} as const;

export const ENGINE_MODES = {
  PRO_HYBRID: 'pro_hybrid',
  FASTCONFORMER_UNIVERSAL: 'fastconformer',
  WHISPER_TURBO_PRO: 'whisper_turbo',
  LEGACY_WHISPER: 'whisper',
} as const;

export const UI_LIMITS = {
  MAX_LIVE_FEED_ITEMS: 40,
  VOICE_ENROLL_SECONDS: 7,
  WHISPER_ENROLL_SECONDS: 7,
  DHIKR_PROTOTYPE_ENROLL_SECONDS: 9,
  OVERLAY_AUTO_DISMISS_MS: 10000,
  REMINDER_AUTO_DISMISS_MS: 10000,
  HUD_HIT_FLASH_MS: 3600,
  HUD_IGNORE_FLASH_MS: 2200,
  HUD_MAX_WIRDS: 5,
} as const;

export const DEFAULT_HUD_SETTINGS = {
  enabled: true,
  layout: 'detailed' as const,
  position: 'top-left' as const,
  opacity: 0.84,
  scale: 'md' as const,
  accent: 'emerald' as const,
  clickThrough: false,
  collapsed: false,
  showTranscript: true,
  showWirds: true,
  toggleShortcut: 'Ctrl+Shift+0',
  customX: null,
  customY: null,
};

export const DEFAULT_APP_SETTINGS = {
  engineMode: 'pro_hybrid' as const,
  speakerVerificationEnabled: true,
  speakerThreshold: 0.48,
  vadThreshold: 0.38,
  vadMinSilenceMs: 200,
  fuzzyMatchThreshold: 0.76,
  remindersEnabled: true,
  reminderPriority: 1,
  celebrationsEnabled: true,
  denoiserEnabled: true,
  minimizeToTray: true,
  hud: DEFAULT_HUD_SETTINGS,
};
