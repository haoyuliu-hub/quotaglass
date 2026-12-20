import { useEffect, useRef, useState } from 'react';
import { AnimatePresence } from 'motion/react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { DashboardState, DockEdge } from '../types';
import { applyThemeWithSuppression } from '../utils/format';
import { CollapsedPill } from './CollapsedPill';
import { ExpandedIsland } from './ExpandedIsland';

export function IslandShell() {
  const [dashboard, setDashboard] = useState<DashboardState | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [dockedEdge, setDockedEdge] = useState<DockEdge | null>('top');
  const collapseTimer = useRef<number | null>(null);
  const draggingRef = useRef(false);
  const dragStartPos = useRef<{ x: number; y: number } | null>(null);

  useEffect(() => {
    void invoke<DashboardState>('get_dashboard_state').then((snap) => {
      setDashboard(snap);
      setDockedEdge(snap.docked_edge);
      applyThemeWithSuppression(snap.settings.theme, snap.settings.glass_opacity, snap.settings.enable_refraction);
    });

    const unlistenDash = listen<DashboardState>('dashboard-updated', (e) => {
      setDashboard(e.payload);
      setDockedEdge(e.payload.docked_edge);
      applyThemeWithSuppression(e.payload.settings.theme, e.payload.settings.glass_opacity, e.payload.settings.enable_refraction);
    });
    const unlistenExpand = listen<boolean>('island-expanded-changed', (e) => {
      setExpanded(e.payload);
    });
    const unlistenEdge = listen<DockEdge | null>('dock-edge-changed', (e) => {
      setDockedEdge(e.payload);
    });

    const mq = window.matchMedia?.('(prefers-color-scheme: light)');
    const onSystemTheme = () => {
      setDashboard((cur) => {
        if (cur?.settings.theme === 'system') {
          applyThemeWithSuppression('system', cur.settings.glass_opacity, cur.settings.enable_refraction);
        }
        return cur;
      });
    };
    mq?.addEventListener('change', onSystemTheme);

    return () => {
      void unlistenDash.then((fn) => fn());
      void unlistenExpand.then((fn) => fn());
      void unlistenEdge.then((fn) => fn());
      mq?.removeEventListener('change', onSystemTheme);
    };
  }, []);

  const cancelCollapse = () => {
    if (collapseTimer.current != null) {
      window.clearTimeout(collapseTimer.current);
      collapseTimer.current = null;
    }
  };

  const doExpand = () => {
    cancelCollapse();
    if (!expanded) {
      setExpanded(true);
      void invoke('set_island_expanded', { expanded: true });
    }
  };

  const doCollapse = () => {
    cancelCollapse();
    if (expanded) {
      setExpanded(false);
      void invoke('set_island_expanded', { expanded: false });
    }
  };

  const handleMouseEnter = () => {
    cancelCollapse();
    if (dashboard?.settings.expand_trigger === 'hover' && !expanded) {
      doExpand();
    }
  };

  const handleMouseLeave = () => {
    if (dashboard?.settings.expand_trigger === 'hover' && expanded && !draggingRef.current) {
      cancelCollapse();
      collapseTimer.current = window.setTimeout(() => {
        doCollapse();
      }, 360);
    }
  };

  const handlePointerDownDrag = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    // Ignore button clicks inside header/controls.
    if ((e.target as HTMLElement).closest('button, nav, input, select')) return;
    dragStartPos.current = { x: e.screenX, y: e.screenY };

    const onMove = (me: PointerEvent) => {
      if (!dragStartPos.current || draggingRef.current) return;
      const dist = Math.hypot(me.screenX - dragStartPos.current.x, me.screenY - dragStartPos.current.y);
      if (dist >= 5) {
        draggingRef.current = true;
        cleanup();
        void getCurrentWindow()
          .startDragging()
          .finally(() => {
            draggingRef.current = false;
            dragStartPos.current = null;
            void invoke<DockEdge | null>('snap_island_to_edge').then((edge) => {
              setDockedEdge(edge);
            });
          });
      }
    };

    const onUp = () => {
      cleanup();
      dragStartPos.current = null;
    };

    const cleanup = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  if (!dashboard) {
    return (
      <div
        className="qg-island-surface"
        style={{
          width: '100%',
          height: '100%',
          borderRadius: 999,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          fontSize: 11.5,
          color: 'var(--text-secondary)',
        }}
      >
        QuotaGlass
      </div>
    );
  }

  return (
    <div
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      style={{ width: '100%', height: '100%', padding: expanded ? 6 : 2 }}
    >
      <AnimatePresence mode="popLayout" initial={false}>
        {expanded ? (
          <ExpandedIsland
            dashboard={dashboard}
            onRefresh={() => void invoke('refresh_now')}
            onOpenSettings={(focusAccountId?: string) =>
              void invoke('open_settings_window', { focusAccountId: focusAccountId ?? null })
            }
            onCollapse={doCollapse}
            onPointerDownDrag={handlePointerDownDrag}
          />
        ) : (
          <CollapsedPill
            accounts={dashboard.accounts}
            dockedEdge={dockedEdge}
            clickThrough={dashboard.settings.click_through}
            isOffline={dashboard.is_offline}
            isRefreshing={dashboard.is_refreshing}
            onExpand={doExpand}
            onPointerDownDrag={handlePointerDownDrag}
          />
        )}
      </AnimatePresence>
    </div>
  );
}
