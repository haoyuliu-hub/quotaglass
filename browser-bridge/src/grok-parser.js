// MIT-adapted from JoshuaWang2211/ai-quota-deck browser-bridge/src/grok-parser.js
(function installQuotaGlassGrokParser(root) {
  function readVarint(bytes, offset) {
    let result = 0;
    let shift = 0;
    let pos = offset;
    while (pos < bytes.length) {
      const b = bytes[pos++];
      result += (b & 0x7f) * Math.pow(2, shift);
      if ((b & 0x80) === 0) return { value: result, next: pos };
      shift += 7;
      if (shift > 56) return null;
    }
    return null;
  }

  function decodeFields(bytes) {
    const out = {};
    let pos = 0;
    while (pos < bytes.length) {
      const tag = readVarint(bytes, pos);
      if (!tag) break;
      pos = tag.next;
      const field = tag.value >>> 3;
      const wire = tag.value & 7;
      if (!out[field]) out[field] = [];
      if (wire === 0) {
        const v = readVarint(bytes, pos);
        if (!v) break;
        out[field].push(v.value);
        pos = v.next;
      } else if (wire === 2) {
        const len = readVarint(bytes, pos);
        if (!len) break;
        pos = len.next;
        out[field].push(bytes.slice(pos, pos + len.value));
        pos += len.value;
      } else if (wire === 1) {
        const dv = new DataView(bytes.buffer, bytes.byteOffset + pos, 8);
        out[field].push(dv.getFloat64(0, true));
        pos += 8;
      } else if (wire === 5) {
        const dv = new DataView(bytes.buffer, bytes.byteOffset + pos, 4);
        out[field].push(dv.getFloat32(0, true));
        pos += 4;
      } else {
        break;
      }
    }
    return out;
  }

  function firstGrpcDataFrame(buffer) {
    const bytes = new Uint8Array(buffer);
    let pos = 0;
    while (pos + 5 <= bytes.length) {
      const compressed = bytes[pos];
      const len =
        ((bytes[pos + 1] << 24) | (bytes[pos + 2] << 16) | (bytes[pos + 3] << 8) | bytes[pos + 4]) >>> 0;
      pos += 5;
      if (pos + len > bytes.length) break;
      if (compressed === 0) return bytes.slice(pos, pos + len);
      pos += len;
    }
    return null;
  }

  function readPaidUsage(frame) {
    const config = decodeFields(frame);
    const usedRaw = config[1]?.[0];
    let resetAt = null;
    if (config[2]?.[0] instanceof Uint8Array) {
      const ts = decodeFields(config[2][0]);
      const secs = ts[1]?.[0];
      if (Number.isFinite(secs) && secs > 0) resetAt = Math.floor(secs);
    }
    const products = [];
    const productNames = { 1: 'Grok', 2: 'Grok Build', 3: 'Voice' };
    for (const rawProd of config[7] || []) {
      if (!(rawProd instanceof Uint8Array)) continue;
      const p = decodeFields(rawProd);
      const id = p[1]?.[0];
      const used = p[2]?.[0];
      if (Number.isFinite(used)) {
        products.push({ name: productNames[id] || `Product ${id}`, used: Math.max(0, Math.min(100, used)) });
      }
    }
    if (!Number.isFinite(usedRaw) && resetAt === null && products.length === 0) return null;
    return {
      used: Number.isFinite(usedRaw) ? Math.max(0, Math.min(100, usedRaw)) : 0,
      reset_at: resetAt,
      products,
    };
  }

  root.QuotaGlassGrokParser = Object.freeze({ firstGrpcDataFrame, readPaidUsage });
})(globalThis);
