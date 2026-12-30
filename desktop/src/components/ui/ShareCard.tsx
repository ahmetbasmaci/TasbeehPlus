import { useEffect, useRef } from 'react';
import { Download } from 'lucide-react';
import { APP_STRINGS } from '../../constants/strings';
import { Button } from './Button';

interface ShareCardProps {
  totalCount: number;
  streakDays: number;
  topDhikr: string | null;
  onSavePng: (bytes: number[]) => void;
}

/** Renders an offline PNG impact card locally on a canvas, reading live CSS design tokens. */
export function ShareCard({ totalCount, streakDays, topDhikr, onSavePng }: ShareCardProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;

    const w = 1080;
    const h = 600;
    canvas.width = w;
    canvas.height = h;
    const style = getComputedStyle(canvas);
    const canvasBg = style.getPropertyValue('--canvas').trim();
    const surfaceBg = style.getPropertyValue('--surface').trim();
    const lineCol = style.getPropertyValue('--line').trim();
    const inkCol = style.getPropertyValue('--ink').trim();
    const ink2Col = style.getPropertyValue('--ink-2').trim();
    const accentCol = style.getPropertyValue('--accent').trim();
    const doneCol = style.getPropertyValue('--done').trim();

    ctx.fillStyle = canvasBg;
    ctx.fillRect(0, 0, w, h);

    ctx.fillStyle = surfaceBg;
    ctx.strokeStyle = lineCol;
    ctx.lineWidth = 3;
    ctx.beginPath();
    ctx.roundRect(48, 48, w - 96, h - 96, 32);
    ctx.fill();
    ctx.stroke();

    // Decorative 33-bead arc on the left
    const cx = 210;
    const cy = h / 2;
    const r = 112;
    for (let i = 0; i < 33; i++) {
      const a = -Math.PI / 2 + (i / 33) * Math.PI * 2;
      ctx.fillStyle = i < 25 ? accentCol : doneCol;
      ctx.beginPath();
      ctx.arc(cx + Math.cos(a) * r, cy + Math.sin(a) * r, i % 3 === 0 ? 7 : 5, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.fillStyle = inkCol;
    ctx.textAlign = 'center';
    ctx.font = 'bold 48px "IBM Plex Sans Arabic", sans-serif';
    ctx.fillText(totalCount.toLocaleString('en-US'), cx, cy + 8);
    ctx.fillStyle = ink2Col;
    ctx.font = '20px "IBM Plex Sans Arabic", sans-serif';
    ctx.fillText(APP_STRINGS.stats.shareTotal, cx, cy + 44);

    // Right column text
    ctx.textAlign = 'right';
    const rx = w - 108;
    ctx.fillStyle = accentCol;
    ctx.font = 'bold 34px "Amiri", serif';
    ctx.fillText(APP_STRINGS.appTitle, rx, 148);

    ctx.fillStyle = inkCol;
    ctx.font = 'bold 44px "IBM Plex Sans Arabic", sans-serif';
    ctx.fillText(`${streakDays.toLocaleString('en-US')} ${APP_STRINGS.stats.streakUnit}`, rx, 260);
    ctx.fillStyle = ink2Col;
    ctx.font = '24px "IBM Plex Sans Arabic", sans-serif';
    ctx.fillText(APP_STRINGS.stats.shareStreak, rx, 298);

    if (topDhikr) {
      ctx.fillStyle = ink2Col;
      ctx.font = '22px "IBM Plex Sans Arabic", sans-serif';
      ctx.fillText(APP_STRINGS.stats.shareTopDhikr, rx, 376);
      ctx.fillStyle = inkCol;
      ctx.font = 'bold 32px "Amiri", serif';
      const clipped = topDhikr.length > 42 ? `${topDhikr.slice(0, 41)}…` : topDhikr;
      ctx.fillText(clipped, rx, 424);
    }

    ctx.fillStyle = ink2Col;
    ctx.font = '20px "IBM Plex Sans Arabic", sans-serif';
    ctx.fillText(APP_STRINGS.stats.shareBrand, rx, 502);
  }, [totalCount, streakDays, topDhikr]);

  const handleSave = () => {
    canvasRef.current?.toBlob((blob) => {
      if (!blob) return;
      void blob.arrayBuffer().then((buf) => onSavePng(Array.from(new Uint8Array(buf))));
    }, 'image/png');
  };

  return (
    <div className="space-y-4">
      <canvas ref={canvasRef} className="h-auto w-full rounded-card border border-line" aria-label={APP_STRINGS.stats.shareTitle} />
      <Button variant="primary" icon={Download} onClick={handleSave}>
        {APP_STRINGS.stats.shareSave}
      </Button>
    </div>
  );
}
