import { useEffect, useState } from 'react';
import { BarChart3, Clock, Moon } from 'lucide-react';
import { Badge, BarChart, Card, DataTable, EmptyState, ProgressBar, SelectField, Skeleton } from '../components/ui';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type { HabitsReport, HourHabit } from '../types/models';

const text = APP_STRINGS.habits;
const ALL = 0;

const clock = (hour: number) => `${String(hour % 24).padStart(2, '0')}:00`;

function peakHours(byHour: number[]): number[] {
  return byHour
    .map((count, hour) => ({ count, hour }))
    .filter((h) => h.count > 0)
    .sort((a, b) => b.count - a.count)
    .slice(0, UI_LIMITS.HABITS_PEAK_COUNT)
    .map((h) => h.hour);
}

export function isQuietHourForSettings(hour: number, enabled: boolean, start: number, end: number): boolean {
  if (!enabled) return false;
  return start <= end ? hour >= start && hour < end : hour >= start || hour < end;
}

function emptyRanges(hours: HourHabit[], isQuiet: (hour: number) => boolean): [number, number][] {
  const ranges: [number, number][] = [];
  hours.forEach((h, hour) => {
    if (isQuiet(hour) || h.days < UI_LIMITS.HABITS_MIN_DAYS || h.activeDays > 0) return;
    const last = ranges.at(-1);
    if (last?.[1] === hour) last[1] = hour + 1;
    else ranges.push([hour, hour + 1]);
  });
  return ranges;
}

/** What the whole history says: leaders, busy hours, empty hours and finished goals. */
export function HabitsView() {
  const todayTotal = useTasbeehStore((s) => s.snapshot?.todayTotal);
  const settings = useTasbeehStore((s) => s.settings);
  const [habits, setHabits] = useState<HabitsReport | null>(null);
  const [picked, setPicked] = useState(ALL);

  useEffect(() => {
    let current = true;
    tauriBridge
      .getHabitsReport()
      .then((next) => current && setHabits(next))
      .catch((err) => useTasbeehStore.setState({ errorMessage: String(err) }));
    return () => {
      current = false;
    };
  }, [todayTotal]);

  if (!habits || !settings) return <Skeleton rows={4} />;
  const counted = habits.dhikrs.filter((d) => d.byHour.some((n) => n > 0));
  if (counted.length === 0) {
    return (
      <Card>
        <EmptyState icon={BarChart3} text={text.empty} />
      </Card>
    );
  }

  const shown = counted.filter((d) => picked === ALL || d.dhikrId === picked);
  const byHour = Array.from({ length: 24 }, (_, h) => shown.reduce((sum, d) => sum + d.byHour[h], 0));
  const { quietHoursEnabled, quietHoursStart: start, quietHoursEnd: end } = settings;
  const isQuiet = (h: number) => isQuietHourForSettings(h, quietHoursEnabled, start, end);
  const awake = habits.hours.map((h, hour) => ({ ...h, hour })).filter((h) => !isQuiet(h.hour) && h.days > 0);
  const enoughDays = awake.some((h) => h.days >= UI_LIMITS.HABITS_MIN_DAYS);
  const empty = emptyRanges(habits.hours, isQuiet);
  const rarest = [...awake].sort((a, b) => a.activeDays / a.days - b.activeDays / b.days).slice(0, UI_LIMITS.HABITS_PEAK_COUNT);
  const goals = habits.dhikrs
    .filter((d) => d.goalDays > 0)
    .sort((a, b) => b.completedDays - a.completedDays || b.completedDays / b.goalDays - a.completedDays / a.goalDays);

  const emptyHint = !enoughDays
    ? undefined
    : quietHoursEnabled
      ? text.emptyHint(clock(start), clock(end))
      : text.emptyHintAllHours;

  return (
    <>
      <Card title={text.leadersTitle}>
        <DataTable
          columns={[text.colPeriod, text.colDhikr, text.colCount]}
          rows={habits.leaders.map((l) => ({
            key: l.period,
            cells: [
              <span className="whitespace-nowrap text-ink-2">{text.periods[l.period]}</span>,
              l.displayName ? (
                <span className="font-dhikr text-dhikr font-bold">{l.displayName}</span>
              ) : (
                <span className="text-ink-2">{text.none}</span>
              ),
              <span className="whitespace-nowrap">
                <strong>{l.count.toLocaleString('en-US')}</strong>{' '}
                {l.displayName && <span className="text-ink-2">({Math.round(l.sharePercent)}%)</span>}
              </span>,
            ],
          }))}
        />
      </Card>

      <Card
        title={text.peakTitle}
        hint={text.peakHint}
        action={
          <SelectField label={text.pick} hideLabel className="w-72" value={picked} onChange={(e) => setPicked(Number(e.target.value))}>
            <option value={ALL}>{text.allDhikrs}</option>
            {counted.map((d) => (
              <option key={d.dhikrId} value={d.dhikrId}>
                {d.displayName}
              </option>
            ))}
          </SelectField>
        }
      >
        <div className="mb-4 flex flex-wrap items-center gap-2">
          {peakHours(byHour).map((h) => (
            <Badge key={h} tone="accent" icon={Clock}>
              {text.hour(clock(h), clock(h + 1), byHour[h].toLocaleString('en-US'))}
            </Badge>
          ))}
        </div>
        <BarChart label={text.peakTitle} data={byHour.map((count, h) => ({ key: String(h), label: clock(h), count }))} />
      </Card>

      <Card title={text.emptyTitle} hint={emptyHint}>
        {!enoughDays && <p className="text-body text-ink-2">{text.needDays(UI_LIMITS.HABITS_MIN_DAYS)}</p>}
        {enoughDays && (
          <>
            <p className="mb-3 text-body text-ink">{empty.length > 0 ? text.emptyFound : text.emptyNone}</p>
            <div className="flex flex-wrap items-center gap-2">
              {empty.length > 0
                ? empty.map(([from, to]) => (
                    <Badge key={from} icon={Moon}>
                      {text.range(clock(from), clock(to))}
                    </Badge>
                  ))
                : rarest.map((h) => (
                    <Badge key={h.hour} icon={Clock}>
                      {text.rare(clock(h.hour), clock(h.hour + 1), h.activeDays, h.days)}
                    </Badge>
                  ))}
            </div>
          </>
        )}
      </Card>

      {goals.length > 0 && (
        <Card title={text.goalsTitle} hint={text.goalsHint}>
          <DataTable
            columns={[text.colDhikr, text.colGoalDays, text.colRate]}
            rows={goals.map((d) => ({
              key: d.dhikrId,
              cells: [
                <span className="font-dhikr text-dhikr font-bold">{d.displayName}</span>,
                <span className="whitespace-nowrap">{text.goalDays(d.completedDays, d.goalDays)}</span>,
                <span className="flex items-center gap-3">
                  <span className="w-32">
                    <ProgressBar plain value={d.completedDays} target={d.goalDays} label={d.displayName} />
                  </span>
                  {Math.round((d.completedDays / d.goalDays) * 100)}%
                </span>,
              ],
            }))}
          />
        </Card>
      )}
    </>
  );
}
