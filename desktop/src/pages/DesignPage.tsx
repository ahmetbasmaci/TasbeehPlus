import { useState } from 'react';
import { BookOpenCheck, Check, Pencil, Plus, Trash2 } from 'lucide-react';
import {
  Alert,
  Badge,
  BarChart,
  BeadRing,
  Button,
  ButtonLink,
  Card,
  DataTable,
  DayCalendar,
  Dialog,
  Disclosure,
  EmptyState,
  GrowthChart,
  HudFrame,
  IconButton,
  LevelMeter,
  Notice,
  PageHeader,
  ProgressBar,
  ReorderList,
  Segmented,
  SelectField,
  SectionTitle,
  SelectRow,
  SettingRow,
  ShareCard,
  Skeleton,
  Slider,
  StatTile,
  StepDots,
  Switch,
  TextField,
  Toast,
  TrendBars,
} from '../components/ui';
import { APP_STRINGS } from '../constants/strings';
import { setPalette, setTheme, usePalette, useTheme } from '../services/theme';

const text = APP_STRINGS.design;
const WEEK = [40, 120, 0, 310, 95, 220, 180].map((count, i) => ({ key: String(i), label: `0${i + 1}/01`, count }));
const DAYS = Array.from({ length: 21 }, (_, i) => {
  const day = String(i + 1).padStart(2, '0');
  return { key: `2026-01-${day}`, label: `${day}/01`, count: (i * 137) % 430 };
});

/** Every component of the design system in one place (address: /design). See DESIGN.md. */
export function DesignPage() {
  const theme = useTheme();
  const palette = usePalette();
  const [flipped, setFlipped] = useState(false);
  const [on, setOn] = useState(true);
  const [toast, setToast] = useState(0);
  const [dialog, setDialog] = useState(false);
  return (
    <>
      <PageHeader
        title={text.title}
        hint={text.hint}
        action={
          <div className="flex flex-wrap gap-2">
            <Segmented
              label={text.theme}
              value={theme}
              options={[
                { value: 'dark', label: text.themeDark },
                { value: 'light', label: text.themeLight },
                { value: 'system', label: text.themeSystem },
              ]}
              onChange={setTheme}
            />
            <Segmented
              label={text.palette}
              value={palette}
              options={[
                { value: 'slate', label: text.paletteSlate },
                { value: 'warm', label: text.paletteWarm },
                { value: 'emerald', label: text.paletteEmerald },
              ]}
              onChange={setPalette}
            />
          </div>
        }
      />
      <Card title={text.buttons}>
        <div className="flex flex-wrap items-center gap-3">
          <Button variant="primary" icon={Plus}>{text.primary}</Button>
          <Button>{text.secondary}</Button>
          <Button variant="quiet">{text.quiet}</Button>
          <Button variant="danger">{text.danger}</Button>
          <Button size="sm">{text.small}</Button>
          <ButtonLink href="/design">{text.link}</ButtonLink>
          <ButtonLink size="lg" href="/design">{text.linkLarge}</ButtonLink>
          <SectionTitle>{text.sectionTitle}</SectionTitle>
          <Button disabled>{text.disabled}</Button>
          <IconButton icon={Pencil} label={text.edit} />
          <IconButton icon={Trash2} tone="danger" label={text.danger} />
        </div>
      </Card>
      <Card title={text.states}>
        <div className="flex flex-wrap items-center gap-3">
          <Badge>{text.neutral}</Badge>
          <Badge tone="accent" icon={Check}>{text.active}</Badge>
          <Badge tone="done" icon={Check}>{text.done}</Badge>
          <Badge tone="danger">{text.error}</Badge>
          <LevelMeter level={0.7} live />
          <LevelMeter level={0} live={false} />
        </div>
        <div className="mt-4 space-y-3">
          <Alert action={<Button size="sm" variant="danger">{APP_STRINGS.actions.close}</Button>}>{text.alertSample}</Alert>
          {[8, 30, 50, 75, 95, 100].map((value) => (
            <ProgressBar key={value} value={value} target={100} label={`${value}%`} />
          ))}
          <ProgressBar plain value={40} target={100} label={text.plainBar} />
          <StepDots label={text.steps} step={1} total={4} />
          <Notice title={text.noticeTitle} hint={text.noticeHint} action={<Button size="sm">{text.noticeAction}</Button>} />
          <Skeleton rows={2} />
          <div className="flex gap-2">
            <Button size="sm" onClick={() => setToast(Date.now())}>{text.showToast}</Button>
            <Button size="sm" onClick={() => setDialog(true)}>{text.openDialog}</Button>
          </div>
        </div>
      </Card>
      <div className="grid gap-4 lg:grid-cols-2">
        {[37, 100].map((value) => (
          <Card key={value} title={value === 100 ? text.ringDoneTitle : text.ringTitle} className="flex flex-col items-center">
            <BeadRing value={value} target={100} level={0.4} live>
              <p className="text-count font-bold text-ink tabular-nums">{value}</p>
            </BeadRing>
          </Card>
        ))}
      </div>
      <Card title={text.fields}>
        <div className="grid gap-4 lg:grid-cols-2">
          <TextField label={text.field} placeholder={text.placeholder} />
          <TextField label={text.fieldError} error={text.fieldErrorMsg} defaultValue="..." />
          <TextField dhikr label={text.dhikrField} defaultValue={text.dhikrSample} />
          <SelectField label={text.select}>
            <option>{text.option}</option>
          </SelectField>
        </div>
        <div className="mt-6">
          <SettingRow title={text.switch} hint={text.switchHint}>
            <Switch label={text.switch} checked={on} onChange={setOn} />
          </SettingRow>
          <SettingRow title={text.slider}>
            <Slider label={text.slider} value={50} min={0} max={100} step={1} format={(v) => `${v}%`} onChange={() => {}} />
          </SettingRow>
        </div>
      </Card>
      <Card title={text.numbers}>
        <div className="mb-4 grid grid-cols-2 gap-4">
          <StatTile label={text.streakLabel} value={12} unit={text.streakUnit} />
          <StatTile label={text.totalLabel} value={14250} note={text.totalNote} />
        </div>
        <BarChart label={text.chartSample} data={WEEK} />
        <GrowthChart label={text.growthSample} data={WEEK} />
        <DayCalendar label={text.calendarSample} weekdays={APP_STRINGS.stats.weekdays} data={DAYS} />
        <TrendBars label={text.trendSample} values={WEEK.map((d) => d.count)} />
        <DataTable columns={[text.colDhikr, text.colCount]} rows={[{ key: 1, cells: [text.sampleTahlil, 100] }]} />
      </Card>
      <Card title={text.sharePreview}>
        <ShareCard totalCount={14250} streakDays={12} topDhikr={text.dhikrSample} onSavePng={() => {}} />
      </Card>
      <Card title={text.lists}>
        <Button size="sm" onClick={() => setFlipped(!flipped)}>{text.flipOrder}</Button>
        <ReorderList visibleRows={3} rows={(flipped ? [4, 3, 2, 1] : [1, 2, 3, 4]).map((key) => ({ key, content: text.row(key) }))} />
        <SelectRow selected onSelect={() => {}}>{text.selectedRow}</SelectRow>
        <SelectRow selected={false} onSelect={() => {}}>{text.normalRow}</SelectRow>
        <EmptyState icon={BookOpenCheck} text={text.empty} />
      </Card>
      <Disclosure title={text.disclosure} hint={text.disclosureHint}>{text.disclosureBody}</Disclosure>
      <div className="grid gap-4 lg:grid-cols-3">
        {(['emerald', 'gold', 'obsidian'] as const).map((tint) => (
          <HudFrame key={tint} tint={tint} opacity={0.88} zoom={1} flash={tint === 'emerald'}>
            {text.hudSample}
          </HudFrame>
        ))}
      </div>
      {toast > 0 && <Toast id={toast} text={text.toastSample} durationMs={5000} actionLabel={text.undo} onAction={() => setToast(0)} onClose={() => setToast(0)} />}
      {dialog && <Dialog title={text.dialogTitle} onClose={() => setDialog(false)}>{text.dialogBody}</Dialog>}
    </>
  );
}
