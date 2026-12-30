import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { OverlayPage } from './pages/OverlayPage';
import { initTheme } from './services/theme';
import './styles/index.css';

initTheme();

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <OverlayPage />
  </StrictMode>,
);
