export interface DhikrVirtue {
  summary: string;
  hadith: string;
  source: string;
}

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
  virtue: DhikrVirtue | null;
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
  isDurationFinished?: boolean;
  progressPercent: number;
  isCompletedToday: boolean;
  celebrationEnabled: boolean;
  virtue: DhikrVirtue | null;
}

export interface QueueStepTemplate {
  dhikrKey: string;
  phrase: string;
  target: number;
  source: string;
}

export interface QueueTemplate {
  id: string;
  title: string;
  description: string;
  steps: QueueStepTemplate[];
  isCustom: boolean;
}

export interface QueueStepState {
  dhikrId: number;
  dhikrKey: string;
  phrase: string;
  count: number;
  target: number;
  source: string;
  done: boolean;
}

export interface ActiveQueueSession {
  queueId: string;
  title: string;
  currentStep: number;
  steps: QueueStepState[];
  completed: boolean;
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
  series: number[];
  completedDays: number;
  goalDays: number;
  allTimeCount: number;
}

export interface StatsReport {
  period: StatsPeriod;
  startDate: string;
  endDate: string;
  totalCount: number;
  series: ChartBucket[];
  perDhikr: DhikrPeriodStat[];
  previousTotal: number | null;
  days: ChartBucket[];
  byHour: number[];
}

export interface PeriodLeader {
  period: 'today' | 'week' | 'month' | 'year' | 'all';
  displayName: string | null;
  count: number;
  sharePercent: number;
}

export interface DhikrHabit {
  dhikrId: number;
  displayName: string;
  byHour: number[];
  completedDays: number;
  goalDays: number;
}

export interface HourHabit {
  activeDays: number;
  days: number;
}

export interface HabitsReport {
  leaders: PeriodLeader[];
  dhikrs: DhikrHabit[];
  hours: HourHabit[];
}

export interface DashboardSnapshot {
  todayTotal: number;
  weekTotal: number;
  monthTotal: number;
  allTimeTotal: number;
  dhikrs: DhikrSummary[];
  wirds: WirdProgress[];
  dailyHistory: DailyPoint[];
  streakDays: number;
  graceDaysUsedThisWeek?: number;
  suggestedPhrases: string[];
  hasVoiceProfile: boolean;
  activeQueue?: ActiveQueueSession | null;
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
  accurateAvailable: boolean;
  isReconnecting?: boolean;
  snoozeUntilEpochMs?: number | null;
  meetingQuietReason?: string | null;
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
  untrackedDhikr: string | null;
  hits: DhikrHit[];
}

export interface FeedbackReportResult {
  savedWavPath: string;
  totalFeedbackClips: number;
  snapshot: DashboardSnapshot;
}

export interface FeedbackStorageInfo {
  clipCount: number;
  totalBytes: number;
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
export type ThemeChoice = 'dark' | 'light' | 'system';
export type PaletteChoice = 'warm' | 'emerald' | 'slate';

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
  lockShortcut: string;
  micShortcut: string;
  countShortcut: string;
  monitorName: string | null;
  customX: number | null;
  customY: number | null;
}

export interface AppSettings {
  microphoneDeviceIndex: number;
  microphoneDeviceName: string | null;
  engineMode: string;
  speakerVerificationEnabled: boolean;
  speakerThreshold: number;
  vadThreshold: number;
  vadMinSilenceMs: number;
  fuzzyMatchThreshold: number;
  remindersEnabled: boolean;
  reminderPriority: number;
  quietHoursEnabled: boolean;
  quietHoursStart: number;
  quietHoursEnd: number;
  celebrationsEnabled: boolean;
  soundsEnabled: boolean;
  denoiserEnabled: boolean;
  minimizeToTray: boolean;
  launchOnStartup: boolean;
  autoUpdate: boolean;
  onboarded: boolean;
  theme: ThemeChoice;
  palette: PaletteChoice;
  meetingModeEnabled: boolean;
  streakGraceEnabled: boolean;
  hud: HudSettings;
}

export type UpdateStatus = 'idle' | 'checking' | 'downloading' | 'ready' | 'up_to_date' | 'error';

export interface UpdateState {
  currentVersion: string;
  status: UpdateStatus;
  availableVersion: string | null;
  readyVersion: string | null;
  progressPercent: number | null;
  errorMessage: string | null;
  managedByStore?: boolean;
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

export type OverlayItem =
  | { kind: 'reminder'; id: number; data: ReminderPayload }
  | { kind: 'celebration'; id: number; data: CelebrationPayload };

export interface UndoResult {
  dhikrName: string | null;
  count: number;
  snapshot: DashboardSnapshot;
}
