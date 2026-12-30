import { useState, type FormEvent } from 'react';
import { BookOpen, BookOpenCheck, Check, ListChecks, Pencil, Play, Plus, RotateCcw, Trash2 } from 'lucide-react';
import { VirtueDialog } from '../components/VirtueDialog';
import {
  Badge,
  Button,
  Card,
  Dialog,
  EmptyState,
  IconButton,
  PageHeader,
  ProgressBar,
  Segmented,
  SelectField,
  SettingRow,
  Skeleton,
  Switch,
  TextField,
} from '../components/ui';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { isArabicPhrase } from '../services/wirds';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type { WirdProgress } from '../types/models';

const text = APP_STRINGS.wird;
const QUICK_TARGETS = UI_LIMITS.QUICK_TARGETS.map((value) => ({ value, label: String(value) }));

function TargetFields({
  target,
  days,
  error,
  onTarget,
  onDays,
}: {
  target: string;
  days: number;
  error: string | null;
  onTarget: (next: string) => void;
  onDays: (next: number) => void;
}) {
  const durations = days > 0 && !UI_LIMITS.DURATIONS.includes(days as (typeof UI_LIMITS.DURATIONS)[number])
    ? [days, ...UI_LIMITS.DURATIONS]
    : [...UI_LIMITS.DURATIONS];
  return (
    <div className="flex flex-wrap items-end gap-4">
      <TextField
        label={text.target}
        type="number"
        min={1}
        max={UI_LIMITS.MAX_DAILY_TARGET}
        className="w-36"
        value={target}
        error={error}
        onChange={(e) => onTarget(e.target.value)}
      />
      <Segmented label={text.quickTargets} value={Number(target)} options={QUICK_TARGETS} onChange={(v) => onTarget(String(v))} />
      <SelectField label={text.duration} className="w-36" value={days} onChange={(e) => onDays(Number(e.target.value))}>
        <option value={0}>{text.forever}</option>
        {durations.map((n) => (
          <option key={n} value={n}>
            {text.days(n)}
          </option>
        ))}
      </SelectField>
    </div>
  );
}

function phraseProblem(phrase: string): string | null {
  if (!phrase.trim()) return text.phraseMissing;
  return isArabicPhrase(phrase) ? null : text.phraseNotArabic;
}

function parseTarget(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^\d+$/.test(trimmed)) return null;
  const n = Number.parseInt(trimmed, 10);
  if (!Number.isFinite(n) || n < 1 || n > UI_LIMITS.MAX_DAILY_TARGET) return null;
  return n;
}

function AddCard({ wirds }: { wirds: WirdProgress[] }) {
  const suggestions = useTasbeehStore((s) => s.snapshot?.suggestedPhrases ?? NO_PHRASES);
  const dhikrs = useTasbeehStore((s) => s.snapshot?.dhikrs);
  const { createWird, restoreDefaultWirds, showNotice } = useTasbeehStore.getState();
  const [phrase, setPhrase] = useState('');
  const [target, setTarget] = useState(String(UI_LIMITS.DEFAULT_TARGET));
  const [targetTouched, setTargetTouched] = useState(false);
  const [days, setDays] = useState(0);
  const [celebrate, setCelebrate] = useState(true);
  const [phraseError, setPhraseError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const tracked = new Set(wirds.flatMap((w) => [w.dhikrName, w.canonicalPhrase]));
  const available = suggestions.filter((p) => !tracked.has(p));
  const virtueFor = (p: string) =>
    dhikrs?.find((d) => d.canonicalPhrase === p || d.displayName === p)?.virtue?.summary;

  const targetErr = targetTouched && parseTarget(target) === null ? text.targetInvalid : null;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (submitting) return;
    setTargetTouched(true);
    const problem = phraseProblem(phrase);
    const parsedTarget = parseTarget(target);
    setPhraseError(problem);
    if (problem || parsedTarget === null) return;
    setSubmitting(true);
    try {
      await createWird(phrase.trim(), parsedTarget, days, celebrate);
      setPhrase('');
      setTargetTouched(false);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Card title={text.addTitle}>
      <form noValidate onSubmit={(e) => void submit(e)} className="space-y-4">
        <TextField
          dhikr
          label={text.phrase}
          placeholder={text.phrasePlaceholder}
          value={phrase}
          error={phraseError}
          onChange={(e) => {
            const next = e.target.value;
            setPhrase(next);
            setPhraseError(next.trim() ? phraseProblem(next) : null);
          }}
        />
        <div className="flex flex-wrap items-end justify-between gap-4">
          <TargetFields
            target={target}
            days={days}
            error={targetErr}
            onTarget={(v) => {
              setTargetTouched(true);
              setTarget(v);
            }}
            onDays={setDays}
          />
          <Button type="submit" variant="primary" icon={Plus} disabled={submitting}>
            {APP_STRINGS.actions.add}
          </Button>
        </div>
        <SettingRow title={text.celebrationToggle}>
          <Switch label={text.celebrationToggle} checked={celebrate} onChange={setCelebrate} />
        </SettingRow>
      </form>
      {available.length > 0 && (
        <div className="mt-5 flex flex-wrap items-center gap-2 border-t border-line pt-4">
          <span className="text-body text-ink-2">{text.suggested}</span>
          {available.map((p) => (
            <Button
              key={p}
              size="sm"
              wrap
              icon={Plus}
              title={virtueFor(p)}
              onClick={() =>
                void createWird(p, UI_LIMITS.DEFAULT_TARGET, 0, true).then(() => showNotice(APP_STRINGS.today.added(p)))
              }
            >
              {p}
            </Button>
          ))}
          <Button size="sm" variant="quiet" icon={RotateCcw} onClick={() => void restoreDefaultWirds()}>
            {text.restoreDefaults}
          </Button>
        </div>
      )}
    </Card>
  );
}

function QueuesCard() {
  const templates = useTasbeehStore((s) => s.queueTemplates);
  const activeQueue = useTasbeehStore((s) => s.snapshot?.activeQueue);
  const { startQueue, stopQueue } = useTasbeehStore.getState();
  if (templates.length === 0) return null;
  return (
    <Card title={text.queuesTitle} hint={text.queuesHint}>
      <div className="grid gap-3 md:grid-cols-3">
        {templates.map((q) => {
          const isActive = activeQueue?.queueId === q.id;
          return (
            <div key={q.id} className="flex flex-col justify-between gap-3 rounded-card border border-line bg-sunken p-4">
              <div className="space-y-1.5">
                <p className="flex items-center justify-between gap-2 text-body font-bold text-ink">
                  <span>{q.title}</span>
                  <Badge tone={isActive ? 'accent' : 'neutral'} icon={ListChecks}>
                    {isActive ? text.queueActive : text.queueSteps(q.steps.length)}
                  </Badge>
                </p>
                <p className="text-caption text-ink-2">{q.description}</p>
              </div>
              {isActive ? (
                <Button size="sm" variant="quiet" onClick={() => void stopQueue()}>
                  {APP_STRINGS.actions.stopQueue}
                </Button>
              ) : (
                <Button size="sm" icon={Play} onClick={() => void startQueue(q.id)}>
                  {text.startQueue}
                </Button>
              )}
            </div>
          );
        })}
      </div>
    </Card>
  );
}

const NO_PHRASES: string[] = [];

function EditDialog({ wird, onClose }: { wird: WirdProgress; onClose: () => void }) {
  const createWird = useTasbeehStore((s) => s.createWird);
  const [target, setTarget] = useState(String(wird.dailyTarget));
  const [touched, setTouched] = useState(false);
  const [days, setDays] = useState(wird.targetDays);
  const [celebrate, setCelebrate] = useState(wird.celebrationEnabled);
  const [submitting, setSubmitting] = useState(false);
  const targetErr = touched && parseTarget(target) === null ? text.targetInvalid : null;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (submitting) return;
    setTouched(true);
    const parsed = parseTarget(target);
    if (parsed === null) return;
    setSubmitting(true);
    try {
      await createWird(wird.dhikrName, parsed, days, celebrate);
      onClose();
    } finally {
      setSubmitting(false);
    }
  };
  return (
    <Dialog title={wird.dhikrName} onClose={onClose}>
      <form noValidate onSubmit={(e) => void submit(e)} className="space-y-5">
        <TargetFields
          target={target}
          days={days}
          error={targetErr}
          onTarget={(v) => {
            setTouched(true);
            setTarget(v);
          }}
          onDays={setDays}
        />
        <SettingRow title={text.celebrationToggle}>
          <Switch label={text.celebrationToggle} checked={celebrate} onChange={setCelebrate} />
        </SettingRow>
        <Button type="submit" variant="primary" disabled={submitting}>
          {APP_STRINGS.actions.save}
        </Button>
      </form>
    </Dialog>
  );
}

export function WirdPage() {
  const wirds = useTasbeehStore((s) => s.snapshot?.wirds);
  const { deleteWird, renewWird } = useTasbeehStore.getState();
  const [editing, setEditing] = useState<WirdProgress | null>(null);
  const [readingVirtue, setReadingVirtue] = useState<WirdProgress | null>(null);
  if (!wirds) return <Skeleton rows={4} />;
  return (
    <>
      <PageHeader title={text.title} hint={text.hint} />
      <QueuesCard />
      <AddCard wirds={wirds} />
      <Card title={text.listTitle}>
        {wirds.length === 0 ? (
          <EmptyState icon={BookOpenCheck} text={text.empty} />
        ) : (
          <ul>
            {wirds.map((w) => (
              <li key={w.goalId} className="flex items-center gap-4 border-t border-line py-3 first:border-t-0">
                <div className="min-w-0 flex-1 space-y-1.5">
                  <p className="flex flex-wrap items-center gap-2">
                    <span className="py-0.5 font-dhikr text-dhikr font-bold leading-relaxed text-ink">{w.dhikrName}</span>
                    {w.isCompletedToday && (
                      <Badge tone="done" icon={Check}>
                        {APP_STRINGS.today.done}
                      </Badge>
                    )}
                    {w.isDurationFinished && (
                      <Badge tone="accent">{text.durationDone}</Badge>
                    )}
                  </p>
                  <ProgressBar value={w.todayCount} target={w.dailyTarget} label={w.dhikrName} />
                  <p className="flex flex-wrap items-center gap-x-5 gap-y-1 text-body text-ink-2 tabular-nums">
                    <span className="font-semibold text-ink">{text.perDay(w.dailyTarget)}</span>
                    {w.targetDays > 0 && <span>{text.dayOf(w.daysElapsed, w.targetDays)}</span>}
                    <span>{text.total(w.allTimeCount)}</span>
                    {w.isDurationFinished && (
                      <Button size="sm" variant="quiet" icon={RotateCcw} onClick={() => void renewWird(w)}>
                        {text.renew}
                      </Button>
                    )}
                  </p>
                  {w.virtue && <p className="text-caption text-ink-2">{w.virtue.summary}</p>}
                </div>
                {w.virtue && (
                  <IconButton icon={BookOpen} label={APP_STRINGS.virtue.button} onClick={() => setReadingVirtue(w)} />
                )}
                <IconButton icon={Pencil} label={text.edit} onClick={() => setEditing(w)} />
                <IconButton icon={Trash2} tone="danger" label={text.remove} onClick={() => void deleteWird(w)} />
              </li>
            ))}
          </ul>
        )}
      </Card>
      {editing && <EditDialog wird={editing} onClose={() => setEditing(null)} />}
      {readingVirtue && readingVirtue.virtue && (
        <VirtueDialog
          dhikrName={readingVirtue.dhikrName}
          virtue={readingVirtue.virtue}
          onClose={() => setReadingVirtue(null)}
        />
      )}
    </>
  );
}
