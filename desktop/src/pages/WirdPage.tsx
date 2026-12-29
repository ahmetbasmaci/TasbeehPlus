import { useState, type FormEvent } from 'react';
import { BookOpen, BookOpenCheck, Check, Pencil, Plus, RotateCcw, Trash2 } from 'lucide-react';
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
  TextField,
} from '../components/ui';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { isArabicPhrase } from '../services/wirds';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type { WirdProgress } from '../types/models';

const text = APP_STRINGS.wird;
const QUICK_TARGETS = [100, 300, 500, 1000].map((value) => ({ value, label: String(value) }));
const DURATIONS = [7, 30, 40, 100, 365];

/** Any daily number, with the usual ones a click away. */
function TargetFields({ target, days, error, onTarget, onDays }: {
  target: string;
  days: number;
  error: string | null;
  onTarget: (next: string) => void;
  onDays: (next: number) => void;
}) {
  const durations = days > 0 && !DURATIONS.includes(days) ? [days, ...DURATIONS] : DURATIONS;
  return (
    <div className="flex flex-wrap items-end gap-4">
      <TextField
        label={text.target}
        type="number"
        min={1}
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

const targetError = (target: string) => (Number.parseInt(target, 10) > 0 ? null : text.targetInvalid);

function AddCard({ wirds }: { wirds: WirdProgress[] }) {
  const suggestions = useTasbeehStore((s) => s.snapshot?.suggestedPhrases ?? NO_PHRASES);
  const dhikrs = useTasbeehStore((s) => s.snapshot?.dhikrs);
  const { createWird, restoreDefaultWirds, showNotice } = useTasbeehStore.getState();
  const [phrase, setPhrase] = useState('');
  const [target, setTarget] = useState(String(UI_LIMITS.DEFAULT_TARGET));
  const [days, setDays] = useState(0);
  const [phraseError, setPhraseError] = useState<string | null>(null);
  const tracked = new Set(wirds.flatMap((w) => [w.dhikrName, w.canonicalPhrase]));
  const available = suggestions.filter((p) => !tracked.has(p));
  const virtueFor = (p: string) =>
    dhikrs?.find((d) => d.canonicalPhrase === p || d.displayName === p)?.virtue?.summary;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const problem = phraseProblem(phrase);
    setPhraseError(problem);
    if (problem || targetError(target)) return;
    await createWird(phrase.trim(), Number.parseInt(target, 10), days, true);
    setPhrase('');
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
          <TargetFields target={target} days={days} error={targetError(target)} onTarget={setTarget} onDays={setDays} />
          <Button type="submit" variant="primary" icon={Plus}>
            {APP_STRINGS.actions.add}
          </Button>
        </div>
      </form>
      {available.length > 0 && (
        <div className="mt-5 flex flex-wrap items-center gap-2 border-t border-line pt-4">
          <span className="text-body text-ink-2">{text.suggested}</span>
          {available.map((p) => (
            <Button
              key={p}
              size="sm"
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

const NO_PHRASES: string[] = [];

function EditDialog({ wird, onClose }: { wird: WirdProgress; onClose: () => void }) {
  const createWird = useTasbeehStore((s) => s.createWird);
  const [target, setTarget] = useState(String(wird.dailyTarget));
  const [days, setDays] = useState(wird.targetDays);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (targetError(target)) return;
    await createWird(wird.dhikrName, Number.parseInt(target, 10), days, wird.celebrationEnabled);
    onClose();
  };
  return (
    <Dialog title={wird.dhikrName} onClose={onClose}>
      <form noValidate onSubmit={(e) => void submit(e)} className="space-y-5">
        <TargetFields target={target} days={days} error={targetError(target)} onTarget={setTarget} onDays={setDays} />
        <Button type="submit" variant="primary">
          {APP_STRINGS.actions.save}
        </Button>
      </form>
    </Dialog>
  );
}

export function WirdPage() {
  const wirds = useTasbeehStore((s) => s.snapshot?.wirds);
  const deleteWird = useTasbeehStore((s) => s.deleteWird);
  const [editing, setEditing] = useState<WirdProgress | null>(null);
  const [readingVirtue, setReadingVirtue] = useState<WirdProgress | null>(null);
  if (!wirds) return null;
  return (
    <>
      <PageHeader title={text.title} hint={text.hint} />
      <AddCard wirds={wirds} />
      <Card title={text.listTitle}>
        {wirds.length === 0 ? (
          <EmptyState icon={BookOpenCheck} text={text.empty} />
        ) : (
          <ul>
            {wirds.map((w) => (
              <li key={w.goalId} className="flex items-center gap-4 border-t border-line py-3 first:border-t-0">
                <div className="min-w-0 flex-1 space-y-1.5">
                  <p className="flex items-center gap-3">
                    <span className="truncate font-dhikr text-dhikr font-bold text-ink">{w.dhikrName}</span>
                    {w.isCompletedToday && (
                      <Badge tone="done" icon={Check}>
                        {APP_STRINGS.today.done}
                      </Badge>
                    )}
                  </p>
                  <ProgressBar value={w.todayCount} target={w.dailyTarget} label={w.dhikrName} />
                  <p className="flex flex-wrap gap-x-5 text-body text-ink-2 tabular-nums">
                    <span className="font-semibold text-ink">{text.perDay(w.dailyTarget)}</span>
                    {w.targetDays > 0 && <span>{text.dayOf(w.daysElapsed, w.targetDays)}</span>}
                    <span>{text.total(w.allTimeCount)}</span>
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
