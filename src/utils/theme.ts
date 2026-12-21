import type { AccentPreset, GlassStyle } from '../types';

export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface HslColor {
  h: number; // 0..360
  s: number; // 0..1
  l: number; // 0..1
}

export interface ColorPresetMeta {
  id: Exclude<AccentPreset, 'custom'>;
  name: string;
  hex: string;
}

export interface GlassStyleMeta {
  id: GlassStyle;
  name: string;
  desc: string;
}

export const DEFAULT_ACCENT_PRESET: AccentPreset = 'azure';
export const DEFAULT_ACCENT_COLOR = '#0a84ff';
export const DEFAULT_GLASS_STYLE: GlassStyle = 'liquid';

export const COLOR_PRESETS: ColorPresetMeta[] = [
  { id: 'azure', name: '天青蓝', hex: '#0a84ff' },
  { id: 'iris', name: '暮山紫', hex: '#7c5cff' },
  { id: 'mint', name: '极光青', hex: '#14b8a6' },
  { id: 'sakura', name: '樱花粉', hex: '#ec4899' },
  { id: 'amber', name: '暖琥珀', hex: '#f59e0b' },
  { id: 'emerald', name: '翡翠绿', hex: '#10b981' },
  { id: 'coral', name: '珊瑚橙', hex: '#f97316' },
  { id: 'graphite', name: '星岩灰', hex: '#64748b' },
];

export const GLASS_STYLES: GlassStyleMeta[] = [
  { id: 'liquid', name: '液态流光', desc: '微染通透玻璃与角部光晕' },
  { id: 'frosted', name: '清透磨砂', desc: '中性亚克力质感与柔和边框' },
  { id: 'pure', name: '极简纯净', desc: '高对比纯黑 / 纯白界面' },
];

function clamp(v: number, lo: number, hi: number): number {
  return v < lo ? lo : v > hi ? hi : v;
}

export function normalizeHexColor(input: string | null | undefined, fallback = DEFAULT_ACCENT_COLOR): string {
  if (!input) return fallback;
  const trimmed = input.trim().toLowerCase();
  if (/^#[0-9a-f]{6}$/.test(trimmed)) return trimmed;
  if (/^[0-9a-f]{6}$/.test(trimmed)) return `#${trimmed}`;
  if (/^#[0-9a-f]{3}$/.test(trimmed)) {
    const [, r, g, b] = trimmed;
    return `#${r}${r}${g}${g}${b}${b}`;
  }
  return fallback;
}

export function hexToRgb(hex: string): RgbColor {
  const clean = normalizeHexColor(hex);
  const n = parseInt(clean.slice(1), 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

export function rgbToHex({ r, g, b }: RgbColor): string {
  const toHex = (c: number) => Math.round(clamp(c, 0, 255)).toString(16).padStart(2, '0');
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function rgbToHsl({ r, g, b }: RgbColor): HslColor {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return { h: 0, s: 0, l };
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  switch (max) {
    case rn:
      h = (gn - bn) / d + (gn < bn ? 6 : 0);
      break;
    case gn:
      h = (bn - rn) / d + 2;
      break;
    default:
      h = (rn - gn) / d + 4;
      break;
  }
  return { h: h * 60, s, l };
}

export function hslToRgb({ h, s, l }: HslColor): RgbColor {
  const hn = ((h % 360) + 360) % 360 / 360;
  const sn = clamp(s, 0, 1);
  const ln = clamp(l, 0, 1);
  if (sn === 0) {
    const v = Math.round(ln * 255);
    return { r: v, g: v, b: v };
  }
  const q = ln < 0.5 ? ln * (1 + sn) : ln + sn - ln * sn;
  const p = 2 * ln - q;
  const hue2rgb = (t: number) => {
    let tn = t;
    if (tn < 0) tn += 1;
    if (tn > 1) tn -= 1;
    if (tn < 1 / 6) return p + (q - p) * 6 * tn;
    if (tn < 1 / 2) return q;
    if (tn < 2 / 3) return p + (q - p) * (2 / 3 - tn) * 6;
    return p;
  };
  return {
    r: Math.round(hue2rgb(hn + 1 / 3) * 255),
    g: Math.round(hue2rgb(hn) * 255),
    b: Math.round(hue2rgb(hn - 1 / 3) * 255),
  };
}

export function mixRgb(a: RgbColor, b: RgbColor, t: number): RgbColor {
  const k = clamp(t, 0, 1);
  return {
    r: Math.round(a.r * (1 - k) + b.r * k),
    g: Math.round(a.g * (1 - k) + b.g * k),
    b: Math.round(a.b * (1 - k) + b.b * k),
  };
}

function rgba(c: RgbColor, alpha: number): string {
  return `rgba(${c.r}, ${c.g}, ${c.b}, ${Number(clamp(alpha, 0, 1).toFixed(3))})`;
}

export function resolveAccentHex(preset?: AccentPreset, customColor?: string): string {
  if (preset === 'custom') return normalizeHexColor(customColor, DEFAULT_ACCENT_COLOR);
  const found = COLOR_PRESETS.find((p) => p.id === preset);
  return found ? found.hex : normalizeHexColor(customColor, DEFAULT_ACCENT_COLOR);
}

/**
 * Generates FlClash / Material-You-inspired tonal Liquid Glass CSS variables
 * from a single seed color, resolved light/dark mode, glass style, and opacity.
 * Keeps semantic quota risk colors (--quota-ok/--quota-warn/--quota-crit) untouched.
 */
export function computeThemeCssVars(
  seedHex: string,
  resolvedMode: 'dark' | 'light',
  glassStyle: GlassStyle = DEFAULT_GLASS_STYLE,
  glassOpacity = 0.985,
): Record<string, string> {
  const safeOpacity = Number.isFinite(glassOpacity) ? clamp(glassOpacity, 0.45, 0.99) : 0.985;
  const seedRgb = hexToRgb(seedHex);
  const seedHsl = rgbToHsl(seedRgb);
  const isNeutral = seedHsl.s < 0.1;

  // Clamp accent lightness so extreme custom picks (#ffff00, #050510) stay legible.
  const accentHsl: HslColor =
    resolvedMode === 'dark'
      ? {
          h: seedHsl.h,
          s: isNeutral ? seedHsl.s : clamp(seedHsl.s, 0.48, 0.92),
          l: isNeutral ? clamp(seedHsl.l, 0.66, 0.8) : clamp(seedHsl.l, 0.58, 0.68),
        }
      : {
          h: seedHsl.h,
          s: isNeutral ? seedHsl.s : clamp(seedHsl.s, 0.5, 0.92),
          l: isNeutral ? clamp(seedHsl.l, 0.32, 0.46) : clamp(seedHsl.l, 0.4, 0.52),
        };
  const accentRgb = hslToRgb(accentHsl);
  const accentHex = rgbToHex(accentRgb);

  // Subtle companion hue shifted +28° for FlClash-style caustic gradient sheen.
  const glowRgb = hslToRgb({
    h: (accentHsl.h + 28) % 360,
    s: isNeutral ? 0.08 : clamp(accentHsl.s * 0.9, 0.4, 0.88),
    l: resolvedMode === 'dark' ? 0.62 : 0.58,
  });

  if (resolvedMode === 'dark') {
    const pureBase: RgbColor = { r: 6, g: 7, b: 10 };
    const neutralBase: RgbColor = { r: 20, g: 21, b: 26 };
    const baseRgb =
      glassStyle === 'pure'
        ? pureBase
        : glassStyle === 'liquid'
          ? mixRgb({ r: 16, g: 18, b: 24 }, accentRgb, 0.085)
          : neutralBase;

    const canvasRgb =
      glassStyle === 'pure'
        ? { r: 4, g: 4, b: 6 }
        : glassStyle === 'liquid'
          ? mixRgb({ r: 10, g: 12, b: 17 }, accentRgb, 0.06)
          : { r: 12, g: 13, b: 16 };

    const cardRgb =
      glassStyle === 'pure'
        ? { r: 14, g: 15, b: 19 }
        : glassStyle === 'liquid'
          ? mixRgb({ r: 22, g: 24, b: 31 }, accentRgb, 0.065)
          : { r: 24, g: 25, b: 30 };

    const sidebarRgb =
      glassStyle === 'pure'
        ? 'rgba(8, 9, 12, 0.94)'
        : glassStyle === 'liquid'
          ? rgba(mixRgb({ r: 17, g: 19, b: 26 }, accentRgb, 0.08), 0.86)
          : 'rgba(22, 23, 28, 0.88)';

    const borderAlpha = glassStyle === 'pure' ? 0.14 : glassStyle === 'liquid' ? 0.16 : 0.12;
    const rimTop =
      glassStyle === 'liquid'
        ? rgba(mixRgb({ r: 255, g: 255, b: 255 }, accentRgb, 0.24), 0.34)
        : glassStyle === 'pure'
          ? 'rgba(255, 255, 255, 0.16)'
          : 'rgba(255, 255, 255, 0.22)';

    const sheen =
      glassStyle === 'liquid'
        ? `radial-gradient(120% 95% at 10% -10%, ${rgba(accentRgb, 0.20)} 0%, transparent 56%), radial-gradient(95% 85% at 96% 108%, ${rgba(glowRgb, 0.14)} 0%, transparent 58%), linear-gradient(160deg, rgba(255, 255, 255, 0.14) 0%, rgba(255, 255, 255, 0.03) 38%, rgba(255, 255, 255, 0) 70%)`
        : glassStyle === 'pure'
          ? 'none'
          : 'linear-gradient(162deg, rgba(255, 255, 255, 0.09) 0%, rgba(255, 255, 255, 0.015) 38%, rgba(255, 255, 255, 0) 68%)';

    const mesh =
      glassStyle === 'liquid'
        ? `radial-gradient(920px 560px at 14% -6%, ${rgba(accentRgb, 0.18)}, transparent 58%), radial-gradient(760px 480px at 90% 105%, ${rgba(glowRgb, 0.11)}, transparent 60%), linear-gradient(180deg, ${rgbToHex(canvasRgb)} 0%, ${rgbToHex(mixRgb(canvasRgb, { r: 0, g: 0, b: 0 }, 0.2))} 100%)`
        : glassStyle === 'pure'
          ? `linear-gradient(180deg, ${rgbToHex(canvasRgb)} 0%, #020203 100%)`
          : 'radial-gradient(880px 520px at 20% 0%, rgba(255, 255, 255, 0.035), transparent 60%), linear-gradient(180deg, #0e1014 0%, #0b0c0f 100%)';

    const glassBg = `rgba(${baseRgb.r}, ${baseRgb.g}, ${baseRgb.b}, var(--glass-opacity))`;
    return {
      '--glass-opacity': String(safeOpacity),
      '--lg-blur': glassStyle === 'liquid' ? '32px' : glassStyle === 'pure' ? '14px' : '26px',
      '--lg-rim-shine': glassStyle === 'liquid' ? '0.68' : glassStyle === 'pure' ? '0.35' : '0.56',
      '--lg-glass': glassBg,
      '--lg-fill': accentHex,
      '--glass-bg': glassBg,
      '--glass-surface': glassStyle === 'liquid' ? rgba(mixRgb({ r: 255, g: 255, b: 255 }, accentRgb, 0.14), 0.065) : 'rgba(255, 255, 255, 0.055)',
      '--glass-surface-hover': glassStyle === 'liquid' ? rgba(mixRgb({ r: 255, g: 255, b: 255 }, accentRgb, 0.2), 0.115) : 'rgba(255, 255, 255, 0.095)',
      '--glass-border': glassStyle === 'liquid' ? rgba(mixRgb({ r: 255, g: 255, b: 255 }, accentRgb, 0.28), borderAlpha) : `rgba(255, 255, 255, ${borderAlpha})`,
      '--glass-border-subtle': glassStyle === 'liquid' ? rgba(mixRgb({ r: 255, g: 255, b: 255 }, accentRgb, 0.16), 0.09) : 'rgba(255, 255, 255, 0.08)',
      '--glass-rim-top': rimTop,
      '--glass-rim-bottom': glassStyle === 'liquid' ? rgba(accentRgb, 0.14) : 'rgba(255, 255, 255, 0.05)',
      '--glass-sheen': sheen,
      '--island-outer-shadow':
        glassStyle === 'liquid'
          ? `0 6px 24px rgba(0, 0, 0, 0.36), 0 0 0 0.5px ${rgba(accentRgb, 0.26)}`
          : glassStyle === 'pure'
            ? '0 2px 10px rgba(0, 0, 0, 0.48), 0 0 0 0.5px rgba(255, 255, 255, 0.18)'
            : '0 2px 10px rgba(0, 0, 0, 0.30), 0 0 0 0.5px rgba(0, 0, 0, 0.42)',
      '--accent-focus': accentHex,
      '--nav-active-bg': glassStyle === 'pure' ? rgba(accentRgb, 0.18) : rgba(accentRgb, 0.16),
      '--nav-active-text': '#ffffff',
      '--nav-active-icon': accentHex,
      '--primary-btn-shadow': `0 3px 10px ${rgba(accentRgb, 0.36)}, inset 0 1px 0 rgba(255, 255, 255, 0.26)`,
      '--settings-canvas': rgbToHex(canvasRgb),
      '--settings-mesh': mesh,
      '--sidebar-glass-bg': sidebarRgb,
      '--inset-group-bg': rgbToHex(cardRgb),
      '--inset-group-border': glassStyle === 'liquid' ? rgba(mixRgb({ r: 255, g: 255, b: 255 }, accentRgb, 0.22), 0.11) : 'rgba(255, 255, 255, 0.08)',
      '--inset-group-shadow': glassStyle === 'liquid' ? `0 2px 10px rgba(0, 0, 0, 0.26), inset 0 1px 0 rgba(255, 255, 255, 0.05)` : '0 1px 3px rgba(0, 0, 0, 0.28)',
    };
  }

  // Light mode
  const baseRgb =
    glassStyle === 'pure'
      ? { r: 255, g: 255, b: 255 }
      : glassStyle === 'liquid'
        ? mixRgb({ r: 248, g: 250, b: 253 }, accentRgb, 0.048)
        : { r: 250, g: 250, b: 252 };

  const canvasRgb =
    glassStyle === 'pure'
      ? { r: 255, g: 255, b: 255 }
      : glassStyle === 'liquid'
        ? mixRgb({ r: 243, g: 246, b: 251 }, accentRgb, 0.045)
        : { r: 245, g: 245, b: 247 };

  const cardRgb =
    glassStyle === 'pure'
      ? { r: 255, g: 255, b: 255 }
      : glassStyle === 'liquid'
        ? mixRgb({ r: 255, g: 255, b: 255 }, accentRgb, 0.022)
        : { r: 255, g: 255, b: 255 };

  const sidebarRgb =
    glassStyle === 'pure'
      ? 'rgba(255, 255, 255, 0.96)'
      : glassStyle === 'liquid'
        ? rgba(mixRgb({ r: 252, g: 253, b: 255 }, accentRgb, 0.05), 0.78)
        : 'rgba(255, 255, 255, 0.78)';

  const sheen =
    glassStyle === 'liquid'
      ? `radial-gradient(120% 95% at 8% -12%, ${rgba(accentRgb, 0.14)} 0%, transparent 56%), radial-gradient(90% 80% at 96% 108%, ${rgba(glowRgb, 0.10)} 0%, transparent 58%), linear-gradient(160deg, rgba(255, 255, 255, 0.80) 0%, rgba(255, 255, 255, 0.18) 40%, rgba(255, 255, 255, 0) 70%)`
      : glassStyle === 'pure'
        ? 'none'
        : 'linear-gradient(162deg, rgba(255, 255, 255, 0.65) 0%, rgba(255, 255, 255, 0.14) 40%, rgba(255, 255, 255, 0) 70%)';

  const mesh =
    glassStyle === 'liquid'
      ? `radial-gradient(980px 600px at 12% -6%, ${rgba(accentRgb, 0.13)}, transparent 58%), radial-gradient(760px 520px at 92% 106%, ${rgba(glowRgb, 0.09)}, transparent 60%), linear-gradient(180deg, #fafcff 0%, ${rgbToHex(canvasRgb)} 100%)`
      : glassStyle === 'pure'
        ? 'linear-gradient(180deg, #ffffff 0%, #fafafa 100%)'
        : 'radial-gradient(960px 600px at 14% 0%, rgba(255, 255, 255, 0.95), transparent 62%), linear-gradient(180deg, #f5f5f7 0%, #f1f1f4 100%)';

  const glassBg = `rgba(${baseRgb.r}, ${baseRgb.g}, ${baseRgb.b}, var(--glass-opacity))`;
  return {
    '--glass-opacity': String(safeOpacity),
    '--lg-blur': glassStyle === 'liquid' ? '32px' : glassStyle === 'pure' ? '14px' : '26px',
    '--lg-rim-shine': glassStyle === 'liquid' ? '0.82' : glassStyle === 'pure' ? '0.45' : '0.72',
    '--lg-glass': glassBg,
    '--lg-fill': accentHex,
    '--glass-bg': glassBg,
    '--glass-surface': glassStyle === 'liquid' ? rgba(accentRgb, 0.055) : 'rgba(15, 23, 42, 0.042)',
    '--glass-surface-hover': glassStyle === 'liquid' ? rgba(accentRgb, 0.095) : 'rgba(15, 23, 42, 0.072)',
    '--glass-border': glassStyle === 'liquid' ? rgba(mixRgb({ r: 15, g: 23, b: 42 }, accentRgb, 0.45), 0.13) : 'rgba(15, 23, 42, 0.10)',
    '--glass-border-subtle': glassStyle === 'liquid' ? rgba(mixRgb({ r: 15, g: 23, b: 42 }, accentRgb, 0.35), 0.08) : 'rgba(15, 23, 42, 0.07)',
    '--glass-rim-top': glassStyle === 'liquid' ? 'rgba(255, 255, 255, 0.98)' : 'rgba(255, 255, 255, 0.96)',
    '--glass-rim-bottom': glassStyle === 'liquid' ? rgba(accentRgb, 0.09) : 'rgba(15, 23, 42, 0.04)',
    '--glass-sheen': sheen,
    '--island-outer-shadow':
      glassStyle === 'liquid'
        ? `0 6px 20px ${rgba(mixRgb({ r: 15, g: 23, b: 42 }, accentRgb, 0.3), 0.14)}, 0 0 0 0.5px ${rgba(accentRgb, 0.18)}`
        : glassStyle === 'pure'
          ? '0 2px 10px rgba(15, 23, 42, 0.09), 0 0 0 0.5px rgba(15, 23, 42, 0.16)'
          : '0 2px 10px rgba(15, 23, 42, 0.12), 0 0 0 0.5px rgba(15, 23, 42, 0.14)',
    '--accent-focus': accentHex,
    '--nav-active-bg': rgba(accentRgb, 0.12),
    '--nav-active-text': '#0f172a',
    '--nav-active-icon': accentHex,
    '--primary-btn-shadow': `0 3px 10px ${rgba(accentRgb, 0.28)}, inset 0 1px 0 rgba(255, 255, 255, 0.32)`,
    '--settings-canvas': rgbToHex(canvasRgb),
    '--settings-mesh': mesh,
    '--sidebar-glass-bg': sidebarRgb,
    '--inset-group-bg': rgbToHex(cardRgb),
    '--inset-group-border': glassStyle === 'liquid' ? rgba(mixRgb({ r: 15, g: 23, b: 42 }, accentRgb, 0.35), 0.085) : 'rgba(0, 0, 0, 0.06)',
    '--inset-group-shadow': glassStyle === 'liquid' ? `0 2px 8px ${rgba(mixRgb({ r: 15, g: 23, b: 42 }, accentRgb, 0.3), 0.04)}` : '0 1px 2px rgba(0, 0, 0, 0.03)',
  };
}

export function applyColorThemeVars(
  root: HTMLElement,
  resolvedMode: 'dark' | 'light',
  glassOpacity: number,
  options?: {
    accentPreset?: AccentPreset;
    accentColor?: string;
    glassStyle?: GlassStyle;
  },
): void {
  const preset = options?.accentPreset ?? DEFAULT_ACCENT_PRESET;
  const style = options?.glassStyle ?? DEFAULT_GLASS_STYLE;
  const seedHex = resolveAccentHex(preset, options?.accentColor);
  root.setAttribute('data-glass-style', style);
  const vars = computeThemeCssVars(seedHex, resolvedMode, style, glassOpacity);
  for (const [k, v] of Object.entries(vars)) {
    root.style.setProperty(k, v);
  }
}
