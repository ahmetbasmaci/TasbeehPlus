import { useEffect, useState } from 'react';
import { Calendar } from 'lucide-react';
import { APP_STRINGS } from '../constants/strings';
import { tauriBridge } from '../services/tauriBridge';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type { StatsPeriod, StatsReport } from '../types/models';

const PERIOD_OPTIONS: { id: StatsPeriod; label: string }[] = [
  { id: 'today', label: APP_STRINGS.stats.periodToday },
  { id: 'week', label: APP_STRINGS.stats.periodWeek },
  { id: 'month', label: APP_STRINGS.stats.periodMonth },
  { id: 'year', label: APP_STRINGS.stats.periodYear },
  { id: 'custom', label: APP_STRINGS.stats.periodCustom },
];

function formatLocalIsoDate(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

export function StatsPage() {
  const { snapshot } = useTasbeehStore();
  const [period, setPeriod] = useState<StatsPeriod>('week');
  const [startDate, setStartDate] = useState<string>(() => {
    const d = new Date();
    d.setDate(d.getDate() - 6);
    return formatLocalIsoDate(d);
  });
  const [endDate, setEndDate] = useState<string>(() => formatLocalIsoDate(new Date()));
  const [report, setReport] = useState<StatsReport | null>(null);
  const [loading, setLoading] = useState(false);

  // Re-fetch stats whenever period, custom date range, or live todayTotal changes!
  useEffect(() => {
    let active = true;
    setLoading(true);
    tauriBridge
      .getStatsReport(
        period,
        period === 'custom' ? startDate : null,
        period === 'custom' ? endDate : null,
      )
      .then((res) => {
        if (active) setReport(res);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [period, startDate, endDate, snapshot?.todayTotal]);

  const series = report?.series ?? [];
  const perDhikr = report?.perDhikr ?? [];
  const maxVal = Math.max(1, ...series.map((b) => b.count));

  // Keep labels clean when there are 24–30 bars by showing every 2nd/3rd label
  const labelStride = series.length > 20 ? 3 : series.length > 12 ? 2 : 1;

  return (
    <div className="space-y-6">
      {/* Period Selector & Custom Date Range Bar */}
      <section className="p-5 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div
            role="tablist"
            aria-label="فترة الإحصائيات"
            className="flex flex-wrap items-center gap-1.5 p-1 rounded-xl bg-[#090d10] border border-white/[0.07]"
          >
            {PERIOD_OPTIONS.map((opt) => {
              const active = period === opt.id;
              return (
                <button
                  key={opt.id}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => setPeriod(opt.id)}
                  className={`min-h-[38px] px-3.5 py-1.5 rounded-lg text-xs font-semibold transition-colors cursor-pointer ${
                    active
                      ? 'bg-emerald-600 text-white'
                      : 'text-[#9cb3aa] hover:text-[#ecf3f0] hover:bg-[#162026]'
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>

          <div className="flex items-center gap-4 text-xs tabular-nums">
            <div>
              <span className="text-[#9cb3aa]">{APP_STRINGS.stats.periodTotalLabel}: </span>
              <strong className="text-lg font-bold text-emerald-400">
                {report?.totalCount ?? 0}
              </strong>
            </div>
            {report && (
              <span className="text-[#9cb3aa] hidden sm:inline">
                {report.startDate} — {report.endDate}
              </span>
            )}
          </div>
        </div>

        {period === 'custom' && (
          <div className="flex flex-wrap items-end gap-4 pt-3 border-t border-white/[0.07]">
            <label className="space-y-1.5 text-xs">
              <span className="flex items-center gap-1.5 text-[#9cb3aa] font-medium">
                <Calendar className="w-3.5 h-3.5 text-emerald-400" />
                {APP_STRINGS.stats.fromDateLabel}
              </span>
              <input
                type="date"
                value={startDate}
                max={endDate}
                onChange={(e) => setStartDate(e.target.value)}
                className="px-3.5 py-2 rounded-xl bg-[#090d10] border border-white/[0.12] text-sm tabular-nums text-[#ecf3f0]"
              />
            </label>

            <label className="space-y-1.5 text-xs">
              <span className="flex items-center gap-1.5 text-[#9cb3aa] font-medium">
                <Calendar className="w-3.5 h-3.5 text-emerald-400" />
                {APP_STRINGS.stats.toDateLabel}
              </span>
              <input
                type="date"
                value={endDate}
                min={startDate}
                onChange={(e) => setEndDate(e.target.value)}
                className="px-3.5 py-2 rounded-xl bg-[#090d10] border border-white/[0.12] text-sm tabular-nums text-[#ecf3f0]"
              />
            </label>
          </div>
        )}
      </section>

      {/* Dynamic Activity Chart */}
      <section className="p-6 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-5">
        <div className="flex items-center justify-between">
          <h2 className="text-base font-bold text-[#ecf3f0]">
            {APP_STRINGS.stats.chartTitle} —{' '}
            {PERIOD_OPTIONS.find((p) => p.id === period)?.label}
          </h2>
          {loading && <span className="text-xs text-[#9cb3aa]">جاري التحديث...</span>}
        </div>

        <div className="h-52 flex items-end justify-between gap-1 sm:gap-1.5 pt-4 overflow-x-auto">
          {series.map((bucket, idx) => {
            const barH = bucket.count === 0 ? 4 : Math.max(10, Math.round((bucket.count / maxVal) * 144));
            const isPeak = bucket.count > 0 && bucket.count === maxVal;
            const showLabel = idx % labelStride === 0 || idx === series.length - 1;

            return (
              <div
                key={bucket.key}
                title={`${bucket.label}: ${bucket.count}`}
                className="flex-1 min-w-[14px] flex flex-col items-center gap-1.5 group"
              >
                <span
                  className={`text-[11px] tabular-nums transition-opacity ${
                    bucket.count > 0
                      ? 'text-[#ecf3f0] opacity-80 group-hover:opacity-100'
                      : 'text-transparent group-hover:text-[#6c857c]'
                  }`}
                >
                  {bucket.count}
                </span>
                <div
                  className={`w-full max-w-[26px] rounded-t-md transition-all duration-200 ${
                    bucket.count === 0
                      ? 'bg-white/[0.06]'
                      : isPeak
                        ? 'bg-[#d4a853]'
                        : 'bg-emerald-500/80 group-hover:bg-emerald-400'
                  }`}
                  style={{ height: `${barH}px` }}
                />
                <span className="text-[10px] tabular-nums text-[#9cb3aa] h-4 whitespace-nowrap">
                  {showLabel ? bucket.label : ''}
                </span>
              </div>
            );
          })}
        </div>
      </section>

      {/* Dynamic Per-Dhikr Breakdown Table */}
      <section className="p-6 rounded-2xl bg-[#10171c] border border-white/[0.08] space-y-4">
        <h2 className="text-base font-bold text-[#ecf3f0]">{APP_STRINGS.stats.tableTitle}</h2>

        {perDhikr.length === 0 ? (
          <p className="text-xs text-[#9cb3aa] py-6 text-center">
            {APP_STRINGS.stats.emptyPeriod}
          </p>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-right border-collapse text-sm">
              <thead>
                <tr className="border-b border-white/[0.08] text-xs text-[#9cb3aa]">
                  <th className="py-2.5 px-3 font-semibold">{APP_STRINGS.stats.colDhikr}</th>
                  <th className="py-2.5 px-3 text-center font-semibold">
                    {APP_STRINGS.stats.colPeriodCount}
                  </th>
                  <th className="py-2.5 px-3 font-semibold w-44">{APP_STRINGS.stats.colShare}</th>
                  <th className="py-2.5 px-3 text-center font-semibold">
                    {APP_STRINGS.stats.colAllTime}
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-white/[0.06]">
                {perDhikr.map((d) => (
                  <tr key={d.dhikrId} className="hover:bg-[#162026]/70 transition-colors">
                    <td className="py-3 px-3">
                      <div className="font-dhikr text-lg font-bold text-[#ecf3f0]">
                        {d.displayName}
                      </div>
                      <div className="text-xs text-[#9cb3aa]">
                        {d.isCustom ? APP_STRINGS.stats.badgeCustom : APP_STRINGS.stats.badgeBase}
                      </div>
                    </td>
                    <td className="py-3 px-3 text-center font-bold text-base tabular-nums text-emerald-400">
                      {d.periodCount}
                    </td>
                    <td className="py-3 px-3">
                      <div className="flex items-center gap-2.5">
                        <div className="flex-1 h-1.5 rounded-full bg-[#090d10] overflow-hidden">
                          <div
                            className="h-full rounded-full bg-emerald-500 transition-all duration-300"
                            style={{ width: `${Math.min(100, Math.round(d.sharePercent))}%` }}
                          />
                        </div>
                        <span className="text-xs tabular-nums text-[#9cb3aa] w-10 text-left">
                          {Math.round(d.sharePercent)}%
                        </span>
                      </div>
                    </td>
                    <td className="py-3 px-3 text-center font-bold tabular-nums text-[#f3c872]">
                      {d.allTimeCount}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}
