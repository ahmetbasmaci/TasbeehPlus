import { useState, type ReactNode } from 'react';
import { Check, Mic } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import { APP_ROUTES } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';
import { CountingRing, SampleWirds } from './Samples';
import { Badge, Button, HudFrame, LevelMeter, StepDots } from './ui';

const text = APP_STRINGS.welcome;

function Listening() {
  const level = useTasbeehStore((s) => s.audioLevel);
  const feed = useTasbeehStore((s) => s.liveFeed);
  const [since] = useState(() => feed[0]);
  const start = since ? feed.indexOf(since) : -1;
  const fresh = start < 0 ? feed : feed.slice(0, start);
  const heard = fresh.find((ev) => ev.hits.length > 0);
  const lead = heard?.hits[0];
  const count = heard ? heard.hits.reduce((sum, h) => sum + h.count, 0) : 0;
  return (
    <div className="flex flex-col items-center gap-5">
      <span className="flex size-24 items-center justify-center rounded-pill bg-accent-soft text-accent">
        <Mic className="size-10" strokeWidth={1.6} aria-hidden />
      </span>
      <LevelMeter level={Math.max(0.25, level)} live />
      <p className="font-dhikr text-dhikr-lg font-bold text-ink">{text.voiceSample}</p>
      {lead ? (
        <Badge tone="done" icon={Check}>
          {text.tryHeard(lead.displayName, count)}
        </Badge>
      ) : (
        <p className="text-caption text-ink-2">{text.tryHint}</p>
      )}
    </div>
  );
}

/** First run only: what the app is for, in four short steps. */
export function Welcome() {
  const navigate = useNavigate();
  const settings = useTasbeehStore((s) => s.settings);
  const [step, setStep] = useState(0);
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
    <div role="dialog" aria-modal aria-label={text.label} className="fixed inset-0 z-50 flex flex-col bg-canvas p-8">
      <div className="flex justify-end">
        {!last && (
          <Button variant="quiet" size="sm" onClick={() => finish(APP_ROUTES.TODAY)}>
            {text.skip}
          </Button>
        )}
      </div>
      <div key={step} className="mx-auto flex w-full max-w-md flex-1 animate-rise flex-col items-center justify-center gap-6 text-center">
        <div className="flex h-72 w-72 items-center justify-center">{pictures[step]}</div>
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
      <div className="flex flex-col items-center gap-6">
        <StepDots label={text.label} step={step} total={pictures.length} />
        <div className="flex gap-3">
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
