import { BarChart3, BookOpenCheck, Download, Fingerprint, PictureInPicture2, Settings, Sun } from 'lucide-react';
import { NavLink, Outlet } from 'react-router-dom';
import { APP_ROUTES, UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';
import { ListenControl } from './ListenControl';
import { Alert, Button, cx, Notice, ProgressBar, Toast } from './ui';
import { Welcome } from './Welcome';
import { CelebrationCard, ReminderCard } from './WirdCards';

const NAV_ITEMS = [
  { to: APP_ROUTES.TODAY, label: APP_STRINGS.nav.today, icon: Sun },
  { to: APP_ROUTES.WIRD, label: APP_STRINGS.nav.wird, icon: BookOpenCheck },
  { to: APP_ROUTES.STATS, label: APP_STRINGS.nav.stats, icon: BarChart3 },
  { to: APP_ROUTES.VOICE, label: APP_STRINGS.nav.voice, icon: Fingerprint },
  { to: APP_ROUTES.SETTINGS, label: APP_STRINGS.nav.settings, icon: Settings },
] as const;

const updateText = APP_STRINGS.update;

function UpdateNotice() {
  const update = useTasbeehStore((s) => s.update);
  const updating = useTasbeehStore((s) => s.isUpdating);
  const install = useTasbeehStore((s) => s.installUpdate);
  if (!update) return null;
  if (update.readyVersion) {
    return (
      <Notice
        title={updateText.readyVersion(update.readyVersion)}
        hint={updateText.hint}
        action={
          <Button size="sm" icon={Download} disabled={updating} onClick={() => void install()}>
            {updating ? updateText.installing : updateText.install}
          </Button>
        }
      />
    );
  }
  if (update.status === 'downloading') {
    const label = updateText.downloading(update.availableVersion ?? '', update.progressPercent);
    return (
      <Notice
        title={label}
        hint={updateText.hint}
        action={<ProgressBar plain value={update.progressPercent ?? 0} target={100} label={label} />}
      />
    );
  }
  return null;
}

function Sidebar() {
  const counterOn = useTasbeehStore((s) => s.settings?.hud.enabled ?? false);
  const version = useTasbeehStore((s) => s.update?.currentVersion);
  const toggleHud = useTasbeehStore((s) => s.toggleHud);
  return (
    <aside className="flex w-60 shrink-0 flex-col gap-3 border-e border-line bg-surface p-4">
      <p className="px-3 py-2 font-dhikr text-dhikr font-bold text-ink">{APP_STRINGS.appTitle}</p>
      <nav className="flex-1 space-y-1">
        {NAV_ITEMS.map(({ to, label, icon: Icon }) => (
          <NavLink
            key={to}
            to={to}
            end={to === APP_ROUTES.TODAY}
            className={({ isActive }) =>
              cx(
                'flex min-h-11 items-center gap-3 rounded-control px-3 text-body font-semibold transition-colors duration-150',
                isActive ? 'bg-accent-soft text-accent' : 'text-ink-2 hover:bg-raised hover:text-ink',
              )
            }
          >
            <Icon className="size-5" strokeWidth={1.8} aria-hidden />
            {label}
          </NavLink>
        ))}
      </nav>
      <UpdateNotice />
      <Button variant="quiet" size="sm" icon={PictureInPicture2} aria-pressed={counterOn} onClick={() => void toggleHud()}>
        {counterOn ? APP_STRINGS.actions.hideCounter : APP_STRINGS.actions.showCounter}
      </Button>
      <ListenControl />
      {version && <p className="text-center text-caption text-ink-3 tabular-nums">{updateText.version(version)}</p>}
    </aside>
  );
}

export function AppShell() {
  const errorMessage = useTasbeehStore((s) => s.errorMessage);
  const celebration = useTasbeehStore((s) => s.celebration);
  const reminder = useTasbeehStore((s) => s.reminder);
  const notice = useTasbeehStore((s) => s.notice);
  const { dismissCelebration, dismissReminder, dismissNotice, dismissError } = useTasbeehStore.getState();

  return (
    <div className="flex h-full">
      <Sidebar />
      <main className="flex min-w-0 flex-1 flex-col overflow-y-auto">
        {errorMessage && (
          <div className="px-8 pt-4">
            <Alert
              action={
                <Button size="sm" variant="danger" onClick={dismissError}>
                  {APP_STRINGS.actions.close}
                </Button>
              }
            >
              {errorMessage}
            </Alert>
          </div>
        )}
        <div className="mx-auto flex w-full max-w-5xl flex-1 flex-col gap-6 p-8">
          <Outlet />
        </div>
      </main>

      <Welcome />
      {celebration && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-6">
          <CelebrationCard payload={celebration} onClose={dismissCelebration} />
        </div>
      )}
      {reminder && (
        <div className="fixed bottom-6 end-6 z-40 flex w-96 animate-rise">
          <ReminderCard payload={reminder} onClose={dismissReminder} />
        </div>
      )}
      {notice && (
        <Toast
          id={notice.id}
          text={notice.text}
          durationMs={UI_LIMITS.TOAST_MS}
          actionLabel={notice.undo && APP_STRINGS.actions.undo}
          onAction={notice.undo && (() => void notice.undo?.())}
          onClose={dismissNotice}
        />
      )}
    </div>
  );
}
