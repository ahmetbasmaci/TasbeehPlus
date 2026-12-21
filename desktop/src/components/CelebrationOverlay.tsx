import { useEffect, useRef } from 'react';
import { CheckCircle2 } from 'lucide-react';
import { APP_STRINGS } from '../constants/strings';
import type { CelebrationPayload } from '../types/models';

interface CelebrationOverlayProps {
  payload: CelebrationPayload;
  onClose: () => void;
}

export function CelebrationOverlay({ payload, onClose }: CelebrationOverlayProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    canvas.width = window.innerWidth;
    canvas.height = window.innerHeight;

    const palette = ['#10b981', '#34d399', '#d4a853', '#f3c872', '#ecf3f0'];
    const particles = Array.from({ length: 90 }, () => {
      const angle = Math.random() * Math.PI * 2;
      const speed = 2.5 + Math.random() * 7.5;
      return {
        x: canvas.width / 2,
        y: canvas.height / 2,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * speed - 2.2,
        radius: 2.2 + Math.random() * 3.2,
        color: palette[Math.floor(Math.random() * palette.length)],
        life: 1,
      };
    });

    let rafId = 0;
    const tick = () => {
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      let alive = false;
      for (const p of particles) {
        p.x += p.vx;
        p.y += p.vy;
        p.vy += 0.14;
        p.vx *= 0.99;
        p.life -= 0.011;
        if (p.life > 0) {
          alive = true;
          ctx.globalAlpha = p.life;
          ctx.fillStyle = p.color;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.radius, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      if (alive) {
        rafId = requestAnimationFrame(tick);
      }
    };
    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, []);

  const body = APP_STRINGS.celebration.bodyTemplate
    .replace('{dhikr}', payload.dhikrName)
    .replace('{target}', String(payload.dailyTarget));

  return (
    <div
      role="dialog"
      aria-modal="true"
      className="fixed inset-0 z-50 bg-[#05080a]/80 flex items-center justify-center p-4"
      onClick={onClose}
    >
      <canvas ref={canvasRef} className="fixed inset-0 pointer-events-none" aria-hidden="true" />
      <div
        className="relative max-w-md w-full p-7 rounded-2xl bg-[#10171c] border border-[#d4a853]/45 shadow-2xl text-center space-y-4"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="w-14 h-14 mx-auto rounded-full bg-[#d4a853]/15 border border-[#d4a853]/35 flex items-center justify-center text-[#f3c872]">
          <CheckCircle2 className="w-7 h-7" strokeWidth={1.8} />
        </div>
        <h2 className="text-2xl font-bold text-[#f3c872]">{APP_STRINGS.celebration.title}</h2>
        <p className="text-sm text-[#ecf3f0] leading-relaxed">{body}</p>
        <button
          type="button"
          onClick={onClose}
          className="mt-2 inline-flex items-center justify-center px-6 py-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-sm font-semibold transition-colors cursor-pointer"
        >
          {APP_STRINGS.actions.alhamdulillahClose}
        </button>
      </div>
    </div>
  );
}
