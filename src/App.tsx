import { getCurrentWindow } from '@tauri-apps/api/window';
import { MotionConfig } from 'motion/react';
import { IslandShell } from './components/IslandShell';
import { SettingsWindow } from './components/SettingsWindow';

function isSettingsWindow(): boolean {
  try {
    if (getCurrentWindow().label === 'settings') return true;
  } catch {
    // Non-Tauri browser or test context falls back to URL checks below.
  }
  const winFlag = (window as unknown as { __AI_QUOTA_VIEW__?: string }).__AI_QUOTA_VIEW__;
  return (
    winFlag === 'settings' ||
    window.location.hash === '#settings' ||
    new URLSearchParams(window.location.search).get('view') === 'settings'
  );
}

export function App() {
  const isSettings = isSettingsWindow();

  return (
    <MotionConfig reducedMotion="user">
      {isSettings ? <SettingsWindow /> : <IslandShell />}
    </MotionConfig>
  );
}
