import { useEffect, useRef, useState } from 'react';
import { AnimatePresence } from 'motion/react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { DashboardState, DockEdge } from '../types';
import { applyThemeWithSuppression } from '../utils/format';
import { CollapsedPill } from './CollapsedPill';
import { ExpandedIsland } from './ExpandedIsland';

const DRAG_THRESHOLD_PX = 6;
const HOVER_DWELL_MS = 300;
const BLUR_COLLAPSE_DELAY_MS = 140;

export function IslandShell() {
  const [dashboard, setDashboard] = useState<DashboardState | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [isDragging, setIsDragging] = useState(false);
  const [dockedEdge, setDockedEdge] = useState<DockEdge | null>('top');

  const hoverTimerRef = useRef<number | null>(null);
  const collapseTimerRef = useRef<number | null>(null);
  const blurTimerRef = useRef<number | null>(null);
  const draggingRef = useRef(false);
  const didDragRef = useRef(false);
  const expandedRef = useRef(false);
  const pinnedRef = useRef(false);

  expandedRef.current = expanded;
  pinnedRef.current = pinned;

  const clearTimer = (ref: React.MutableRefObject<number | null>) => {
    if (ref.current != null) {
      window.clearTimeout(ref.current);
      ref.current = null;
    }
  };

  const doExpand = () => {
    clearTimer(hoverTimerRef);
    clearTimer(collapseTimerRef);
    clearTimer(blurTimerRef);
    if (!expandedRef.current) {
      expandedRef.current = true;
      setExpanded(true);
      void invoke('set_island_expanded', { expanded: true });
    }
  };

  const doCollapse = () => {
    clearTimer(hoverTimerRef);
    clearTimer(collapseTimerRef);
    clearTimer(blurTimerRef);
    if (expandedRef.current) {
      expandedRef.current = false;
      setExpanded(false);
      void invoke('set_island_expanded', { expanded: false });
    }
  };

  useEffect(() => {
    void invoke<DashboardState>('get_dashboard_state').then((snap) => {
      setDashboard(snap);
      setDockedEdge(snap.docked_edge);
      applyThemeWithSuppression(
        snap.settings.theme,
        snap.settings.glass_opacity,
        snap.settings.enable_refraction,
        {
          accentPreset: snap.settings.accent_preset,
          accentColor: snap.settings.accent_color,
          glassStyle: snap.settings.glass_style,
        },
      );
    });

    const unlistenDash = listen<DashboardState>('dashboard-updated', (e) => {
      setDashboard(e.payload);
      setDockedEdge(e.payload.docked_edge);
      applyThemeWithSuppression(
        e.payload.settings.theme,
        e.payload.settings.glass_opacity,
        e.payload.settings.enable_refraction,
        {
          accentPreset: e.payload.settings.accent_preset,
          accentColor: e.payload.settings.accent_color,
          glassStyle: e.payload.settings.glass_style,
        },
      );
    });
    const unlistenExpand = listen<boolean>('island-expanded-changed', (e) => {
      expandedRef.current = e.payload;
      setExpanded(e.payload);
    });
    const unlistenEdge = listen<DockEdge | null>('dock-edge-changed', (e) => {
      setDockedEdge(e.payload);
    });

    const unlistenFocus = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (focused) {
        clearTimer(blurTimerRef);
      } else if (expandedRef.current && !pinnedRef.current && !draggingRef.current) {
        clearTimer(blurTimerRef);
        blurTimerRef.current = window.setTimeout(() => {
          if (expandedRef.current && !pinnedRef.current && !draggingRef.current) {
            doCollapse();
          }
        }, BLUR_COLLAPSE_DELAY_MS);
      }
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && expandedRef.current) {
        const active = document.activeElement as HTMLInputElement | null;
        if (active?.tagName === 'INPUT' && active.value.trim().length > 0) {
          return;
        }
        e.preventDefault();
        doCollapse();
      }
    };
    window.addEventListener('keydown', onKeyDown);

    const mq = window.matchMedia?.('(prefers-color-scheme: light)');
    const onSystemTheme = () => {
      setDashboard((cur) => {
        if (cur?.settings.theme === 'system') {
          applyThemeWithSuppression(
            'system',
            cur.settings.glass_opacity,
            cur.settings.enable_refraction,
            {
              accentPreset: cur.settings.accent_preset,
              accentColor: cur.settings.accent_color,
              glassStyle: cur.settings.glass_style,
            },
          );
        }
        return cur;
      });
    };
    mq?.addEventListener('change', onSystemTheme);

    return () => {
      clearTimer(hoverTimerRef);
      clearTimer(collapseTimerRef);
      clearTimer(blurTimerRef);
      window.removeEventListener('keydown', onKeyDown);
      void unlistenDash.then((fn) => fn());
      void unlistenExpand.then((fn) => fn());
      void unlistenEdge.then((fn) => fn());
      void unlistenFocus.then((fn) => fn());
      mq?.removeEventListener('change', onSystemTheme);
    };
  }, []);

  const handlePillMouseEnter = () => {
    clearTimer(collapseTimerRef);
    if (dashboard?.settings.expand_trigger === 'hover' && !expandedRef.current && !draggingRef.current) {
      clearTimer(hoverTimerRef);
      hoverTimerRef.current = window.setTimeout(() => {
        if (!expandedRef.current && !draggingRef.current) {
          doExpand();
        }
      }, HOVER_DWELL_MS);
    }
  };

  const handlePillMouseLeave = () => {
    clearTimer(hoverTimerRef);
  };

  const handleShellMouseEnter = () => {
    clearTimer(collapseTimerRef);
  };

  const handleShellMouseLeave = () => {
    clearTimer(hoverTimerRef);
    if (
      dashboard?.settings.expand_trigger === 'hover' &&
      expandedRef.current &&
      !pinnedRef.current &&
      !draggingRef.current
    ) {
      clearTimer(collapseTimerRef);
      collapseTimerRef.current = window.setTimeout(() => {
        if (!pinnedRef.current && !draggingRef.current) {
          doCollapse();
        }
      }, 360);
    }
  };

  const createPointerDownDragHandler =
    (options: { expandOnClick: boolean }) => (e: React.PointerEvent) => {
      // Middle-click on collapsed pill triggers a silent refresh.
      if (e.button === 1 && options.expandOnClick) {
        e.preventDefault();
        void invoke('refresh_now');
        return;
      }
      if (e.button !== 0) return;

      const target = e.target as HTMLElement;
      const interactiveSelector = options.expandOnClick
        ? 'button, a, input, select, textarea'
        : 'button, a, input, select, textarea, nav, .island-scroll';
      if (target.closest(interactiveSelector)) return;

      clearTimer(hoverTimerRef);
      clearTimer(collapseTimerRef);
      clearTimer(blurTimerRef);
      didDragRef.current = false;

      const startX = e.screenX;
      const startY = e.screenY;

      const cleanup = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', onUp);
        window.removeEventListener('pointercancel', onCancel);
      };

      const onMove = (me: PointerEvent) => {
        if (draggingRef.current) return;
        const dist = Math.hypot(me.screenX - startX, me.screenY - startY);
        if (dist >= DRAG_THRESHOLD_PX) {
          didDragRef.current = true;
          draggingRef.current = true;
          setIsDragging(true);
          cleanup();
          // Rust `WindowEvent::Moved` handles debounced edge-snapping and persistence strictly AFTER drop.
          void getCurrentWindow()
            .startDragging()
            .catch(() => {})
            .finally(() => {
              // Release local drag flag slightly after Win32 returns/starts so blur collapse won't race.
              window.setTimeout(() => {
                draggingRef.current = false;
                setIsDragging(false);
              }, 260);
            });
        }
      };

      const onUp = () => {
        cleanup();
        if (!didDragRef.current && options.expandOnClick) {
          doExpand();
        }
      };

      const onCancel = () => {
        cleanup();
        draggingRef.current = false;
        setIsDragging(false);
      };

      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', onUp);
      window.addEventListener('pointercancel', onCancel);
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
      onMouseEnter={handleShellMouseEnter}
      onMouseLeave={handleShellMouseLeave}
      onContextMenu={(e) => e.preventDefault()}
      style={{ width: '100%', height: '100%', padding: expanded ? 6 : 2 }}
    >
      <AnimatePresence mode="popLayout" initial={false}>
        {expanded ? (
          <ExpandedIsland
            dashboard={dashboard}
            pinned={pinned}
            isDragging={isDragging}
            onTogglePin={() => setPinned((v) => !v)}
            onRefresh={() => void invoke('refresh_now')}
            onOpenSettings={(focusAccountId?: string) =>
              void invoke('open_settings_window', { focusAccountId: focusAccountId ?? null })
            }
            onCollapse={doCollapse}
            onPointerDownDrag={createPointerDownDragHandler({ expandOnClick: false })}
          />
        ) : (
          <CollapsedPill
            accounts={dashboard.accounts}
            thresholds={{
              warnPct: dashboard.settings.low_quota_warning_pct,
              critPct: dashboard.settings.low_quota_critical_pct,
            }}
            dockedEdge={dockedEdge}
            clickThrough={dashboard.settings.click_through}
            isOffline={dashboard.is_offline}
            degradedCount={dashboard.degraded_count ?? 0}
            privacyMode={Boolean(dashboard.settings.privacy_mode)}
            isRefreshing={dashboard.is_refreshing}
            isDragging={isDragging}
            lastGlobalRefresh={dashboard.last_global_refresh}
            onExpand={doExpand}
            onRequestRefresh={() => void invoke('refresh_now')}
            onPillMouseEnter={handlePillMouseEnter}
            onPillMouseLeave={handlePillMouseLeave}
            onPointerDownDrag={createPointerDownDragHandler({ expandOnClick: true })}
          />
        )}
      </AnimatePresence>
    </div>
  );
}
