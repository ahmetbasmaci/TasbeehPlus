import { useEffect, useState } from 'react';
import { Download, FolderOpen, Headphones, Keyboard, MessageSquare, Mic, RefreshCw, RotateCcw, Trash2, Upload } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import { LiveLevel } from '../components/ListenControl';
import { MicTest } from '../components/MicTest';
import {
  Badge,
  Button,
  Card,
  Dialog,
  Disclosure,
  Notice,
  PageHeader,
  Segmented,
  SelectField,
  SettingRow,
  Skeleton,
  Slider,
  Switch,
} from '../components/ui';
import { APP_ROUTES, DEFAULT_APP_SETTINGS, DEFAULT_HUD_SETTINGS, ENGINE_MODES, UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { shortcutFromEvent } from '../services/shortcut';
import { tauriBridge } from '../services/tauriBridge';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type { AppSettings, HudAccent, HudLayout, HudPosition, HudScale, HudSettings, PaletteChoice, ThemeChoice } from '../types/models';

const text = APP_STRINGS.settings;
const HOURS = Array.from({ length: 24 }, (_, h) => h);

type SettingsTab = 'all' | 'listening' | 'hud' | 'appearance' | 'data';
const TABS: { value: SettingsTab; label: string }[] = [
  { value: 'all', label: text.tabAll },
  { value: 'listening', label: text.tabListening },
  { value: 'hud', label: text.tabHud },
  { value: 'appearance', label: text.tabAppearance },
  { value: 'data', label: text.tabData },
];

const MODES = [
  { value: ENGINE_MODES.FAST as string, label: text.modeFast },
  { value: ENGINE_MODES.ACCURATE as string, label: text.modeAccurate },
];
const THEMES: { value: ThemeChoice; label: string }[] = [
  { value: 'dark', label: text.themeDark },
  { value: 'light', label: text.themeLight },
  { value: 'system', label: text.themeSystem },
];
const PALETTES: { value: PaletteChoice; label: string }[] = [
  { value: 'slate', label: text.paletteSlate },
  { value: 'warm', label: text.paletteWarm },
  { value: 'emerald', label: text.paletteEmerald },
];
const LAYOUTS: { value: HudLayout; label: string }[] = [
  { value: 'detailed', label: text.layoutDetailed },
  { value: 'compact', label: text.layoutCompact },
  { value: 'minimal', label: text.layoutMinimal },
];
const POSITIONS: { value: HudPosition; label: string }[] = [
  { value: 'top-right', label: text.topRight },
  { value: 'top-left', label: text.topLeft },
  { value: 'bottom-right', label: text.bottomRight },
  { value: 'bottom-left', label: text.bottomLeft },
];
const SCALES: { value: HudScale; label: string }[] = [
  { value: 'sm', label: text.scaleSm },
  { value: 'md', label: text.scaleMd },
  { value: 'lg', label: text.scaleLg },
];
const TINTS: { value: HudAccent; label: string }[] = [
  { value: 'emerald', label: text.tintEmerald },
  { value: 'gold', label: text.tintGold },
  { value: 'obsidian', label: text.tintObsidian },
];
const REMINDER_PACES = [
  { value: 2, label: text.reminderFast },
  { value: 1, label: text.reminderMedium },
  { value: 0, label: text.reminderSlow },
];

const percent = (v: number) => `${Math.round(v * 100)}%`;
const fail = (err: unknown) => useTasbeehStore.setState({ errorMessage: String(err) });
const isBluetoothMic = (name: string | null) =>
  Boolean(name && /bluetooth|hands-free|headset|airpods|buds|hfp/i.test(name));

function HourSelect({ label, value, onChange }: { label: string; value: number; onChange: (hour: number) => void }) {
  return (
    <SelectField label={label} className="w-28" value={value} onChange={(e) => onChange(Number(e.target.value))}>
      {HOURS.map((h) => (
        <option key={h} value={h}>
          {String(h).padStart(2, '0')}:00
        </option>
      ))}
    </SelectField>
  );
}

type ShortcutKey = 'toggleShortcut' | 'lockShortcut' | 'micShortcut' | 'countShortcut';

function ShortcutRow({
  name,
  hud,
  patch,
  allowClear = false,
}: {
  name: ShortcutKey;
  hud: HudSettings;
  patch: (next: Partial<HudSettings>) => void;
  allowClear?: boolean;
}) {
  const [recording, setRecording] = useState(false);
  const { title, hint } = text.shortcuts[name];
  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') {
        setRecording(false);
        return;
      }
      const next = shortcutFromEvent(e);
      if (!next) return;
      setRecording(false);
      patch({ [name]: next });
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [recording, patch, name]);

  return (
    <SettingRow title={title} hint={recording ? text.shortcutRecord : hint}>
      <span dir="ltr">
        <Badge icon={Keyboard}>{hud[name] || text.shortcutUnset}</Badge>
      </span>
      <div className="flex items-center gap-2">
        {allowClear && hud[name] && (
          <Button size="sm" variant="quiet" onClick={() => patch({ [name]: '' })}>
            {text.shortcutClear}
          </Button>
        )}
        <Button size="sm" aria-pressed={recording} aria-label={`${text.shortcutChange}: ${title}`} onClick={() => setRecording(!recording)}>
          {recording ? APP_STRINGS.actions.close : text.shortcutChange}
        </Button>
      </div>
    </SettingRow>
  );
}

function CounterCard({ hud, patch }: { hud: HudSettings; patch: (next: Partial<HudSettings>) => void }) {
  const positions =
    hud.position === 'custom' ? [...POSITIONS, { value: 'custom' as const, label: text.positionCustom }] : POSITIONS;
  return (
    <Card title={text.counterTitle} hint={text.counterHint}>
      <SettingRow title={text.counterOn}>
        <Switch label={text.counterOn} checked={hud.enabled} onChange={(enabled) => patch({ enabled })} />
      </SettingRow>
      {hud.enabled && (
        <>
          <SettingRow title={text.layout}>
            <Segmented
              label={text.layout}
              value={hud.layout}
              options={LAYOUTS}
              onChange={(layout) => patch({ layout, collapsed: false })}
            />
          </SettingRow>
          <SettingRow title={text.position}>
            <SelectField
              label={text.position}
              hideLabel
              className="w-48"
              value={hud.position}
              onChange={(e) => patch({ position: e.target.value as HudPosition, monitorName: null })}
            >
              {positions.map((p) => (
                <option key={p.value} value={p.value}>
                  {p.label}
                </option>
              ))}
            </SelectField>
          </SettingRow>
          <SettingRow title={text.scale}>
            <Segmented label={text.scale} value={hud.scale} options={SCALES} onChange={(scale) => patch({ scale })} />
          </SettingRow>
          <SettingRow title={text.tint}>
            <Segmented label={text.tint} value={hud.accent} options={TINTS} onChange={(accent) => patch({ accent })} />
          </SettingRow>
          <SettingRow title={text.opacity} hint={text.opacityHint}>
            <Slider
              label={text.opacity}
              value={Math.max(hud.opacity, UI_LIMITS.HUD_SAFE_MIN_OPACITY)}
              min={UI_LIMITS.HUD_SAFE_MIN_OPACITY}
              max={1}
              step={0.04}
              format={percent}
              onChange={(opacity) => patch({ opacity })}
            />
          </SettingRow>
          <SettingRow title={text.showWirds}>
            <Switch label={text.showWirds} checked={hud.showWirds} onChange={(showWirds) => patch({ showWirds })} />
          </SettingRow>
          <SettingRow title={text.showHeard}>
            <Switch label={text.showHeard} checked={hud.showTranscript} onChange={(showTranscript) => patch({ showTranscript })} />
          </SettingRow>
          <SettingRow title={text.clickThrough} hint={text.clickThroughHint}>
            <Switch label={text.clickThrough} checked={hud.clickThrough} onChange={(clickThrough) => patch({ clickThrough })} />
          </SettingRow>
        </>
      )}
    </Card>
  );
}

function AdvancedCard({ settings, patch }: { settings: AppSettings; patch: (next: Partial<AppSettings>) => void }) {
  const status = useTasbeehStore((s) => s.status);
  const showNotice = useTasbeehStore((s) => s.showNotice);
  return (
    <Disclosure title={text.advancedTitle} hint={text.advancedHint}>
      <SettingRow title={text.match} hint={text.matchHint}>
        <Slider
          label={text.match}
          value={settings.fuzzyMatchThreshold}
          min={0.6}
          max={0.95}
          step={0.01}
          format={percent}
          onChange={(fuzzyMatchThreshold) => patch({ fuzzyMatchThreshold })}
        />
      </SettingRow>
      <SettingRow title={text.speaker} hint={text.speakerHint}>
        <Slider
          label={text.speaker}
          value={settings.speakerThreshold}
          min={0.25}
          max={0.8}
          step={0.01}
          format={percent}
          onChange={(speakerThreshold) => patch({ speakerThreshold })}
        />
      </SettingRow>
      <SettingRow title={text.vad} hint={text.vadHint}>
        <Slider
          label={text.vad}
          value={settings.vadThreshold}
          min={0.15}
          max={0.8}
          step={0.01}
          format={percent}
          onChange={(vadThreshold) => patch({ vadThreshold })}
        />
      </SettingRow>
      <SettingRow title={text.silence}>
        <Slider
          label={text.silence}
          value={settings.vadMinSilenceMs}
          min={120}
          max={800}
          step={20}
          format={(v) => text.secondsUnit((v / 1000).toFixed(2))}
          onChange={(vadMinSilenceMs) => patch({ vadMinSilenceMs })}
        />
      </SettingRow>
      <SettingRow title={text.denoise} hint={text.denoiseHint}>
        <Switch label={text.denoise} checked={settings.denoiserEnabled} onChange={(denoiserEnabled) => patch({ denoiserEnabled })} />
      </SettingRow>
      <SettingRow title={text.engineInfo}>
        <span dir="ltr" className="text-body text-ink-2 tabular-nums">
          {status.activeEngine} · {status.executionProvider.toUpperCase()} · {status.lastLatencyMs} ms
        </span>
      </SettingRow>
      <SettingRow title={text.reset}>
        <Button
          icon={RotateCcw}
          onClick={() => {
            const { microphoneDeviceIndex, microphoneDeviceName, hud } = settings;
            patch({
              ...DEFAULT_APP_SETTINGS,
              microphoneDeviceIndex,
              microphoneDeviceName,
              onboarded: true,
              hud: {
                ...DEFAULT_HUD_SETTINGS,
                toggleShortcut: hud.toggleShortcut,
                lockShortcut: hud.lockShortcut,
                micShortcut: hud.micShortcut,
                countShortcut: hud.countShortcut,
              },
            });
            showNotice(text.resetDone);
          }}
        >
          {text.reset}
        </Button>
      </SettingRow>
    </Disclosure>
  );
}

export function SettingsPage() {
  const navigate = useNavigate();
  const settings = useTasbeehStore((s) => s.settings);
  const microphones = useTasbeehStore((s) => s.microphones);
  const hasVoice = useTasbeehStore((s) => s.status.hasVoiceProfile);
  const feedbackInfo = useTasbeehStore((s) => s.feedbackInfo);
  const update = useTasbeehStore((s) => s.update);
  const version = update?.currentVersion;
  const accurateAvailable = useTasbeehStore((s) => s.status.accurateAvailable);
  const {
    saveSettings,
    updateHudSettings,
    refreshMicrophones,
    refreshFeedbackInfo,
    clearFeedbackClips,
    checkForUpdates,
    exportBackup,
    importBackup,
    exportSyncBundle,
    importSyncBundle,
  } = useTasbeehStore.getState();
  const [tab, setTab] = useState<SettingsTab>('all');
  const [testing, setTesting] = useState(false);
  const [confirmingRestore, setConfirmingRestore] = useState(false);
  const isBusyUpdating = update?.status === 'checking' || update?.status === 'downloading';

  useEffect(() => {
    void refreshMicrophones();
    void refreshFeedbackInfo();
    const devices = navigator.mediaDevices;
    if (!devices?.addEventListener) return;
    const onChange = () => void refreshMicrophones();
    devices.addEventListener('devicechange', onChange);
    return () => devices.removeEventListener('devicechange', onChange);
  }, [refreshMicrophones, refreshFeedbackInfo]);

  if (!settings) return <Skeleton rows={5} />;

  // Always read latest settings from store to avoid stale-closure overwrites when toggling quickly.
  const patch = (next: Partial<AppSettings>) => {
    const latest = useTasbeehStore.getState().settings;
    if (!latest) return;
    void saveSettings({ ...latest, ...next }).catch(fail);
  };
  const patchHud = (next: Partial<HudSettings>) => {
    const latest = useTasbeehStore.getState().settings;
    if (!latest) return;
    void updateHudSettings({ ...latest.hud, ...next }).catch(fail);
  };

  const activeMicName =
    settings.microphoneDeviceName ?? microphones.find((m) => m.isDefault)?.name ?? null;
  const showSection = (s: Exclude<SettingsTab, 'all'>) => tab === 'all' || tab === s;

  return (
    <>
      <PageHeader title={text.title} hint={text.hint} />
      <Segmented label={text.title} value={tab} options={TABS} onChange={setTab} />

      {showSection('listening') && (
        <Card title={text.listeningTitle}>
          <SettingRow title={text.microphone} hint={text.testHint}>
            <div className="flex flex-wrap items-center gap-3">
              <LiveLevel />
              <SelectField
                label={text.microphone}
                hideLabel
                className="w-64"
                value={settings.microphoneDeviceName ?? ''}
                onChange={(e) => patch({ microphoneDeviceName: e.target.value || null })}
              >
                <option value="">{text.microphoneSystemDefault}</option>
                {microphones.map((m) => (
                  <option key={`${m.name}-${m.index}`} value={m.name}>
                    {m.name} {m.isDefault && text.microphoneDefault}
                  </option>
                ))}
              </SelectField>
              <Button icon={Mic} onClick={() => setTesting(true)}>
                {text.test}
              </Button>
            </div>
          </SettingRow>
          {isBluetoothMic(activeMicName) && (
            <div className="pb-2">
              <Notice
                title={text.microphone}
                hint={text.bluetoothTip}
                action={<Headphones className="size-4 text-ink-2" aria-hidden />}
              />
            </div>
          )}
          {accurateAvailable && (
            <SettingRow title={text.mode} hint={text.modeHint}>
              <Segmented label={text.mode} value={settings.engineMode} options={MODES} onChange={(engineMode) => patch({ engineMode })} />
            </SettingRow>
          )}
          <SettingRow title={text.ownVoice} hint={hasVoice ? undefined : text.ownVoiceHint}>
            {!hasVoice && (
              <Button size="sm" onClick={() => navigate(APP_ROUTES.VOICE)}>
                {text.ownVoiceSetup}
              </Button>
            )}
            <Switch
              label={text.ownVoice}
              disabled={!hasVoice}
              checked={hasVoice && settings.speakerVerificationEnabled}
              onChange={(speakerVerificationEnabled) => patch({ speakerVerificationEnabled })}
            />
          </SettingRow>
        </Card>
      )}

      {showSection('hud') && (
        <>
          <CounterCard hud={settings.hud} patch={patchHud} />
          <Card title={text.shortcutsTitle} hint={text.shortcutsHint}>
            <ShortcutRow name="toggleShortcut" hud={settings.hud} patch={patchHud} />
            <ShortcutRow name="lockShortcut" hud={settings.hud} patch={patchHud} />
            <ShortcutRow name="micShortcut" hud={settings.hud} patch={patchHud} />
            <ShortcutRow name="countShortcut" hud={settings.hud} patch={patchHud} allowClear />
          </Card>
        </>
      )}

      {showSection('appearance') && (
        <>
          <Card title={text.appTitle}>
            <SettingRow title={text.theme}>
              <Segmented label={text.theme} value={settings.theme} options={THEMES} onChange={(theme) => patch({ theme })} />
            </SettingRow>
            <SettingRow title={text.palette}>
              <Segmented label={text.palette} value={settings.palette} options={PALETTES} onChange={(palette) => patch({ palette })} />
            </SettingRow>
            <SettingRow title={text.tray} hint={text.trayHint}>
              <Switch label={text.tray} checked={settings.minimizeToTray} onChange={(minimizeToTray) => patch({ minimizeToTray })} />
            </SettingRow>
            <SettingRow title={text.startup} hint={text.startupHint}>
              <Switch label={text.startup} checked={settings.launchOnStartup} onChange={(launchOnStartup) => patch({ launchOnStartup })} />
            </SettingRow>
            <SettingRow title={text.sounds} hint={text.soundsHint}>
              <Switch label={text.sounds} checked={settings.soundsEnabled} onChange={(soundsEnabled) => patch({ soundsEnabled })} />
            </SettingRow>
            {update?.managedByStore ? (
              <SettingRow title={APP_STRINGS.update.auto} hint={APP_STRINGS.update.storeManagedHint}>
                {version && <Badge>{APP_STRINGS.update.version(version)}</Badge>}
                <Badge tone="done">{APP_STRINGS.update.storeManagedBadge}</Badge>
              </SettingRow>
            ) : (
              <SettingRow title={APP_STRINGS.update.auto} hint={APP_STRINGS.update.autoHint}>
                {version && <Badge>{APP_STRINGS.update.version(version)}</Badge>}
                {update?.status === 'checking' && <Badge>{APP_STRINGS.update.checking}</Badge>}
                {update?.status === 'downloading' && (
                  <Badge tone="accent">
                    {APP_STRINGS.update.downloading(update.availableVersion ?? '', update.progressPercent)}
                  </Badge>
                )}
                {update?.status === 'up_to_date' && <Badge tone="done">{APP_STRINGS.update.upToDate}</Badge>}
                {update?.status === 'error' && (
                  <Badge tone="danger">{update.errorMessage ?? APP_STRINGS.update.failed}</Badge>
                )}
                <Button size="sm" variant="quiet" icon={RefreshCw} disabled={isBusyUpdating} onClick={() => void checkForUpdates()}>
                  {APP_STRINGS.update.checkNow}
                </Button>
                <Switch label={APP_STRINGS.update.auto} checked={settings.autoUpdate} onChange={(autoUpdate) => patch({ autoUpdate })} />
              </SettingRow>
            )}
            <SettingRow title={text.welcome}>
              <Button size="sm" onClick={() => patch({ onboarded: false })}>
                {text.welcomeShow}
              </Button>
            </SettingRow>
          </Card>

          <Card title={text.remindersTitle}>
            <SettingRow title={text.meetingMode} hint={text.meetingModeHint}>
              <Switch
                label={text.meetingMode}
                checked={settings.meetingModeEnabled}
                onChange={(meetingModeEnabled) => patch({ meetingModeEnabled })}
              />
            </SettingRow>
            <SettingRow title={text.streakGrace} hint={text.streakGraceHint}>
              <Switch
                label={text.streakGrace}
                checked={settings.streakGraceEnabled}
                onChange={(streakGraceEnabled) => patch({ streakGraceEnabled })}
              />
            </SettingRow>
            <SettingRow title={text.reminders}>
              <Button size="sm" variant="quiet" onClick={() => void tauriBridge.previewReminderOverlay().catch(fail)}>
                {APP_STRINGS.actions.preview}
              </Button>
              <Switch label={text.reminders} checked={settings.remindersEnabled} onChange={(remindersEnabled) => patch({ remindersEnabled })} />
            </SettingRow>
            {settings.remindersEnabled && (
              <>
                <SettingRow title={text.reminderEvery}>
                  <Segmented
                    label={text.reminderEvery}
                    value={settings.reminderPriority}
                    options={REMINDER_PACES}
                    onChange={(reminderPriority) => patch({ reminderPriority })}
                  />
                </SettingRow>
                <SettingRow title={text.quiet}>
                  {settings.quietHoursEnabled && (
                    <>
                      <HourSelect label={text.quietFrom} value={settings.quietHoursStart} onChange={(quietHoursStart) => patch({ quietHoursStart })} />
                      <HourSelect label={text.quietTo} value={settings.quietHoursEnd} onChange={(quietHoursEnd) => patch({ quietHoursEnd })} />
                    </>
                  )}
                  <Switch label={text.quiet} checked={settings.quietHoursEnabled} onChange={(quietHoursEnabled) => patch({ quietHoursEnabled })} />
                </SettingRow>
              </>
            )}
            <SettingRow title={text.celebrations}>
              <Button size="sm" variant="quiet" onClick={() => void tauriBridge.previewCelebrationOverlay().catch(fail)}>
                {APP_STRINGS.actions.preview}
              </Button>
              <Switch
                label={text.celebrations}
                checked={settings.celebrationsEnabled}
                onChange={(celebrationsEnabled) => patch({ celebrationsEnabled })}
              />
            </SettingRow>
          </Card>
        </>
      )}

      {showSection('data') && (
        <>
          <Card title={text.dataTitle}>
            <SettingRow title={text.backupTitle} hint={text.backupHint}>
              <Button size="sm" icon={Download} onClick={() => void exportBackup()}>
                {text.backupExport}
              </Button>
              <Button size="sm" icon={Upload} onClick={() => setConfirmingRestore(true)}>
                {text.backupImport}
              </Button>
            </SettingRow>
            <SettingRow title={text.syncTitle} hint={text.syncHint}>
              <Button size="sm" icon={Download} onClick={() => void exportSyncBundle()}>
                {text.syncExport}
              </Button>
              <Button size="sm" icon={Upload} onClick={() => void importSyncBundle()}>
                {text.syncImport}
              </Button>
            </SettingRow>
            <SettingRow
              title={text.feedbackTitle}
              hint={text.feedbackInfo(
                feedbackInfo?.clipCount ?? 0,
                Math.round((feedbackInfo?.totalBytes ?? 0) / 1024),
              )}
            >
              <Button
                size="sm"
                variant="danger"
                icon={Trash2}
                disabled={!feedbackInfo || feedbackInfo.clipCount === 0}
                onClick={() => void clearFeedbackClips()}
              >
                {text.feedbackClear}
              </Button>
            </SettingRow>
            <SettingRow title={text.supportTitle} hint={text.supportHint}>
              <Button size="sm" variant="quiet" icon={FolderOpen} onClick={() => void tauriBridge.openLogsFolder().catch(fail)}>
                {text.openLogs}
              </Button>
              <Button size="sm" variant="quiet" icon={MessageSquare} onClick={() => void tauriBridge.openIssuePage().catch(fail)}>
                {text.reportIssue}
              </Button>
            </SettingRow>
          </Card>
          <AdvancedCard settings={settings} patch={patch} />
        </>
      )}

      {testing && <MicTest onClose={() => setTesting(false)} />}
      {confirmingRestore && (
        <Dialog title={text.backupImport} onClose={() => setConfirmingRestore(false)}>
          <p className="mb-5 text-body text-ink-2">{text.backupImportQuestion}</p>
          <Button
            variant="primary"
            icon={Upload}
            onClick={() => {
              setConfirmingRestore(false);
              void importBackup();
            }}
          >
            {text.backupImportConfirm}
          </Button>
        </Dialog>
      )}
    </>
  );
}
