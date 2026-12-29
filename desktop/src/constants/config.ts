export const APP_ROUTES = {
  TODAY: '/',
  WIRD: '/wird',
  STATS: '/stats',
  VOICE: '/voice',
  SETTINGS: '/settings',
  OVERLAY: '/overlay',
  HUD: '/hud',
  DESIGN: '/design',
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
  UPDATE_READY: 'tasbeeh://update-ready',
  UPDATE_STATE: 'tasbeeh://update-state',
} as const;

export const ENGINE_MODES = { ACCURATE: 'pro_hybrid', FAST: 'fastconformer' } as const;

export const UI_LIMITS = {
  MAX_LIVE_FEED_ITEMS: 40,
  VOICE_ENROLL_SECONDS: 7,
  WHISPER_ENROLL_SECONDS: 7,
  TOAST_MS: 7000,
  DEFAULT_TARGET: 100,
  MIC_TEST_REPEATS: 10,
  OVERLAY_AUTO_DISMISS_MS: 10000,
  REMINDER_AUTO_DISMISS_MS: 10000,
  HUD_HIT_FLASH_MS: 3600,
  HUD_IGNORE_FLASH_MS: 2200,
  TODAY_VISIBLE_WIRDS: 4,
  /** Matches HUD_VISIBLE_WIRDS in lib.rs, which sizes the window. */
  HUD_VISIBLE_WIRDS: 3,
} as const;

export const DEFAULT_HUD_SETTINGS = {
  enabled: true,
  layout: 'detailed' as const,
  position: 'top-left' as const,
  opacity: 0.84,
  scale: 'sm' as const,
  accent: 'emerald' as const,
  clickThrough: false,
  collapsed: false,
  showTranscript: true,
  showWirds: true,
  toggleShortcut: 'Ctrl+Alt+0',
  lockShortcut: 'Ctrl+Alt+1',
  micShortcut: 'Ctrl+Alt+2',
  customX: null,
  customY: null,
};

export const DEFAULT_APP_SETTINGS = {
  microphoneDeviceName: null as string | null,
  engineMode: ENGINE_MODES.ACCURATE,
  speakerVerificationEnabled: true,
  speakerThreshold: 0.48,
  vadThreshold: 0.25,
  vadMinSilenceMs: 200,
  fuzzyMatchThreshold: 0.76,
  remindersEnabled: true,
  reminderPriority: 1,
  quietHoursEnabled: false,
  quietHoursStart: 22,
  quietHoursEnd: 7,
  celebrationsEnabled: true,
  soundsEnabled: true,
  denoiserEnabled: true,
  minimizeToTray: true,
  launchOnStartup: true,
  autoUpdate: true,
  onboarded: true,
  hud: DEFAULT_HUD_SETTINGS,
};
