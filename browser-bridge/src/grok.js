// MIT-adapted from JoshuaWang2211/ai-quota-deck browser-bridge/src/grok.js
(function runQuotaGlassGrokBridge() {
  const QUOTA_MESSAGE = 'ai-quota-island:quota';
  const REFRESH_MESSAGE = 'ai-quota-island:refresh';
  const CACHE_WINDOW_MS = 50 * 1000;
  const DATA_KEY = 'quotaGlassGrokData';
  const FETCH_TIME_KEY = 'quotaGlassGrokFetchTime';

  function pushQuota(payload, observedAtMs) {
    chrome.runtime.sendMessage(
      {
        type: QUOTA_MESSAGE,
        version: 1,
        provider: 'grok',
        observed_at: Math.floor(observedAtMs / 1000),
        payload: { account_id: '0', ...payload },
      },
      () => void chrome.runtime.lastError,
    );
  }

  async function isPaid() {
    try {
      const res = await fetch('https://grok.com/rest/subscriptions', { credentials: 'include' });
      if (!res.ok) return false;
      const json = await res.json();
      return Boolean(json?.subscriptions?.length);
    } catch {
      return false;
    }
  }

  async function fetchPaid() {
    const res = await fetch('https://grok.com/grok_api_v2.GrokBuildBilling/GetGrokCreditsConfig', {
      method: 'POST',
      credentials: 'include',
      headers: {
        'Content-Type': 'application/grpc-web+proto',
        'x-grpc-web': '1',
      },
      body: new Uint8Array([0, 0, 0, 0, 0]),
    });
    if (!res.ok) return null;
    const frame = QuotaGlassGrokParser.firstGrpcDataFrame(await res.arrayBuffer());
    return frame ? QuotaGlassGrokParser.readPaidUsage(frame) : null;
  }

  async function fetchFree() {
    const res = await fetch('https://grok.com/rest/rate-limits', {
      method: 'POST',
      credentials: 'include',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ requestKind: 'DEFAULT', modelName: 'grok-3' }),
    });
    if (!res.ok) return null;
    const data = await res.json();
    if (!Number.isFinite(data?.remainingQueries) || !Number.isFinite(data?.totalQueries) || data.totalQueries <= 0) {
      return null;
    }
    const used = ((data.totalQueries - data.remainingQueries) / data.totalQueries) * 100;
    return { used: Math.max(0, Math.min(100, used)), reset_at: null, products: [] };
  }

  async function fetchAndPush(force = false) {
    if (!force) {
      try {
        const stored = await chrome.storage.local.get([DATA_KEY, FETCH_TIME_KEY]);
        if (stored[DATA_KEY] && Number.isFinite(stored[FETCH_TIME_KEY]) && Date.now() - stored[FETCH_TIME_KEY] < CACHE_WINDOW_MS) {
          pushQuota(stored[DATA_KEY], stored[FETCH_TIME_KEY]);
          return;
        }
      } catch {
        // Proceed to live request.
      }
    }
    const paid = await isPaid();
    const result = paid ? await fetchPaid() : await fetchFree();
    if (!result) return;
    const nowMs = Date.now();
    try {
      await chrome.storage.local.set({ [DATA_KEY]: result, [FETCH_TIME_KEY]: nowMs });
    } catch {
      // Ignore cache error.
    }
    pushQuota(result, nowMs);
  }

  chrome.runtime.onMessage.addListener((msg) => {
    if (msg?.type === REFRESH_MESSAGE) void fetchAndPush(true);
  });
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) void fetchAndPush();
  });
  void fetchAndPush();
})();
