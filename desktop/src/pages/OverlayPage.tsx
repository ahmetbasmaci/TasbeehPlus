import { useCallback, useEffect, useState } from 'react';
import { CelebrationCard, ReminderCard } from '../components/WirdCards';
import { TAURI_EVENTS } from '../constants/config';
import { subscribeEvents, tauriBridge } from '../services/tauriBridge';
import { useTransparentWindow } from '../services/useTransparentWindow';
import type { OverlayItem } from '../types/models';

/** Desktop pop-up window; pulls pending item on mount to prevent any race with WebView2 creation. */
export function OverlayPage() {
  const [shown, setShown] = useState<OverlayItem | null>(null);
  useTransparentWindow();

  useEffect(() => {
    void tauriBridge.getPendingOverlay().then((item) => {
      if (item) setShown(item);
    });
    return subscribeEvents([
      () => tauriBridge.onEvent<OverlayItem>(TAURI_EVENTS.OVERLAY_ITEM, setShown),
    ]);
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
