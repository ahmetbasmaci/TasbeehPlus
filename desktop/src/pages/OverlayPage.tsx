import { useCallback, useEffect, useState } from 'react';
import { CelebrationCard, ReminderCard } from '../components/WirdCards';
import { TAURI_EVENTS } from '../constants/config';
import { tauriBridge } from '../services/tauriBridge';
import { useTransparentWindow } from '../services/useTransparentWindow';
import type { CelebrationPayload, ReminderPayload } from '../types/models';

type Shown =
  | { kind: 'reminder'; id: number; data: ReminderPayload }
  | { kind: 'celebration'; id: number; data: CelebrationPayload };

/** Desktop pop-up window; works while the main window is closed. */
export function OverlayPage() {
  const [shown, setShown] = useState<Shown | null>(null);
  useTransparentWindow();

  useEffect(() => {
    const subs = Promise.all([
      tauriBridge.onEvent<ReminderPayload>(TAURI_EVENTS.OVERLAY_REMINDER, (data) =>
        setShown({ kind: 'reminder', id: Date.now(), data }),
      ),
      tauriBridge.onEvent<CelebrationPayload>(TAURI_EVENTS.OVERLAY_CELEBRATION, (data) =>
        setShown({ kind: 'celebration', id: Date.now(), data }),
      ),
    ]);
    return () => void subs.then((fns) => fns.forEach((off) => off()));
  }, []);

  const close = useCallback(() => {
    setShown(null);
    void tauriBridge.hideOverlay();
  }, []);

  if (!shown) return null;
  return (
    <div className="flex h-full items-center justify-center p-3">
      {shown.kind === 'reminder' ? (
        <ReminderCard key={shown.id} payload={shown.data} onClose={close} fill />
      ) : (
        <CelebrationCard key={shown.id} payload={shown.data} onClose={close} fill />
      )}
    </div>
  );
}
