import { useEffect, useState } from 'react';
import { BarChart3, Shield, Share2 } from 'lucide-react';
import {
  Badge,
  BarChart,
  Button,
  Card,
  DataTable,
  DayCalendar,
  Dialog,
  EmptyState,
  GrowthChart,
  PageHeader,
  Segmented,
  ShareCard,
  Skeleton,
  StatTile,
  TextField,
  TrendBars,
} from '../components/ui';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import { useTasbeehStore } from '../store/useTasbeehStore';
import { HabitsView } from './HabitsView';
import type { ChartBucket, StatsPeriod, StatsReport } from '../types/models';

const text = APP_STRINGS.stats;
const PERIODS: { value: StatsPeriod; label: string }[] = [
  { value: 'today', label: text.periodToday },
  { value: 'week', label: text.periodWeek },
  { value: 'month', label: text.periodMonth },
  { value: 'year', label: text.periodYear },
  { value: 'custom', label: text.periodCustom },
];

function localDate(daysAgo: number): string {
  const d = new Date();
  d.setDate(d.getDate() - daysAgo);
  return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n) => String(n).padStart(2, '0')).join('-');
}

type View = 'period' | 'habits';
const VIEWS: { value: View; label: string }[] = [
  { value: 'period', label: text.viewPeriod },
  { value: 'habits', label: text.viewHabits },
];

type Shape = 'bars' | 'growth' | 'calendar';

const weekday = (key: string) => new Date(`${key}T12:00`).getDay();
const highest = (buckets: ChartBucket[]) => buckets.reduce((best, b) => (b.count > best.count ? b : best));

function versus({ totalCount, previousTotal }: StatsReport, day: boolean): string | undefined {
  if (!previousTotal) return undefined;
  const percent = Math.round((totalCount / previousTotal - 1) * 100);
  if (percent === 0) return text.versusSame(day);
  return percent > 0 ? text.versusMore(percent, day) : text.versusLess(-percent, day);
}

function weekdayAverages(days: ChartBucket[]): ChartBucket[] {
  return [6, 0, 1, 2, 3, 4, 5].map((day) => {
    const same = days.filter((d) => weekday(d.key) === day);
    const sum = same.reduce((total, d) => total + d.count, 0);
    return { key: String(day), label: text.weekdays[day], count: Math.round(sum / Math.max(1, same.length)) };
  });
}

export function StatsPage() {
  const [view, setView] = useState<View>('period');
  const [sharing, setSharing] = useState(false);
  const snapshot = useTasbeehStore((s) => s.snapshot);
  const savePngCard = useTasbeehStore((s) => s.savePngCard);
  const topDhikr =
    snapshot?.dhikrs.reduce<(typeof snapshot.dhikrs)[number] | null>(
      (best, d) => (!best || d.allTimeCount > best.allTimeCount ? d : best),
      null,
    )?.displayName ?? null;

  return (
    <>
      <PageHeader
        title={text.title}
        action={
          <div className="flex flex-wrap items-center gap-2">
            {snapshot && (
              <Button size="sm" variant="quiet" icon={Share2} onClick={() => setSharing(true)}>
                {text.shareCard}
              </Button>
            )}
            <Segmented label={text.view} value={view} options={VIEWS} onChange={setView} />
          </div>
        }
      />
      {view === 'period' ? <PeriodView /> : <HabitsView />}
      {sharing && snapshot && (
        <Dialog title={text.shareTitle} onClose={() => setSharing(false)}>
          <p className="mb-4 text-body text-ink-2">{text.shareHint}</p>
          <ShareCard
            totalCount={snapshot.allTimeTotal}
            streakDays={snapshot.streakDays}
            topDhikr={topDhikr}
            onSavePng={(bytes) => {
              void savePngCard(bytes);
              setSharing(false);
            }}
          />
        </Dialog>
      )}
    </>
  );
}

function PeriodView() {
  const snapshot = useTasbeehStore((s) => s.snapshot);
  const graceEnabled = useTasbeehStore((s) => s.settings?.streakGraceEnabled ?? true);
  const [period, setPeriod] = useState<StatsPeriod>('week');
  const [shape, setShape] = useState<Shape>('bars');
  const [from, setFrom] = useState(() => localDate(6));
  const [to, setTo] = useState(() => localDate(0));
  const [report, setReport] = useState<StatsReport | null>(null);
  const custom = period === 'custom';

  useEffect(() => {
    let current = true;
    tauriBridge
      .getStatsReport(period, custom ? from : null, custom ? to : null)
      .then((next) => current && setReport(next))
      .catch((err) => useTasbeehStore.setState({ errorMessage: String(err) }));
    return () => {
      current = false;
    };
  }, [period, custom, from, to, snapshot?.todayTotal]);

  if (!snapshot || !report) return <Skeleton rows={5} />;
  const { series, days, totalCount } = report;
  const oneDay = report.startDate === report.endDate;
  const isToday = oneDay && report.startDate === localDate(0);
  const hasCalendar = series.length >= 14 && series[0].key.length === 10;
  const shown = shape === 'calendar' && !hasCalendar ? 'bars' : shape;
  const best = totalCount > 0 ? highest(oneDay ? series : days) : null;
  const shapes: { value: Shape; label: string }[] = [
    { value: 'bars', label: text.shapeBars },
    { value: 'growth', label: text.shapeGrowth },
  ];
  if (hasCalendar) shapes.push({ value: 'calendar', label: text.shapeCalendar });

  return (
    <>
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div className="flex flex-wrap items-end gap-4">
          <Segmented label={text.period} value={period} options={PERIODS} onChange={setPeriod} />
          {custom && (
            <>
              <TextField label={text.from} type="date" value={from} max={to} onChange={(e) => e.target.value && setFrom(e.target.value)} />
              <TextField label={text.to} type="date" value={to} min={from} max={localDate(0)} onChange={(e) => e.target.value && setTo(e.target.value)} />
            </>
          )}
        </div>
        {graceEnabled && (
          <Badge icon={Shield}>{text.graceBadge(snapshot.graceDaysUsedThisWeek ?? 0)}</Badge>
        )}
      </div>
      <div className={oneDay ? 'grid grid-cols-2 gap-4 lg:grid-cols-4' : 'grid grid-cols-2 gap-4 lg:grid-cols-3'}>
        <StatTile label={text.total} value={totalCount} note={versus(report, isToday)} />
        {!oneDay && <StatTile label={text.average} value={Math.round(totalCount / Math.max(1, days.length))} />}
        <StatTile
          label={oneDay ? text.bestHour : text.bestDay}
          value={best?.count ?? 0}
          note={best ? (oneDay ? best.label : `${text.weekdays[weekday(best.key)]} ${best.label}`) : undefined}
        />
        {!oneDay && <StatTile label={text.countedDays} value={days.filter((d) => d.count > 0).length} unit={text.ofDays(days.length)} />}
        <StatTile label={text.streak} value={snapshot.streakDays} unit={text.streakUnit} />
        <StatTile label={text.allTime} value={snapshot.allTimeTotal} />
      </div>
      {totalCount === 0 ? (
        <Card title={text.chartTitle}>
          <EmptyState icon={BarChart3} text={text.chartEmpty} />
        </Card>
      ) : (
        <>
          <Card title={text.chartTitle} hint={text.chartTotal(totalCount)}>
            <div className="mb-4">
              <Segmented label={text.shape} value={shown} options={shapes} onChange={setShape} />
            </div>
            {shown === 'bars' && <BarChart label={text.chartTitle} data={series} />}
            {shown === 'growth' && (
              <GrowthChart label={text.chartTitle} data={isToday ? series.slice(0, new Date().getHours() + 1) : series} />
            )}
            {shown === 'calendar' && <DayCalendar label={text.chartTitle} weekdays={text.weekdays} data={series} />}
          </Card>
          {!oneDay && (
            <Card title={text.hoursTitle} hint={text.hoursHint}>
              <BarChart
                label={text.hoursTitle}
                data={report.byHour.map((count, h) => ({ key: String(h), label: `${String(h).padStart(2, '0')}:00`, count }))}
              />
            </Card>
          )}
          {days.length >= 14 && (
            <Card title={text.weekdaysTitle} hint={text.weekdaysHint}>
              <BarChart label={text.weekdaysTitle} data={weekdayAverages(days)} />
            </Card>
          )}
        </>
      )}
      {report.perDhikr.length > 0 && (
        <Card title={text.tableTitle}>
          <DataTable
            columns={[text.colDhikr, text.colPeriod, text.colTrend, text.colGoal, text.colAll]}
            rows={report.perDhikr.map((d) => ({
              key: d.dhikrId,
              cells: [
                <span className="font-dhikr text-dhikr font-bold">{d.displayName}</span>,
                <span className="whitespace-nowrap">
                  <strong>{d.periodCount.toLocaleString('en-US')}</strong>{' '}
                  <span className="text-ink-2">({Math.round(d.sharePercent)}%)</span>
                </span>,
                <TrendBars label={`${d.displayName}: ${d.series.join('، ')}`} values={d.series} />,
                d.goalDays > 0 ? text.goalDays(d.completedDays, d.goalDays) : <span className="text-ink-2">{text.noGoal}</span>,
                d.allTimeCount.toLocaleString('en-US'),
              ],
            }))}
          />
        </Card>
      )}
    </>
  );
}
