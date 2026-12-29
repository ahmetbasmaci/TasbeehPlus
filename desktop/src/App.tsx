import { useEffect } from 'react';
import { BrowserRouter, Navigate, Route, Routes, useLocation } from 'react-router-dom';
import { AppShell } from './components/AppShell';
import { APP_ROUTES, TAURI_EVENTS } from './constants/config';
import { DesignPage } from './pages/DesignPage';
import { HudPage } from './pages/HudPage';
import { OverlayPage } from './pages/OverlayPage';
import { TodayPage } from './pages/TodayPage';
import { SettingsPage } from './pages/SettingsPage';
import { StatsPage } from './pages/StatsPage';
import { VoiceProfilePage } from './pages/VoiceProfilePage';
import { WirdPage } from './pages/WirdPage';
import { tauriBridge } from './services/tauriBridge';
import { useTasbeehStore } from './store/useTasbeehStore';
import type {
  AppSettings,
  CelebrationPayload,
  DashboardSnapshot,
  PipelineStatus,
  RecognitionEvent,
  ReminderPayload,
  UpdateState,
} from './types/models';

function MainAppCoordinator() {
  const location = useLocation();
  const isStandaloneWindow =
    location.pathname === APP_ROUTES.OVERLAY || location.pathname === APP_ROUTES.HUD;

  const {
    hydrate,
    setAudioLevel,
    setStatus,
    setSettings,
    pushRecognition,
    triggerCelebration,
    showReminder,
    setEnrollProgress,
    setSnapshot,
    setUpdateReady,
    setUpdateState,
  } = useTasbeehStore.getState();

  useEffect(() => {
    if (isStandaloneWindow) return;

    void hydrate();

    const listenersPromise = Promise.all([
      tauriBridge.onEvent<number>(TAURI_EVENTS.AUDIO_LEVEL, setAudioLevel),
      tauriBridge.onEvent<PipelineStatus>(TAURI_EVENTS.PIPELINE_STATUS, setStatus),
      tauriBridge.onEvent<AppSettings>(TAURI_EVENTS.SETTINGS_UPDATED, setSettings),
      tauriBridge.onEvent<RecognitionEvent>(TAURI_EVENTS.SPEECH_PROCESSED, pushRecognition),
      tauriBridge.onEvent<CelebrationPayload>(TAURI_EVENTS.WIRD_CELEBRATION, triggerCelebration),
      tauriBridge.onEvent<ReminderPayload>(TAURI_EVENTS.REMINDER_TICK, showReminder),
      tauriBridge.onEvent<number>(TAURI_EVENTS.ENROLL_PROGRESS, setEnrollProgress),
      tauriBridge.onEvent<DashboardSnapshot>(TAURI_EVENTS.SNAPSHOT_UPDATED, setSnapshot),
      tauriBridge.onEvent<string>(TAURI_EVENTS.UPDATE_READY, setUpdateReady),
      tauriBridge.onEvent<UpdateState>(TAURI_EVENTS.UPDATE_STATE, setUpdateState),
    ]);

    return () => {
      void listenersPromise.then((unsubs) => unsubs.forEach((fn) => fn()));
    };
  }, [
    isStandaloneWindow,
    hydrate,
    setAudioLevel,
    setStatus,
    setSettings,
    pushRecognition,
    triggerCelebration,
    showReminder,
    setEnrollProgress,
    setSnapshot,
    setUpdateReady,
    setUpdateState,
  ]);

  return (
    <Routes>
      <Route path={APP_ROUTES.OVERLAY} element={<OverlayPage />} />
      <Route path={APP_ROUTES.HUD} element={<HudPage />} />
      <Route element={<AppShell />}>
        <Route path={APP_ROUTES.TODAY} element={<TodayPage />} />
        <Route path={APP_ROUTES.WIRD} element={<WirdPage />} />
        <Route path={APP_ROUTES.STATS} element={<StatsPage />} />
        <Route path={APP_ROUTES.VOICE} element={<VoiceProfilePage />} />
        <Route path={APP_ROUTES.SETTINGS} element={<SettingsPage />} />
        <Route path={APP_ROUTES.DESIGN} element={<DesignPage />} />
        <Route path="*" element={<Navigate to={APP_ROUTES.TODAY} replace />} />
      </Route>
    </Routes>
  );
}

export function App() {
  return (
    <BrowserRouter>
      <MainAppCoordinator />
    </BrowserRouter>
  );
}
