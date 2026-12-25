import { useEffect, useState, type ReactNode } from 'react';
import { Mic } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import { APP_ROUTES } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';
import { BeadRing, Button, HudFrame, LevelMeter, ProgressBar, StepDots } from './ui';

const text = APP_STRINGS.welcome;
const RING_TARGET = 33;

/** The misbaha counting by itself, slowly. */
function CountingRing() {
  const [count, setCount] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(() => setCount((n) => Math.min(RING_TARGET, n + 1)), 160);
    return () => window.clearInterval(timer);
  }, []);
  return (
    <BeadRing value={count} target={RING_TARGET} level={0} live={false}>
      <p className="text-count font-bold text-ink tabular-nums">{count}</p>
    </BeadRing>
  );
}

function Listening() {
  const level = useTasbeehStore((s) => s.audioLevel);
  return (
    <div className="flex flex-col items-center gap-6">
      <span className="flex size-24 items-center justify-center rounded-pill bg-accent-soft text-accent">
        <Mic className="size-10" strokeWidth={1.6} aria-hidden />
      </span>
      <LevelMeter level={Math.max(0.25, level)} live />
      <p className="font-dhikr text-dhikr-lg font-bold text-ink">{text.voiceSample}</p>
    </div>
  );
}

function Lines({ rows }: { rows: readonly { name: string; count: number; target: number }[] }) {
  return (
    <div className="w-full space-y-4">
      {rows.map((w) => (
        <div key={w.name} className="space-y-1.5">
          <p className="flex justify-between gap-4 text-body text-ink">
            <span className="font-semibold">{w.name}</span>
            <span className="text-ink-2 tabular-nums">
              <strong className="text-ink">{w.count}</strong> / {w.target}
            </span>
          </p>
          <ProgressBar value={w.count} target={w.target} label={w.name} />
        </div>
      ))}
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
    <Lines rows={text.sampleWirds} />,
    <div className="h-48 w-full">
      <HudFrame tint={settings.hud.accent} opacity={settings.hud.opacity} zoom={1} flash={false}>
        <Lines rows={text.sampleWirds} />
      </HudFrame>
    </div>,
  ];
  const last = step === pictures.length - 1;
  const { title, body } = text.steps[step];
  const shortcuts = [settings.hud.toggleShortcut, settings.hud.lockShortcut] as const;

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
