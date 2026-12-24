export interface DhikrSummary {
  id: number;
  key: string;
  displayName: string;
  canonicalPhrase: string;
  aliases: string[];
  isCustom: boolean;
  isEnabled: boolean;
  hasVoicePrototype: boolean;
  prototypeSampleCount: number;
  todayCount: number;
  weekCount: number;
  monthCount: number;
  allTimeCount: number;
}

export interface WirdProgress {
  goalId: number;
  dhikrId: number;
  dhikrKey: string;
  dhikrName: string;
  canonicalPhrase: string;
  isCustom: boolean;
  hasVoicePrototype: boolean;
  prototypeSampleCount: number;
  todayCount: number;
  allTimeCount: number;
  dailyTarget: number;
  targetDays: number;
  daysElapsed: number;
  progressPercent: number;
  isCompletedToday: boolean;
  celebrationEnabled: boolean;
}

export interface DailyPoint {
  date: string;
  label: string;
  count: number;
}

export type StatsPeriod = 'today' | 'week' | 'month' | 'year' | 'custom';

export interface ChartBucket {
  key: string;
  label: string;
  count: number;
}

export interface DhikrPeriodStat {
  dhikrId: number;
  displayName: string;
  isCustom: boolean;
  periodCount: number;
  sharePercent: number;
  allTimeCount: number;
}

export interface StatsReport {
  period: StatsPeriod;
  startDate: string;
  endDate: string;
  totalCount: number;
  series: ChartBucket[];
  perDhikr: DhikrPeriodStat[];
}

export interface DashboardSnapshot {
  todayTotal: number;
  weekTotal: number;
  monthTotal: number;
  allTimeTotal: number;
  dhikrs: DhikrSummary[];
  wirds: WirdProgress[];
  dailyHistory: DailyPoint[];
  hasVoiceProfile: boolean;
}

export interface PipelineStatus {
  isListening: boolean;
  isPaused: boolean;
  modelsReady: boolean;
  hasVoiceProfile: boolean;
  activeEngine: string;
  executionProvider: string;
  lastLatencyMs: number;
  statusMessage: string;
}

export interface DhikrHit {
  dhikrId: number;
  displayName: string;
  count: number;
  confidence: number;
  matchedText: string;
}

export interface RecognitionEvent {
  clipId: number | null;
  timestamp: string;
  transcript: string;
  speakerSimilarity: number;
  speakerAccepted: boolean;
  latencyMs: number;
  isPartial: boolean;
  classifierConfidence: number | null;
  decisionSource: string;
  hits: DhikrHit[];
}

export interface FeedbackReportResult {
  savedWavPath: string;
  totalFeedbackClips: number;
  snapshot: DashboardSnapshot;
}

export interface AudioDeviceInfo {
  index: number;
  name: string;
  isDefault: boolean;
}

export type HudLayout = 'detailed' | 'compact' | 'minimal';
export type HudPosition = 'top-left' | 'top-right' | 'bottom-left' | 'bottom-right' | 'custom';
export type HudScale = 'sm' | 'md' | 'lg';
export type HudAccent = 'emerald' | 'gold' | 'obsidian';

export interface HudSettings {
  enabled: boolean;
  layout: HudLayout;
  position: HudPosition;
  opacity: number;
  scale: HudScale;
  accent: HudAccent;
  clickThrough: boolean;
  collapsed: boolean;
  showTranscript: boolean;
  showWirds: boolean;
  toggleShortcut: string;
  customX: number | null;
  customY: number | null;
}

export interface AppSettings {
  microphoneDeviceIndex: number;
  engineMode: string;
  speakerVerificationEnabled: boolean;
  speakerThreshold: number;
  vadThreshold: number;
  vadMinSilenceMs: number;
  fuzzyMatchThreshold: number;
  remindersEnabled: boolean;
  reminderPriority: number;
  celebrationsEnabled: boolean;
  denoiserEnabled: boolean;
  minimizeToTray: boolean;
  hud: HudSettings;
}

export interface CelebrationPayload {
  dhikrName: string;
  dailyTarget: number;
  allWirdsCompleted?: boolean;
}

export interface ReminderPayload {
  dhikrName: string;
  phrase: string;
  subtitle: string;
  todayCount: number | null;
  dailyTarget: number | null;
  remaining: number | null;
  allWirdsDone: boolean;
}
