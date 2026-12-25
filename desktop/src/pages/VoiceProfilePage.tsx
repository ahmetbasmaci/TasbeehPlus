import { useState } from 'react';
import { Check, Headphones, Mic, Trash2 } from 'lucide-react';
import { Badge, Button, Card, Dialog, PageHeader, ProgressBar } from '../components/ui';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';

const text = APP_STRINGS.voice;
type Mode = 'normal' | 'whisper';

export function VoiceProfilePage() {
  const status = useTasbeehStore((s) => s.status);
  const isEnrolling = useTasbeehStore((s) => s.isEnrolling);
  const progress = useTasbeehStore((s) => s.enrollProgress);
  const { startVoiceEnrollment, clearVoiceProfile, showNotice } = useTasbeehStore.getState();
  const [mode, setMode] = useState<Mode>('normal');
  const [confirming, setConfirming] = useState(false);

  const record = (next: Mode) => {
    setMode(next);
    startVoiceEnrollment(next)
      .then(() => showNotice(text.saved))
      .catch(() => {
        // The store already shows the reason.
      });
  };

  const step = (id: Mode, title: string, hint: string, enabled: boolean) => (
    <Card title={title} hint={hint}>
      {isEnrolling && mode === id ? (
        <div className="space-y-2" role="status">
          <p className="text-body font-semibold text-accent">{text.recording}</p>
          <ProgressBar plain value={progress} target={1} label={text.recording} />
        </div>
      ) : (
        <Button
          variant={id === 'normal' && !status.hasVoiceProfile ? 'primary' : 'secondary'}
          icon={id === 'normal' ? Mic : Headphones}
          disabled={!enabled || isEnrolling || !status.modelsReady}
          onClick={() => record(id)}
        >
          {text.record}
        </Button>
      )}
    </Card>
  );

  return (
    <>
      <PageHeader
        title={text.title}
        hint={text.hint}
        action={
          <Badge tone={status.hasVoiceProfile ? 'accent' : 'neutral'} icon={status.hasVoiceProfile ? Check : undefined}>
            {status.hasVoiceProfile ? text.enrolled : text.notEnrolled}
          </Badge>
        }
      />
      <Card>
        <p className="text-body text-ink-2">{text.readAloud}</p>
        <p className="mt-2 font-dhikr text-dhikr-lg text-balance text-ink">{text.sample}</p>
      </Card>
      <div className="grid gap-4 lg:grid-cols-2">
        {step('normal', text.normalTitle, text.normalHint, true)}
        {step('whisper', text.whisperTitle, text.whisperHint, status.hasVoiceProfile)}
      </div>
      {status.hasVoiceProfile && (
        <div>
          <Button variant="danger" icon={Trash2} disabled={isEnrolling} onClick={() => setConfirming(true)}>
            {text.clear}
          </Button>
        </div>
      )}
      {confirming && (
        <Dialog title={text.clear} onClose={() => setConfirming(false)}>
          <p className="mb-5 text-body text-ink-2">{text.clearQuestion}</p>
          <Button
            variant="danger"
            icon={Trash2}
            onClick={() => {
              setConfirming(false);
              void clearVoiceProfile().then(() => showNotice(text.cleared));
            }}
          >
            {text.clearConfirm}
          </Button>
        </Dialog>
      )}
    </>
  );
}
