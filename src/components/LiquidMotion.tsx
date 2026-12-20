import { type ReactNode, useEffect, useRef, useState } from 'react';
import { ChevronRight } from 'lucide-react';
import { AnimatePresence, motion, useReducedMotion } from 'motion/react';

/**
 * Unified Apple Liquid Glass motion language (`0kzh/glisse` + `better-motion`):
 * - Always `bounce: 0` so controls glide with optical weight instead of wobbling.
 * - Exits are shorter and crisper than enters.
 */
export const LIQUID_SPRING = {
  type: 'spring' as const,
  duration: 0.36,
  bounce: 0,
};

export const LIQUID_FAST = {
  type: 'spring' as const,
  duration: 0.26,
  bounce: 0,
};

export const LIQUID_EASE = [0.22, 1, 0.36, 1] as const;

export const LIQUID_PANEL_ENTER = {
  opacity: 1,
  scale: 1,
  transition: { duration: 0.3, ease: LIQUID_EASE },
};

export const LIQUID_PANEL_EXIT = {
  opacity: 0,
  scale: 0.99,
  transition: { duration: 0.14, ease: 'easeOut' as const },
};

/**
 * Smoothly expands/collapses content by measuring exact pixel height via ResizeObserver
 * instead of animating `height: "auto"` (prevents layout jitter inside WebView2).
 */
export function LiquidDisclosure({
  open,
  children,
}: {
  open: boolean;
  children: ReactNode;
}) {
  const innerRef = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState(0);
  const reduceMotion = useReducedMotion();

  useEffect(() => {
    if (!open) return;
    const node = innerRef.current;
    if (!node) return;
    const measure = () => setHeight(node.scrollHeight);
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(node);
    return () => ro.disconnect();
  }, [open, children]);

  return (
    <AnimatePresence initial={false}>
      {open && (
        <motion.div
          key="liquid-disclosure"
          initial={reduceMotion ? { opacity: 1 } : { height: 0, opacity: 0 }}
          animate={
            reduceMotion
              ? { opacity: 1, height: 'auto' }
              : { height: height > 0 ? height : 'auto', opacity: 1 }
          }
          exit={reduceMotion ? { opacity: 0 } : { height: 0, opacity: 0 }}
          transition={
            reduceMotion
              ? { duration: 0.01 }
              : {
                  height: LIQUID_SPRING,
                  opacity: { duration: 0.2, ease: 'easeOut' },
                }
          }
          style={{ overflow: 'hidden' }}
        >
          <div ref={innerRef}>{children}</div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

/**
 * Rotates a single chevron glyph smoothly instead of snapping between two DOM icons.
 */
export function LiquidChevron({ open, size = 14 }: { open: boolean; size?: number }) {
  const reduceMotion = useReducedMotion();
  return (
    <motion.span
      animate={{ rotate: open ? 90 : 0 }}
      transition={reduceMotion ? { duration: 0.01 } : LIQUID_FAST}
      style={{ display: 'inline-flex', alignItems: 'center', justifyContent: 'center' }}
    >
      <ChevronRight size={size} />
    </motion.span>
  );
}

/**
 * Optical blur/scale icon cross-fade (`popLayout`) for toggle or status transitions.
 */
export function LiquidIconSwap({
  stateKey,
  children,
}: {
  stateKey: string;
  children: ReactNode;
}) {
  const reduceMotion = useReducedMotion();
  return (
    <span style={{ position: 'relative', display: 'inline-flex', alignItems: 'center', justifyContent: 'center' }}>
      <AnimatePresence mode="popLayout" initial={false}>
        <motion.span
          key={stateKey}
          initial={
            reduceMotion ? { opacity: 0 } : { opacity: 0, scale: 0.35, filter: 'blur(3px)' }
          }
          animate={
            reduceMotion ? { opacity: 1 } : { opacity: 1, scale: 1, filter: 'blur(0px)' }
          }
          exit={
            reduceMotion ? { opacity: 0 } : { opacity: 0, scale: 0.35, filter: 'blur(3px)' }
          }
          transition={reduceMotion ? { duration: 0.01 } : { type: 'spring', duration: 0.28, bounce: 0 }}
          style={{ display: 'inline-flex', alignItems: 'center', justifyContent: 'center' }}
        >
          {children}
        </motion.span>
      </AnimatePresence>
    </span>
  );
}
