import { lazy, Suspense, useEffect } from 'react';
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import { AppShell } from './components/AppShell';
import { Skeleton } from './components/ui';
import { APP_ROUTES, TAURI_EVENTS } from './constants/config';
import { TodayPage } from './pages/TodayPage';
import { subscribeEvents, tauriBridge } from './services/tauriBridge';
import { useTasbeehStore } from './store/useTasbeehStore';
import type {
  AppSettings,
  DashboardSnapshot,
  PipelineStatus,
  RecognitionEvent,
  UpdateState,
} from './types/models';

const WirdPage = lazy(() => import('./pages/WirdPage').then((m) => ({ default: m.WirdPage })));
const StatsPage = lazy(() => import('./pages/StatsPage').then((m) => ({ default: m.StatsPage })));
const VoiceProfilePage = lazy(() => import('./pages/VoiceProfilePage').then((m) => ({ default: m.VoiceProfilePage })));
const SettingsPage = lazy(() => import('./pages/SettingsPage').then((m) => ({ default: m.SettingsPage })));
const DesignPage = lazy(() => import('./pages/DesignPage').then((m) => ({ default: m.DesignPage })));

function MainAppCoordinator() {
  useEffect(() => {
    const {
      hydrate,
      setAudioLevel,
      setStatus,
      setSettings,
      pushRecognition,
      setEnrollProgress,
      setSnapshot,
      setUpdateReady,
      setUpdateState,
    } = useTasbeehStore.getState();

    void hydrate();

    return subscribeEvents([
      () => tauriBridge.onEvent<number>(TAURI_EVENTS.AUDIO_LEVEL, setAudioLevel),
      () => tauriBridge.onEvent<PipelineStatus>(TAURI_EVENTS.PIPELINE_STATUS, setStatus),
      () => tauriBridge.onEvent<AppSettings>(TAURI_EVENTS.SETTINGS_UPDATED, setSettings),
      () => tauriBridge.onEvent<RecognitionEvent>(TAURI_EVENTS.SPEECH_PROCESSED, pushRecognition),
      () => tauriBridge.onEvent<number>(TAURI_EVENTS.ENROLL_PROGRESS, setEnrollProgress),
      () => tauriBridge.onEvent<DashboardSnapshot>(TAURI_EVENTS.SNAPSHOT_UPDATED, setSnapshot),
      () => tauriBridge.onEvent<string>(TAURI_EVENTS.UPDATE_READY, setUpdateReady),
      () => tauriBridge.onEvent<UpdateState>(TAURI_EVENTS.UPDATE_STATE, setUpdateState),
    ]);
  }, []);

  const fallback = <Skeleton rows={4} />;

  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route path={APP_ROUTES.TODAY} element={<TodayPage />} />
        <Route path={APP_ROUTES.WIRD} element={<Suspense fallback={fallback}><WirdPage /></Suspense>} />
        <Route path={APP_ROUTES.STATS} element={<Suspense fallback={fallback}><StatsPage /></Suspense>} />
        <Route path={APP_ROUTES.VOICE} element={<Suspense fallback={fallback}><VoiceProfilePage /></Suspense>} />
        <Route path={APP_ROUTES.SETTINGS} element={<Suspense fallback={fallback}><SettingsPage /></Suspense>} />
        <Route path={APP_ROUTES.DESIGN} element={<Suspense fallback={fallback}><DesignPage /></Suspense>} />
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
