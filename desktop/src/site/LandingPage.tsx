import { Download } from 'lucide-react';
import { CountingRing, SampleWirds } from '../components/Samples';
import { BarChart, ButtonLink, Card, HudFrame, SectionTitle } from '../components/ui';
import { DEFAULT_HUD_SETTINGS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';

const text = APP_STRINGS.landing;
const sampleWirds = APP_STRINGS.welcome.sampleWirds;
const REPO = 'https://github.com/ahmetbasmaci/TasbeehPlus';
/** Always the newest release, as long as its file keeps this name. */
const DOWNLOAD = `${REPO}/releases/latest/download/TasbeehPlus-setup.exe`;
const SHORTCUTS = [DEFAULT_HUD_SETTINGS.toggleShortcut, DEFAULT_HUD_SETTINGS.lockShortcut];
const SAMPLE_HOURS = [0, 0, 0, 0, 40, 180, 240, 120, 60, 35, 50, 45, 130, 70, 30, 110, 90, 60, 170, 150, 95, 60, 35, 10];

function Hero() {
  return (
    <section className="grid items-center gap-12 md:grid-cols-2">
      <div className="space-y-6">
        <h1 className="text-display font-bold text-balance text-ink">{text.title}</h1>
        <p className="max-w-prose text-title text-ink-2">{text.lead}</p>
        <div className="space-y-3">
          <ButtonLink variant="primary" icon={Download} href={DOWNLOAD}>
            {text.download}
          </ButtonLink>
          <p className="text-body text-ink-2">{text.requirements}</p>
          <p className="text-body text-ink-2 md:hidden">{text.fromComputer}</p>
        </div>
      </div>
      <div className="flex justify-center">
        <CountingRing />
      </div>
    </section>
  );
}

function Features() {
  return (
    <section className="space-y-6">
      <SectionTitle>{text.featuresTitle}</SectionTitle>
      <div className="grid gap-6 md:grid-cols-2">
        <Card title={text.wird.title} hint={text.wird.body}>
          <SampleWirds rows={sampleWirds} />
        </Card>
        <Card title={text.counter.title} hint={text.counter.body}>
          <div className="h-28">
            <HudFrame tint={DEFAULT_HUD_SETTINGS.accent} opacity={DEFAULT_HUD_SETTINGS.opacity} zoom={1} flash={false}>
              <SampleWirds rows={sampleWirds.slice(0, 2)} />
            </HudFrame>
          </div>
          <ul className="mt-4 space-y-1 text-body text-ink-2">
            {APP_STRINGS.welcome.shortcuts.map((label, i) => (
              <li key={label}>
                <strong dir="ltr" className="text-ink">
                  {SHORTCUTS[i]}
                </strong>{' '}
                {label}
              </li>
            ))}
          </ul>
        </Card>
        <Card className="md:col-span-2" title={text.habits.title} hint={text.habits.body}>
          <BarChart
            label={text.habits.chart}
            data={SAMPLE_HOURS.map((count, h) => ({ key: String(h), label: `${String(h).padStart(2, '0')}:00`, count }))}
          />
        </Card>
      </div>
    </section>
  );
}

function Install() {
  return (
    <section className="space-y-6">
      <SectionTitle>{text.installTitle}</SectionTitle>
      <Card>
        <ol className="space-y-5">
          {text.installSteps.map((step, i) => (
            <li key={step.title} className="flex gap-4">
              <span className="text-heading font-bold text-ink-3 tabular-nums" aria-hidden>
                {i + 1}
              </span>
              <span>
                <strong className="block text-title text-ink">{step.title}</strong>
                <span className="text-body text-ink-2">{step.body}</span>
              </span>
            </li>
          ))}
        </ol>
      </Card>
    </section>
  );
}

/** The public page people download the app from. */
export function LandingPage() {
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-5xl space-y-20 px-6 py-8">
        <header className="flex items-center justify-between gap-4">
          <p className="font-dhikr text-dhikr font-bold text-ink">{APP_STRINGS.appTitle}</p>
          <ButtonLink variant="quiet" size="sm" href={REPO}>
            {text.source}
          </ButtonLink>
        </header>
        <main className="space-y-20">
          <Hero />
          <p className="text-center font-dhikr text-dhikr-lg text-balance text-ink">{APP_STRINGS.welcome.verse}</p>
          <Features />
          <Install />
        </main>
        <footer className="border-t border-line py-6 text-center text-body text-ink-2">{text.privacy}</footer>
      </div>
    </div>
  );
}
