import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { HudPage } from './pages/HudPage';
import { initTheme } from './services/theme';
import './styles/index.css';

initTheme();

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <HudPage />
  </StrictMode>,
);
