import { describe, expect, it } from 'vitest';
import {
  COLOR_PRESETS,
  DEFAULT_ACCENT_COLOR,
  computeThemeCssVars,
  hexToRgb,
  normalizeHexColor,
  resolveAccentHex,
  rgbToHsl,
} from './theme';

describe('theme engine', () => {
  it('normalizes valid hex strings and falls back safely for invalid input', () => {
    expect(normalizeHexColor('  #7C5CFF ')).toBe('#7c5cff');
    expect(normalizeHexColor('14b8a6')).toBe('#14b8a6');
    expect(normalizeHexColor('#0af')).toBe('#00aaff');
    expect(normalizeHexColor('invalid')).toBe(DEFAULT_ACCENT_COLOR);
    expect(normalizeHexColor(null)).toBe(DEFAULT_ACCENT_COLOR);
  });

  it('resolves curated presets and custom colors cleanly', () => {
    expect(COLOR_PRESETS.length).toBe(8);
    expect(resolveAccentHex('iris', '#000000')).toBe('#7c5cff');
    expect(resolveAccentHex('custom', '#EC4899')).toBe('#ec4899');
    expect(resolveAccentHex('custom', 'bad')).toBe(DEFAULT_ACCENT_COLOR);
  });

  it('clamps extreme custom colors for readable contrast in dark and light modes', () => {
    const darkYellow = computeThemeCssVars('#ffff00', 'dark', 'liquid', 0.9);
    const darkYellowL = rgbToHsl(hexToRgb(darkYellow['--accent-focus'])).l;
    expect(darkYellowL).toBeGreaterThanOrEqual(0.57);
    expect(darkYellowL).toBeLessThanOrEqual(0.69);

    const lightYellow = computeThemeCssVars('#ffff00', 'light', 'liquid', 0.9);
    const lightYellowL = rgbToHsl(hexToRgb(lightYellow['--accent-focus'])).l;
    expect(lightYellowL).toBeGreaterThanOrEqual(0.39);
    expect(lightYellowL).toBeLessThanOrEqual(0.53);

    const darkNearBlack = computeThemeCssVars('#050510', 'dark', 'frosted', 0.85);
    const darkNearBlackL = rgbToHsl(hexToRgb(darkNearBlack['--accent-focus'])).l;
    expect(darkNearBlackL).toBeGreaterThanOrEqual(0.57);

    const lightNearWhite = computeThemeCssVars('#fefefe', 'light', 'pure', 0.95);
    const lightNearWhiteL = rgbToHsl(hexToRgb(lightNearWhite['--accent-focus'])).l;
    expect(lightNearWhiteL).toBeLessThanOrEqual(0.47);
  });

  it('produces distinct glass surfaces and sheen across liquid, frosted, and pure', () => {
    const liquid = computeThemeCssVars('#7c5cff', 'dark', 'liquid', 0.88);
    const frosted = computeThemeCssVars('#7c5cff', 'dark', 'frosted', 0.88);
    const pure = computeThemeCssVars('#7c5cff', 'dark', 'pure', 0.88);

    expect(liquid['--glass-sheen']).toContain('radial-gradient');
    expect(frosted['--glass-sheen']).toContain('linear-gradient');
    expect(pure['--glass-sheen']).toBe('none');

    expect(liquid['--glass-bg']).not.toBe(frosted['--glass-bg']);
    expect(pure['--settings-canvas']).toBe('#040406');
    expect(liquid['--glass-opacity']).toBe('0.88');
  });
});
