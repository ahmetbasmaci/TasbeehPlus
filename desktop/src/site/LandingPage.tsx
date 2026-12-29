import type { ReactNode } from 'react';
import { Bell, BookOpen, Download, Gift, Headphones, Lock, Power, ShieldCheck, WifiOff } from 'lucide-react';
import pkg from '../../package.json';
import { CountingRing, SampleWirds } from '../components/Samples';
import { Badge, BarChart, ButtonLink, Card, HudFrame, SectionTitle } from '../components/ui';
import { DEFAULT_HUD_SETTINGS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';

const text = APP_STRINGS.landing;
const { sampleWirds, shortcuts, verse } = APP_STRINGS.welcome;
const REPO = 'https://github.com/ahmetbasmaci/TasbeehPlus';
/** Always the newest release, as long as its file keeps this name. */
const DOWNLOAD = `${REPO}/releases/latest/download/TasbeehPlus-setup.exe`;
const SHORTCUTS = [DEFAULT_HUD_SETTINGS.toggleShortcut, DEFAULT_HUD_SETTINGS.lockShortcut, DEFAULT_HUD_SETTINGS.micShortcut];
const SAMPLE_HOURS = [0, 0, 0, 0, 40, 180, 240, 120, 60, 35, 50, 45, 130, 70, 30, 110, 90, 60, 170, 150, 95, 60, 35, 10];
const FACTS = [
  { icon: WifiOff, label: text.facts.offline },
  { icon: Lock, label: text.facts.private },
  { icon: Gift, label: text.facts.free },
];
const HIGHLIGHT_ICONS = [Power, Bell, Headphones, ShieldCheck] as const;

function DownloadButton() {
  return (
    <div className="space-y-3">
      <ButtonLink variant="primary" size="lg" icon={Download} href={DOWNLOAD}>
        {text.download}
      </ButtonLink>
      <p className="flex flex-wrap items-center gap-2 text-body text-ink-2">
        <Badge>{APP_STRINGS.update.version(pkg.version)}</Badge>
        <span>
          {text.requirements} <span className="md:hidden">{text.fromComputer}</span>
        </span>
      </p>
    </div>
  );
}

function TopBar() {
  return (
    <header className="sticky top-0 z-10 border-b border-line bg-canvas">
      <a href="#content" className="sr-only focus:not-sr-only focus:absolute focus:p-4">
        {text.skip}
      </a>
      <div className="mx-auto flex max-w-6xl items-center justify-between gap-4 px-6 py-3">
        <p className="flex items-center gap-3 font-dhikr text-dhikr font-bold text-ink">
          <img src="/icon.png" alt="" width={32} height={32} className="size-8" />
          {APP_STRINGS.appTitle}
        </p>
        <ButtonLink icon={Download} href={DOWNLOAD}>
          {text.downloadShort}
        </ButtonLink>
      </div>
    </header>
  );
}

function Hero() {
  return (
    <section className="grid items-center gap-12 py-12 md:grid-cols-2 md:py-20">
      <div className="space-y-6">
        <h1 className="text-display font-bold text-balance text-ink">{text.title}</h1>
        <p className="max-w-prose text-title text-ink-2">{text.lead}</p>
        <DownloadButton />
      </div>
      <div className="flex justify-center">
        <CountingRing />
      </div>
    </section>
  );
}

function Facts() {
  return (
    <ul className="flex flex-wrap justify-center gap-x-10 gap-y-4 border-y border-line py-6 text-title text-ink">
      {FACTS.map(({ icon: Icon, label }) => (
        <li key={label} className="flex items-center gap-3">
          <Icon className="size-5 text-ink-2" strokeWidth={1.8} aria-hidden />
          {label}
        </li>
      ))}
    </ul>
  );
}

/** One promise beside the real piece of the app that keeps it. */
function Feature({ title, body, extra, children }: { title: string; body: string; extra?: ReactNode; children: ReactNode }) {
  return (
    <section className="rise-in-view grid items-center gap-8 md:grid-cols-2 md:gap-16">
      <div className="space-y-3">
        <SectionTitle>{title}</SectionTitle>
        <p className="max-w-prose text-title text-ink-2">{body}</p>
        {extra}
      </div>
      {children}
    </section>
  );
}

function Features() {
  return (
    <>
      <Feature title={text.wird.title} body={text.wird.body}>
        <Card>
          <SampleWirds rows={sampleWirds} />
          <div className="mt-4 space-y-2 rounded-card border border-line bg-sunken p-4">
            <p className="font-dhikr text-dhikr font-bold text-ink">{text.wird.virtueSample.dhikr}</p>
            <p className="text-body text-ink-2">{text.wird.virtueSample.summary}</p>
            <Badge icon={BookOpen}>{text.wird.virtueSample.source}</Badge>
          </div>
        </Card>
      </Feature>
      <Feature
        title={text.counter.title}
        body={text.counter.body}
        extra={
          <ul className="space-y-1 text-title text-ink-2">
            {shortcuts.map((label, i) => (
              <li key={label}>
                <strong dir="ltr" className="text-ink">
                  {SHORTCUTS[i]}
                </strong>{' '}
                {label}
              </li>
            ))}
          </ul>
        }
      >
        <div className="relative">
          <img src="/app.webp" alt="" width={1740} height={1050} loading="lazy" className="h-auto w-full rounded-card border border-line opacity-45" />
          <div className="absolute inset-x-6 top-6 h-28 max-w-xs">
            <HudFrame tint={DEFAULT_HUD_SETTINGS.accent} opacity={1} zoom={1} flash={false}>
              <SampleWirds rows={sampleWirds.slice(0, 2)} />
            </HudFrame>
          </div>
        </div>
      </Feature>
      <Feature title={text.habits.title} body={text.habits.body}>
        <Card>
          <BarChart
            label={text.habits.chart}
            data={SAMPLE_HOURS.map((count, h) => ({ key: String(h), label: `${String(h).padStart(2, '0')}:00`, count }))}
          />
        </Card>
      </Feature>
    </>
  );
}

function Highlights() {
  return (
    <section className="rise-in-view space-y-8">
      <SectionTitle>{text.highlightsTitle}</SectionTitle>
      <div className="grid gap-6 md:grid-cols-2">
        {text.highlights.map((item, i) => {
          const Icon = HIGHLIGHT_ICONS[i];
          return (
            <Card key={item.title}>
              <div className="flex items-start gap-4">
                <span className="flex size-10 shrink-0 items-center justify-center rounded-control bg-raised text-ink-2">
                  <Icon className="size-5" strokeWidth={1.8} aria-hidden />
                </span>
                <div className="space-y-1.5">
                  <strong className="block text-title text-ink">{item.title}</strong>
                  <p className="text-body text-ink-2">{item.body}</p>
                </div>
              </div>
            </Card>
          );
        })}
      </div>
    </section>
  );
}

function Install() {
  return (
    <section className="rise-in-view space-y-8">
      <SectionTitle>{text.installTitle}</SectionTitle>
      <ol className="grid gap-8 md:grid-cols-3">
        {text.installSteps.map((step, i) => (
          <li key={step.title} className="space-y-2 border-t border-line pt-5">
            <span className="text-heading font-bold text-ink-3 tabular-nums" aria-hidden>
              {i + 1}
            </span>
            <strong className="block text-title text-ink">{step.title}</strong>
            <p className="text-title text-ink-2">{step.body}</p>
          </li>
        ))}
      </ol>
    </section>
  );
}

/** The public page people download the app from. */
export function LandingPage() {
  return (
    <>
      <TopBar />
      <main id="content" className="mx-auto max-w-6xl space-y-20 px-6 pb-20 md:space-y-28">
        <div>
          <Hero />
          <Facts />
        </div>
        <img
          src="/app.webp"
          alt={text.screenshot}
          width={1740}
          height={1050}
          className="rise-in-view h-auto w-full rounded-card border border-line shadow-float"
        />
        <Features />
        <Highlights />
        <Install />
        <section className="rise-in-view flex flex-col items-center gap-8 text-center">
          <p className="font-dhikr text-dhikr-lg text-balance text-ink">{verse}</p>
          <DownloadButton />
        </section>
      </main>
      <footer className="flex flex-wrap justify-center gap-2 border-t border-line py-6">
        <ButtonLink variant="quiet" href={`${REPO}/releases`}>
          {text.versions}
        </ButtonLink>
        <ButtonLink variant="quiet" href={REPO}>
          {text.source}
        </ButtonLink>
      </footer>
    </>
  );
}
