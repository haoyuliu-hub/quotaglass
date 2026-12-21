import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import vm from 'node:vm';
import { describe, expect, it } from 'vitest';

function loadParser<T>(relPath: string, exportName: string): T {
  const code = readFileSync(resolve(process.cwd(), relPath), 'utf8');
  const context: Record<string, unknown> = { Uint8Array, DataView, Math, JSON, Object, Array, Number };
  context.globalThis = context;
  vm.runInNewContext(code, context, { filename: relPath });
  return context[exportName] as T;
}

interface GeminiParser {
  parseLimits: (text: string) => {
    tier: number;
    ratio5h?: number;
    resetTime5h?: number;
    ratio7d?: number;
    resetTime7d?: number;
  } | null;
}

interface GrokParser {
  firstGrpcDataFrame: (buffer: ArrayBuffer) => Uint8Array | null;
  readPaidUsage: (frame: Uint8Array) => {
    used: number;
    reset_at: number | null;
    products: { name: string; used: number }[];
  } | null;
}

function encodeVarint(value: number): number[] {
  const bytes: number[] = [];
  let v = value >>> 0;
  while (v >= 0x80) {
    bytes.push((v & 0x7f) | 0x80);
    v >>>= 7;
  }
  bytes.push(v);
  return bytes;
}

function encodeTag(field: number, wire: number): number[] {
  return encodeVarint((field << 3) | wire);
}

function encodeDoubleField(field: number, value: number): number[] {
  const buf = new ArrayBuffer(8);
  new DataView(buf).setFloat64(0, value, true);
  return [...encodeTag(field, 1), ...new Uint8Array(buf)];
}

function encodeLenField(field: number, payload: number[]): number[] {
  return [...encodeTag(field, 2), ...encodeVarint(payload.length), ...payload];
}

describe('browser bridge offline parsers', () => {
  it('parses valid Gemini batchexecute jSf9Qc payload and rejects malformed responses', () => {
    const parser = loadParser<GeminiParser>('browser-bridge/src/gemini-parser.js', 'AiQuotaIslandGeminiParser');
    const inner = JSON.stringify([
      2,
      [
        [80, 0.8, 1, [[1800000000]]],
        [60, 0.6, 2, [[1800500000]]],
      ],
    ]);
    const outer = JSON.stringify([['wrb.fr', 'jSf9Qc', inner]]);
    const responseText = `)]}'\n\n${outer}`;
    const parsed = parser.parseLimits(responseText);
    expect(parsed).toEqual({
      tier: 2,
      remaining5h: 80,
      ratio5h: 0.8,
      resetTime5h: 1800000000,
      remaining7d: 60,
      ratio7d: 0.6,
      resetTime7d: 1800500000,
    });
    expect(parser.parseLimits('not-a-valid-payload')).toBeNull();
    expect(parser.parseLimits('jSf9Qc [broken')).toBeNull();
  });

  it('decodes Grok gRPC-web paid usage frame and rejects truncated frames', () => {
    const parser = loadParser<GrokParser>('browser-bridge/src/grok-parser.js', 'QuotaGlassGrokParser');
    const tsMsg = [...encodeTag(1, 0), ...encodeVarint(1798000000)];
    const prodMsg = [...encodeTag(1, 0), ...encodeVarint(2), ...encodeDoubleField(2, 42.5)];
    const body = [
      ...encodeDoubleField(1, 35.0),
      ...encodeLenField(2, tsMsg),
      ...encodeLenField(7, prodMsg),
    ];
    const frame = new Uint8Array([
      0,
      (body.length >>> 24) & 0xff,
      (body.length >>> 16) & 0xff,
      (body.length >>> 8) & 0xff,
      body.length & 0xff,
      ...body,
    ]);
    const extracted = parser.firstGrpcDataFrame(frame.buffer);
    expect(extracted).not.toBeNull();
    expect(parser.readPaidUsage(extracted!)).toEqual({
      used: 35,
      reset_at: 1798000000,
      products: [{ name: 'Grok Build', used: 42.5 }],
    });
    expect(parser.firstGrpcDataFrame(new Uint8Array([0, 0, 0, 0, 10, 1, 2]).buffer)).toBeNull();
  });
});
