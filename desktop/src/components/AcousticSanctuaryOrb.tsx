import { useEffect, useRef } from 'react';
import { APP_STRINGS } from '../constants/strings';

interface AcousticSanctuaryOrbProps {
  todayTotal: number;
  audioLevel: number;
  isListening: boolean;
  isPaused: boolean;
  pulseId: number;
}

export function AcousticSanctuaryOrb({
  todayTotal,
  audioLevel,
  isListening,
  isPaused,
  pulseId,
}: AcousticSanctuaryOrbProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const levelRef = useRef(audioLevel);
  const activeRef = useRef(isListening && !isPaused);
  const boostRef = useRef(0);

  useEffect(() => {
    levelRef.current = audioLevel;
  }, [audioLevel]);

  useEffect(() => {
    activeRef.current = isListening && !isPaused;
  }, [isListening, isPaused]);

  useEffect(() => {
    if (pulseId > 0) {
      boostRef.current = 1;
    }
  }, [pulseId]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    let rafId = 0;
    let phase = 0;
    let smoothAmp = 0.08;

    const render = () => {
      const dpr = window.devicePixelRatio || 1;
      const size = 148;
      if (canvas.width !== size * dpr) {
        canvas.width = size * dpr;
        canvas.height = size * dpr;
        ctx.scale(dpr, dpr);
      }

      ctx.clearRect(0, 0, size, size);

      const active = activeRef.current;
      const targetAmp = active ? Math.max(0.14, levelRef.current * 1.15) + boostRef.current * 0.45 : 0.05;
      smoothAmp += (targetAmp - smoothAmp) * 0.16;
      boostRef.current *= 0.91;

      const cx = size / 2;
      const cy = size / 2;
      const baseRadius = 52;

      // Outer faint guide circle
      ctx.beginPath();
      ctx.arc(cx, cy, baseRadius + 10, 0, Math.PI * 2);
      ctx.strokeStyle = active ? 'rgba(16, 185, 129, 0.14)' : 'rgba(156, 179, 170, 0.10)';
      ctx.lineWidth = 1;
      ctx.stroke();

      // Organic live acoustic wave ring
      ctx.beginPath();
      const steps = 84;
      for (let i = 0; i <= steps; i++) {
        const angle = (i / steps) * Math.PI * 2;
        const primaryWave = Math.sin(angle * 6 + phase) * smoothAmp * 9.5;
        const secondaryWave = Math.cos(angle * 3 - phase * 1.4) * smoothAmp * 4.5;
        const r = baseRadius + primaryWave + secondaryWave;
        const x = cx + Math.cos(angle) * r;
        const y = cy + Math.sin(angle) * r;
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.closePath();

      ctx.strokeStyle = active ? '#10b981' : isPaused ? '#d4a853' : '#6c857c';
      ctx.lineWidth = 2.2;
      ctx.stroke();
      ctx.fillStyle = active
        ? 'rgba(16, 185, 129, 0.09)'
        : isPaused
          ? 'rgba(212, 168, 83, 0.07)'
          : 'rgba(108, 133, 124, 0.05)';
      ctx.fill();

      phase += active ? 0.065 + smoothAmp * 0.04 : 0.014;
      rafId = requestAnimationFrame(render);
    };

    rafId = requestAnimationFrame(render);
    return () => cancelAnimationFrame(rafId);
  }, [isPaused]);

  return (
    <div className="relative flex-shrink-0 w-[148px] h-[148px] flex items-center justify-center">
      {pulseId > 0 && (
        <div
          key={pulseId}
          className="animate-sanctuary-ripple absolute inset-2 rounded-full border-2 border-emerald-400/50 pointer-events-none"
        />
      )}
      <canvas ref={canvasRef} className="w-[148px] h-[148px]" aria-hidden="true" />
      <div className="absolute inset-0 flex flex-col items-center justify-center pointer-events-none">
        <span
          key={`cnt-${todayTotal}`}
          className="animate-count-pulse text-3xl font-bold tabular-nums text-[#ecf3f0] leading-none"
        >
          {todayTotal}
        </span>
        <span className="text-xs text-[#9cb3aa] mt-1.5">{APP_STRINGS.sanctuary.todayLabel}</span>
      </div>
    </div>
  );
}
