import { BookOpen } from 'lucide-react';
import { APP_STRINGS } from '../constants/strings';
import type { DhikrVirtue } from '../types/models';
import { Badge, Dialog } from './ui';

const text = APP_STRINGS.virtue;

interface VirtueDialogProps {
  dhikrName: string;
  virtue: DhikrVirtue;
  onClose: () => void;
}

export function VirtueDialog({ dhikrName, virtue, onClose }: VirtueDialogProps) {
  return (
    <Dialog title={text.title} onClose={onClose}>
      <div className="space-y-4">
        <p className="font-dhikr text-dhikr font-bold text-balance text-ink">{dhikrName}</p>
        <p className="text-body text-ink-2">{virtue.summary}</p>
        <div className="space-y-2 rounded-card border border-line bg-sunken p-4">
          <p className="text-caption font-semibold text-ink-3">{text.hadith}</p>
          <p className="text-body text-ink">{virtue.hadith}</p>
        </div>
        <div className="flex items-center gap-2">
          <span className="text-caption font-semibold text-ink-3">{text.source}:</span>
          <Badge icon={BookOpen}>{virtue.source}</Badge>
        </div>
      </div>
    </Dialog>
  );
}
