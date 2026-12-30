import { useState, type ReactNode } from 'react';
import { BookOpen, BookOpenCheck, Check, ListChecks, Plus, SkipForward, Sparkles, Undo2, X } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import { isLive, ListenButton } from '../components/ListenControl';
import { VirtueDialog } from '../components/VirtueDialog';
import {
  Badge,
  BeadRing,
  Button,
  Card,
  cx,
  Disclosure,
  EmptyState,
  ProgressBar,
  ReorderList,
  SelectRow,
  Skeleton,
} from '../components/ui';
import { APP_ROUTES, UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { byCloseness } from '../services/wirds';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type { ActiveQueueSession, RecognitionEvent, WirdProgress } from '../types/models';

const text = APP_STRINGS.today;

/** Isolates high-frequency audioLevel re-renders strictly to the ring so the rest of TodayPage never re-renders. */
function LiveBeadRing({ value, target, children }: { value: number; target: number; children: ReactNode }) {
  const level = useTasbeehStore((s) => s.audioLevel);
  const live = useTasbeehStore((s) => isLive(s.status));
  return (
    <BeadRing value={value} target={target} level={level} live={live}>
      {children}
    </BeadRing>
  );
}

function ActiveQueueCard({ session }: { session: ActiveQueueSession }) {
  const { skipQueueStep, stopQueue, incrementManual } = useTasbeehStore.getState();
  const step = session.steps[session.currentStep];
  if (!step) return null;
  return (
    <Card
      title={session.title}
      hint={text.queueStepOf(session.currentStep + 1, session.steps.length)}
      action={
        <div className="flex items-center gap-2">
          <Button size="sm" variant="quiet" icon={SkipForward} onClick={() => void skipQueueStep()}>
            {APP_STRINGS.actions.skipStep}
          </Button>
          <Button size="sm" variant="quiet" icon={X} onClick={() => void stopQueue()}>
            {APP_STRINGS.actions.stopQueue}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <p className="font-dhikr text-dhikr-lg font-bold leading-relaxed text-ink">{step.phrase}</p>
          <div className="flex items-center gap-3">
            <Badge tone="accent" icon={ListChecks}>
              {text.countOfTarget(step.count, step.target)}
            </Badge>
            <Button size="sm" icon={Plus} onClick={() => void incrementManual(step.dhikrId)}>
              {text.addOne}
            </Button>
          </div>
        </div>
        <ProgressBar value={step.count} target={step.target} label={step.phrase} />
        {step.source && <p className="text-caption text-ink-2">{step.source}</p>}
      </div>
    </Card>
  );
}

function Stage({ wird, heard }: { wird: WirdProgress; heard: RecognitionEvent | undefined }) {
  const live = useTasbeehStore((s) => isLive(s.status));
  const { incrementManual, undoLast } = useTasbeehStore.getState();
  const [showVirtue, setShowVirtue] = useState(false);
  return (
    <section className="flex flex-col items-center gap-5 md:col-span-3" aria-label={wird.dhikrName}>
      <div className="flex flex-col items-center gap-2">
        <h1 className="text-center font-dhikr text-dhikr-lg font-bold leading-relaxed text-balance text-ink">{wird.dhikrName}</h1>
        {wird.virtue && (
          <div className="flex flex-col items-center gap-1">
            <p className="max-w-lg text-center text-body text-ink-2">{wird.virtue.summary}</p>
            <Button variant="quiet" size="sm" icon={BookOpen} onClick={() => setShowVirtue(true)}>
              {APP_STRINGS.virtue.button}
            </Button>
          </div>
        )}
      </div>
      <LiveBeadRing value={wird.todayCount} target={wird.dailyTarget}>
        <p
          key={wird.todayCount}
          className={cx(
            'animate-tick font-bold tabular-nums',
            wird.todayCount > UI_LIMITS.COMPACT_COUNT_MAX ? 'text-dhikr-lg' : 'text-count',
            wird.isCompletedToday ? 'text-done' : 'text-ink',
          )}
        >
          {wird.todayCount}
        </p>
        <p className="mt-3 flex items-center gap-1.5 text-title text-ink-2 tabular-nums">
          {wird.isCompletedToday && <Check className="size-5 text-done" aria-hidden />}
          {wird.isCompletedToday ? text.done : text.ofTarget(wird.dailyTarget)}
        </p>
      </LiveBeadRing>
      <div className="flex flex-wrap items-center justify-center gap-2">
        {!live && <ListenButton />}
        <Button icon={Plus} onClick={() => void incrementManual(wird.dhikrId)}>
          {text.addOne}
        </Button>
        <Button variant="quiet" icon={Undo2} disabled={wird.todayCount <= 0} onClick={() => void undoLast(wird.dhikrId)}>
          {text.undoLast}
        </Button>
      </div>
      <LastHeard event={heard} />
      {showVirtue && wird.virtue && (
        <VirtueDialog dhikrName={wird.dhikrName} virtue={wird.virtue} onClose={() => setShowVirtue(false)} />
      )}
    </section>
  );
}

function WirdList({ wirds, focusId }: { wirds: WirdProgress[]; focusId: number }) {
  const setFocus = useTasbeehStore((s) => s.setFocus);
  return (
    <Card
      className="md:col-span-2"
      title={text.listTitle}
      action={<Badge>{text.completedOf(wirds.filter((w) => w.isCompletedToday).length, wirds.length)}</Badge>}
    >
      <div className="-mx-3">
        <ReorderList
          visibleRows={UI_LIMITS.TODAY_VISIBLE_WIRDS}
          rows={wirds.map((w) => ({
            key: w.goalId,
            content: <SelectableWird wird={w} selected={w.dhikrId === focusId} onSelect={() => setFocus(w.dhikrId)} />,
          }))}
        />
      </div>
    </Card>
  );
}

function SelectableWird({ wird, selected, onSelect }: { wird: WirdProgress; selected: boolean; onSelect: () => void }) {
  return (
    <SelectRow selected={selected} onSelect={onSelect}>
      <div className="flex items-baseline justify-between gap-3">
        <span className="line-clamp-2 py-0.5 font-dhikr text-dhikr font-bold leading-relaxed text-ink">{wird.dhikrName}</span>
        <span className="flex shrink-0 items-center gap-1 text-body text-ink-2 tabular-nums">
          {wird.isCompletedToday && <Check className="size-4 text-done" aria-label={text.done} />}
          <strong className="text-title text-ink">{wird.todayCount}</strong>
          <span>{text.ofTarget(wird.dailyTarget)}</span>
        </span>
      </div>
      <ProgressBar value={wird.todayCount} target={wird.dailyTarget} label={wird.dhikrName} />
    </SelectRow>
  );
}

function outcome(ev: RecognitionEvent): string {
  if (!ev.speakerAccepted) return text.otherVoice;
  return ev.untrackedDhikr ? text.untracked : text.notDhikr;
}

function HitBadges({ event }: { event: RecognitionEvent }) {
  return event.hits.map((h) => (
    <Badge key={h.dhikrId} tone="accent" icon={Check}>
      {h.displayName} +{h.count}
    </Badge>
  ));
}

function LastHeard({ event }: { event: RecognitionEvent | undefined }) {
  const { createWird, showNotice } = useTasbeehStore.getState();
  if (!event) return <p className="min-h-11 text-center text-body text-ink-2">{text.speakPrompt}</p>;
  const phrase = event.untrackedDhikr;
  return (
    <div className="flex min-h-11 flex-wrap items-center justify-center gap-3 text-body text-ink-2" role="status">
      <span className="line-clamp-1 max-w-md">
        {text.heard}: <span className="text-ink">{event.transcript || '…'}</span>
      </span>
      {event.hits.length > 0 ? <HitBadges event={event} /> : <Badge>{outcome(event)}</Badge>}
      {phrase && (
        <Button
          size="sm"
          icon={Plus}
          onClick={() =>
            void createWird(phrase, UI_LIMITS.DEFAULT_TARGET, 0, true).then(() => showNotice(text.added(phrase)))
          }
        >
          {text.addUntracked}
        </Button>
      )}
    </div>
  );
}

function HistoryRow({ event, wirds }: { event: RecognitionEvent; wirds: WirdProgress[] }) {
  const corrected = useTasbeehStore((s) => event.clipId !== null && s.reportedClipIds.includes(event.clipId));
  const { reportFalsePositive, reportMissedDhikr } = useTasbeehStore.getState();
  const [picking, setPicking] = useState(false);
  const clipId = event.clipId;
  return (
    <li className="space-y-2 border-t border-line py-3 first:border-t-0">
      <div className="flex flex-wrap items-center gap-3">
        <time className="text-caption text-ink-3 tabular-nums">{event.timestamp}</time>
        <span className="min-w-40 flex-1 text-body text-ink">{event.transcript || '…'}</span>
        {event.hits.length > 0 ? <HitBadges event={event} /> : <Badge>{outcome(event)}</Badge>}
        {corrected && <Badge icon={Check}>{text.correctedBadge}</Badge>}
        {clipId !== null && !corrected && (
          <Button
            size="sm"
            variant="quiet"
            onClick={() => (event.hits.length > 0 ? void reportFalsePositive(clipId) : setPicking(!picking))}
          >
            {event.hits.length > 0 ? text.wrongCount : text.missed}
          </Button>
        )}
      </div>
      {picking && !corrected && clipId !== null && (
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-body text-ink-2">{text.missedPick}</span>
          {wirds.map((w) => (
            <Button key={w.dhikrId} size="sm" wrap onClick={() => void reportMissedDhikr(clipId, w.dhikrId)}>
              {w.dhikrName}
            </Button>
          ))}
        </div>
      )}
    </li>
  );
}

export function TodayPage() {
  const navigate = useNavigate();
  const snapshot = useTasbeehStore((s) => s.snapshot);
  const focusDhikrId = useTasbeehStore((s) => s.focusDhikrId);
  const feed = useTasbeehStore((s) => s.liveFeed);
  const startQueue = useTasbeehStore((s) => s.startQueue);
  if (!snapshot) return <Skeleton rows={4} />;

  const isFriday = new Date().getDay() === 5;
  const wirds = [...snapshot.wirds].sort(byCloseness);
  const focus = wirds.find((w) => w.dhikrId === focusDhikrId) ?? wirds[0];
  if (!focus) {
    return (
      <Card className="my-auto">
        <EmptyState
          icon={BookOpenCheck}
          text={text.empty}
          action={
            <Button variant="primary" onClick={() => navigate(APP_ROUTES.WIRD)}>
              {text.goToWird}
            </Button>
          }
        />
      </Card>
    );
  }
  return (
    <>
      {snapshot.activeQueue && <ActiveQueueCard session={snapshot.activeQueue} />}
      {isFriday && !snapshot.activeQueue && (
        <Card
          title={text.fridayBannerTitle}
          hint={text.fridayBannerHint}
          action={
            <Button size="sm" icon={Sparkles} onClick={() => void startQueue('friday_wird')}>
              {text.fridayBannerAction}
            </Button>
          }
        />
      )}
      <div className="grid items-start gap-8 md:grid-cols-5">
        <Stage wird={focus} heard={feed[0]} />
        <WirdList wirds={wirds} focusId={focus.dhikrId} />
      </div>
      <Disclosure title={text.historyTitle} hint={text.historyHint}>
        {feed.length === 0 ? (
          <p className="text-body text-ink-2">{text.historyEmpty}</p>
        ) : (
          <ul>
            {feed.map((ev, i) => (
              <HistoryRow key={`${ev.clipId}-${ev.timestamp}-${i}`} event={ev} wirds={wirds} />
            ))}
          </ul>
        )}
      </Disclosure>
    </>
  );
}
