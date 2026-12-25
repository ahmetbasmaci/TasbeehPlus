import { useEffect, useRef, useState } from 'react';
import { RotateCcw } from 'lucide-react';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';
import { isLive, ListenButton, LiveLevel } from './ListenControl';
import { Button, Dialog } from './ui';

const text = APP_STRINGS.micTest;
const QUIET_PEAK = 0.12;

function verdict(counted: number, rejected: number, peak: number): string {
  if (counted > UI_LIMITS.MIC_TEST_REPEATS) return text.more;
  if (counted === UI_LIMITS.MIC_TEST_REPEATS) return text.perfect;
  if (rejected > 0) return text.rejected;
  return peak < QUIET_PEAK ? text.quiet : text.fewer;
}

/** Say a dhikr ten times and see how many arrive, with one piece of advice at the end. */
export function MicTest({ onClose }: { onClose: () => void }) {
  const live = useTasbeehStore((s) => isLive(s.status));
  const level = useTasbeehStore((s) => s.audioLevel);
  const feed = useTasbeehStore((s) => s.liveFeed);
  // Everything newer than this event belongs to the test.
  const [before, setBefore] = useState(() => feed[0]);
  const [finished, setFinished] = useState<string | null>(null);
  const peak = useRef(0);
  useEffect(() => {
    peak.current = Math.max(peak.current, level);
  }, [level]);

  const start = before ? feed.indexOf(before) : -1;
  const events = start < 0 ? feed : feed.slice(0, start);
  const counted = events.reduce((sum, ev) => sum + ev.hits.reduce((n, h) => n + h.count, 0), 0);
  const rejected = events.filter((ev) => !ev.speakerAccepted).length;

  const restart = () => {
    peak.current = 0;
    setBefore(feed[0]);
    setFinished(null);
  };

  return (
    <Dialog title={text.title} onClose={onClose}>
      <div className="flex flex-col items-center gap-4 text-center">
        <p className="text-body text-ink-2">{text.intro}</p>
        <LiveLevel />
        <p className="text-count font-bold text-ink tabular-nums" role="status">
          {counted}
        </p>
        <p className="text-body text-ink-2">
          {text.counted} {APP_STRINGS.today.ofTarget(UI_LIMITS.MIC_TEST_REPEATS)}
        </p>
        {finished && <p className="text-title font-semibold text-ink">{finished}</p>}
        {!live && <p className="text-body text-ink-2">{text.pausedNote}</p>}
        {!live ? (
          <ListenButton />
        ) : finished ? (
          <Button icon={RotateCcw} onClick={restart}>
            {text.again}
          </Button>
        ) : (
          <Button variant="primary" onClick={() => setFinished(verdict(counted, rejected, peak.current))}>
            {text.finish}
          </Button>
        )}
        <p className="text-caption text-ink-3">{text.counts}</p>
      </div>
    </Dialog>
  );
}
