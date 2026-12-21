import { Suspense, lazy } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { MotionConfig } from 'motion/react';
import { IslandShell } from './components/IslandShell';

const SettingsWindow = lazy(() =>
  import('./components/SettingsWindow').then((m) => ({ default: m.SettingsWindow })),
);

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
      {isSettings ? (
        <Suspense
          fallback={
            <div style={{ padding: 36, color: 'var(--text-secondary)', fontSize: 13 }}>
              正在加载设置...
            </div>
          }
        >
          <SettingsWindow />
        </Suspense>
      ) : (
        <IslandShell />
      )}
    </MotionConfig>
  );
}
