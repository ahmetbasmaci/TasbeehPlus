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
  Slider,
  StatTile,
  StepDots,
  Switch,
  TextField,
  Toast,
  TrendBars,
} from '../components/ui';
import { APP_STRINGS } from '../constants/strings';
import { setTheme, useTheme } from '../services/theme';

const WEEK = [40, 120, 0, 310, 95, 220, 180].map((count, i) => ({ key: String(i), label: `0${i + 1}/01`, count }));

const DAYS = Array.from({ length: 21 }, (_, i) => {
  const day = String(i + 1).padStart(2, '0');
  return { key: `2026-01-${day}`, label: `${day}/01`, count: (i * 137) % 430 };
});

/** Every component of the design system in one place (address: /design). See DESIGN.md. */
export function DesignPage() {
  const theme = useTheme();
  const [flipped, setFlipped] = useState(false);
  const [on, setOn] = useState(true);
  const [toast, setToast] = useState(0);
  const [dialog, setDialog] = useState(false);
  return (
    <>
      <PageHeader
        title="نظام التصميم"
        hint="كل المكوّنات، للمراجعة في المظهرين."
        action={
          <Segmented
            label="المظهر"
            value={theme}
            options={[
              { value: 'dark', label: 'داكن' },
              { value: 'light', label: 'فاتح' },
            ]}
            onChange={setTheme}
          />
        }
      />
      <Card title="الأزرار">
        <div className="flex flex-wrap items-center gap-3">
          <Button variant="primary" icon={Plus}>أساسي</Button>
          <Button>ثانوي</Button>
          <Button variant="quiet">هادئ</Button>
          <Button variant="danger">حذف</Button>
          <Button size="sm">صغير</Button>
          <ButtonLink href="/design">رابط</ButtonLink>
          <ButtonLink size="lg" href="/design">رابط كبير</ButtonLink>
          <SectionTitle>عنوان قسم</SectionTitle>
          <Button disabled>معطّل</Button>
          <IconButton icon={Pencil} label="تعديل" />
          <IconButton icon={Trash2} tone="danger" label="حذف" />
        </div>
      </Card>
      <Card title="الحالات">
        <div className="flex flex-wrap items-center gap-3">
          <Badge>عادي</Badge>
          <Badge tone="accent" icon={Check}>نشط</Badge>
          <Badge tone="done" icon={Check}>مكتمل</Badge>
          <Badge tone="danger">خطأ</Badge>
          <LevelMeter level={0.7} live />
          <LevelMeter level={0} live={false} />
        </div>
        <div className="mt-4 space-y-3">
          <Alert action={<Button size="sm" variant="danger">إغلاق</Button>}>رسالة خطأ تبقى حتى تُغلق</Alert>
          {[8, 30, 50, 75, 95, 100].map((value) => (
            <ProgressBar key={value} value={value} target={100} label={`${value}%`} />
          ))}
          <ProgressBar plain value={40} target={100} label="قياس عادي" />
          <StepDots label="خطوات" step={1} total={4} />
          <Notice title="نسخة جديدة جاهزة" hint="خبر هادئ ينتظر ضغطة" action={<Button size="sm">حدّث الآن</Button>} />
          <Button size="sm" onClick={() => setToast(Date.now())}>أظهر الإشعار</Button>
          <Button size="sm" onClick={() => setDialog(true)}>افتح النافذة</Button>
        </div>
      </Card>
      <div className="grid gap-4 lg:grid-cols-2">
        {[37, 100].map((value) => (
          <Card key={value} title={value === 100 ? 'السبحة، مكتملة' : 'السبحة'} className="flex flex-col items-center">
            <BeadRing value={value} target={100} level={0.4} live>
              <p className="text-count font-bold text-ink tabular-nums">{value}</p>
            </BeadRing>
          </Card>
        ))}
      </div>
      <Card title="الحقول">
        <div className="grid gap-4 lg:grid-cols-2">
          <TextField label="حقل" placeholder="مثال" />
          <TextField label="حقل فيه خطأ" error="اكتب القيمة" defaultValue="..." />
          <TextField dhikr label="ذكر" defaultValue="سبحان الله وبحمده" />
          <SelectField label="قائمة">
            <option>خيار</option>
          </SelectField>
        </div>
        <div className="mt-6">
          <SettingRow title="مفتاح" hint="سطر إعداد">
            <Switch label="مفتاح" checked={on} onChange={setOn} />
          </SettingRow>
          <SettingRow title="منزلق">
            <Slider label="منزلق" value={50} min={0} max={100} step={1} format={(v) => `${v}%`} onChange={() => {}} />
          </SettingRow>
        </div>
      </Card>
      <Card title="الأرقام">
        <div className="mb-4 grid grid-cols-2 gap-4">
          <StatTile label="أيام متتالية" value={12} unit="يوم" />
          <StatTile label="المجموع" value={14250} note="أكثر بـ 12% من المدة التي قبلها" />
        </div>
        <BarChart label="مثال" data={WEEK} />
        <GrowthChart label="مثال تراكمي" data={WEEK} />
        <DayCalendar label="مثال تقويم" weekdays={APP_STRINGS.stats.weekdays} data={DAYS} />
        <TrendBars label="مثال صغير" values={WEEK.map((d) => d.count)} />
        <DataTable columns={['الذكر', 'العدد']} rows={[{ key: 1, cells: ['لا إله إلا الله', 100] }]} />
      </Card>
      <Card title="القوائم">
        <Button size="sm" onClick={() => setFlipped(!flipped)}>بدّل الترتيب</Button>
        <ReorderList visibleRows={3} rows={(flipped ? [4, 3, 2, 1] : [1, 2, 3, 4]).map((key) => ({ key, content: `سطر ${key}` }))} />
        <SelectRow selected onSelect={() => {}}>سطر مختار</SelectRow>
        <SelectRow selected={false} onSelect={() => {}}>سطر</SelectRow>
        <EmptyState icon={BookOpenCheck} text="حالة فارغة" />
      </Card>
      <Disclosure title="قسم مطوي" hint="يُفتح عند الحاجة">محتوى</Disclosure>
      <div className="grid gap-4 lg:grid-cols-3">
        {(['emerald', 'gold', 'obsidian'] as const).map((tint) => (
          <HudFrame key={tint} tint={tint} opacity={0.85} zoom={1} flash={tint === 'emerald'}>
            العدّاد العائم
          </HudFrame>
        ))}
      </div>
      {toast > 0 && <Toast id={toast} text="حُذف الذكر" durationMs={5000} actionLabel="تراجع" onAction={() => setToast(0)} onClose={() => setToast(0)} />}
      {dialog && <Dialog title="نافذة" onClose={() => setDialog(false)}>محتوى النافذة</Dialog>}
    </>
  );
}
