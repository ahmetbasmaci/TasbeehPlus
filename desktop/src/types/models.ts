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

export interface AppSettings {
  microphoneDeviceIndex: number;
  engineMode: 'turbo' | 'base';
  speakerVerificationEnabled: boolean;
  speakerThreshold: number;
  vadThreshold: number;
  vadMinSilenceMs: number;
  fuzzyMatchThreshold: number;
  remindersEnabled: boolean;
  reminderPriority: number;
  celebrationsEnabled: boolean;
  minimizeToTray: boolean;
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
