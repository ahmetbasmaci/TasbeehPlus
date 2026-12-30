import { useEffect, useState, type ReactNode } from 'react';
import { Check, Mic } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import { APP_ROUTES } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';
import { isLive, ListenButton } from './ListenControl';
import { CountingRing, SampleWirds } from './Samples';
import { Badge, Button, HudFrame, LevelMeter, StepDots } from './ui';

const text = APP_STRINGS.welcome;

function Listening() {
  const level = useTasbeehStore((s) => s.audioLevel);
  const status = useTasbeehStore((s) => s.status);
  const feed = useTasbeehStore((s) => s.liveFeed);
  const live = isLive(status);
  const [since] = useState(() => feed[0]);
  const start = since ? feed.indexOf(since) : -1;
  const fresh = start < 0 ? feed : feed.slice(0, start);
  const heard = fresh.find((ev) => ev.hits.length > 0);
  const lead = heard?.hits[0];
  const count = heard ? heard.hits.reduce((sum, h) => sum + h.count, 0) : 0;
  return (
    <div className="flex flex-col items-center gap-4">
      <span className="flex size-20 items-center justify-center rounded-pill bg-accent-soft text-accent">
        <Mic className="size-9" strokeWidth={1.6} aria-hidden />
      </span>
      <LevelMeter level={level} live={live} />
      <p className="font-dhikr text-dhikr-lg font-bold text-ink">{text.voiceSample}</p>
      {lead ? (
        <Badge tone="done" icon={Check}>
          {text.tryHeard(lead.displayName, count)}
        </Badge>
      ) : live ? (
        <p className="text-caption text-ink-2">{text.tryHint}</p>
      ) : (
        <div className="flex flex-col items-center gap-2">
          <p className="text-caption text-ink-2">{text.tryNoMic}</p>
          <ListenButton />
        </div>
      )}
    </div>
  );
}

/** First run only: scrollable, keyboard-accessible, with real mic feedback. */
export function Welcome() {
  const navigate = useNavigate();
  const settings = useTasbeehStore((s) => s.settings);
  const [step, setStep] = useState(0);
  const open = Boolean(settings && !settings.onboarded);

  useEffect(() => {
    if (!open || !settings) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void useTasbeehStore
          .getState()
          .saveSettings({ ...settings, onboarded: true })
          .catch((err) => useTasbeehStore.setState({ errorMessage: String(err) }));
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, settings]);

  if (!settings || settings.onboarded) return null;

  const finish = (route: string) => {
    navigate(route);
    void useTasbeehStore
      .getState()
      .saveSettings({ ...settings, onboarded: true })
      .catch((err) => useTasbeehStore.setState({ errorMessage: String(err) }));
  };
  const pictures: ReactNode[] = [
    <CountingRing />,
    <Listening />,
    <SampleWirds rows={text.sampleWirds} />,
    <div className="h-48 w-full">
      <HudFrame tint={settings.hud.accent} opacity={settings.hud.opacity} zoom={1} flash={false}>
        <SampleWirds rows={text.sampleWirds} />
      </HudFrame>
    </div>,
  ];
  const last = step === pictures.length - 1;
  const { title, body } = text.steps[step];
  const shortcuts = [settings.hud.toggleShortcut, settings.hud.lockShortcut, settings.hud.micShortcut] as const;

  return (
    <div
      role="dialog"
      aria-modal
      aria-label={text.label}
      className="fixed inset-0 z-50 flex flex-col overflow-y-auto bg-canvas p-6 lg:p-8"
    >
      <div className="flex justify-end">
        {!last && (
          <Button variant="quiet" size="sm" onClick={() => finish(APP_ROUTES.TODAY)}>
            {text.skip}
          </Button>
        )}
      </div>
      <div key={step} className="mx-auto flex w-full max-w-md flex-1 animate-rise flex-col items-center justify-center gap-5 py-4 text-center">
        <div className="flex min-h-56 w-full max-w-72 items-center justify-center">{pictures[step]}</div>
        <h1 className="text-heading font-bold text-ink">{title}</h1>
        {body && <p className="text-body text-ink-2">{body}</p>}
        {step === 0 && <p className="font-dhikr text-dhikr text-ink">{text.verse}</p>}
        {last && (
          <p className="text-body text-ink-2">
            {text.shortcuts.map((label, i) => (
              <span key={label} className="block">
                <strong dir="ltr" className="text-ink">
                  {shortcuts[i]}
                </strong>{' '}
                {label}
              </span>
            ))}
          </p>
        )}
      </div>
      <div className="flex flex-col items-center gap-5 pt-2">
        <StepDots label={text.label} step={step} total={pictures.length} />
        <div className="flex flex-wrap justify-center gap-3">
          {step > 0 && <Button onClick={() => setStep(step - 1)}>{text.back}</Button>}
          {last && <Button onClick={() => finish(APP_ROUTES.VOICE)}>{text.voicePrint}</Button>}
          <Button variant="primary" onClick={() => (last ? finish(APP_ROUTES.TODAY) : setStep(step + 1))}>
            {last ? text.start : text.next}
          </Button>
        </div>
      </div>
    </div>
  );
}
