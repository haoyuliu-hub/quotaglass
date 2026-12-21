import { useEffect, useState } from 'react';

export function useNowUnix(active: boolean, intervalMs = 1000): number {
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));

  useEffect(() => {
    if (!active) return;
    let timer: number | null = null;

    const start = () => {
      if (timer != null) return;
      setNow(Math.floor(Date.now() / 1000));
      timer = window.setInterval(() => {
        setNow(Math.floor(Date.now() / 1000));
      }, intervalMs);
    };
    const stop = () => {
      if (timer != null) {
        window.clearInterval(timer);
        timer = null;
      }
    };
    const onVisibility = () => {
      if (document.hidden) stop();
      else start();
    };

    if (!document.hidden) start();
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      stop();
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [active, intervalMs]);

  return now;
}
