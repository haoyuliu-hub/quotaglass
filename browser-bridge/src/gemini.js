// MIT-adapted from JoshuaWang2211/ai-quota-deck browser-bridge/src/gemini.js
(function runAiQuotaIslandGeminiBridge() {
  const QUOTA_MESSAGE = 'ai-quota-island:quota';
  const REFRESH_MESSAGE = 'ai-quota-island:refresh';
  const TOKEN_MESSAGE = 'AI_QUOTA_ISLAND_GEMINI_AT_TOKEN';
  const TOKEN_REFRESH_MESSAGE = 'AI_QUOTA_ISLAND_GEMINI_REFRESH_TOKEN';
  const CACHE_WINDOW_MS = 25 * 1000;
  const TOKEN_REFRESH_COOLDOWN_MS = 60 * 1000;

  const accountId = (location.pathname.match(/^\/u\/(\d+)(\/|$)/) || [])[1] || '0';
  const accountPrefix = accountId === '0' ? '' : `/u/${accountId}`;
  const accountSuffix = accountId === '0' ? '' : `_u${accountId}`;
  const apiUrl = `https://gemini.google.com${accountPrefix}/_/BardChatUi/data/batchexecute?rpcids=jSf9Qc&source-path=/usage`;
  const dataKey = `aiQuotaIslandGeminiData${accountSuffix}`;
  const fetchTimeKey = `aiQuotaIslandGeminiFetchTime${accountSuffix}`;

  let atToken = '';
  let wizEmail = undefined;
  let lastTokenRefreshRequest = 0;
  let pollStarted = false;
  let failedToken = null;

  function detectDisplayEmail() {
    try {
      const el = document.querySelector(
        'a[href*="accounts.google.com"][aria-label*="@"], button[aria-label*="@"]',
      );
      const label = el?.getAttribute('aria-label') || '';
      const match = label.match(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/);
      return match ? match[0] : undefined;
    } catch {
      return undefined;
    }
  }

  function pushQuota(data, observedAtMs) {
    const email = wizEmail || detectDisplayEmail();
    chrome.runtime.sendMessage(
      {
        type: QUOTA_MESSAGE,
        version: 1,
        provider: 'gemini',
        observed_at: Math.floor(observedAtMs / 1000),
        payload: { account_id: accountId, ...data, ...(email ? { email } : {}) },
      },
      () => void chrome.runtime.lastError,
    );
  }

  function requestFreshToken() {
    if (Date.now() - lastTokenRefreshRequest <= TOKEN_REFRESH_COOLDOWN_MS) return;
    lastTokenRefreshRequest = Date.now();
    window.postMessage({ type: TOKEN_REFRESH_MESSAGE }, '*');
  }

  async function fetchAndPush(force = false) {
    if (!atToken) {
      requestFreshToken();
      return;
    }
    if (!force) {
      try {
        const stored = await chrome.storage.local.get([dataKey, fetchTimeKey]);
        const fetchedAt = stored[fetchTimeKey];
        if (stored[dataKey] && Number.isFinite(fetchedAt) && Date.now() - fetchedAt < CACHE_WINDOW_MS) {
          pushQuota(stored[dataKey], fetchedAt);
          return;
        }
      } catch {
        // Continue to live fetch.
      }
    }

    let data;
    try {
      const response = await fetch(apiUrl, {
        method: 'POST',
        headers: { 'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8' },
        body: new URLSearchParams({
          'f.req': '[[["jSf9Qc","[]",null,"generic"]]]',
          at: atToken,
        }).toString(),
      });
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      data = AiQuotaIslandGeminiParser.parseLimits(await response.text());
      if (!data) throw new Error('Missing quota windows');
    } catch {
      failedToken = atToken;
      requestFreshToken();
      return;
    }

    failedToken = null;
    const fetchedAt = Date.now();
    try {
      await chrome.storage.local.set({ [dataKey]: data, [fetchTimeKey]: fetchedAt });
    } catch {
      // Ignore browser storage error.
    }
    pushQuota(data, fetchedAt);
  }

  window.addEventListener('message', (event) => {
    if (event.source !== window || event.data?.type !== TOKEN_MESSAGE || !event.data.token) return;
    atToken = event.data.token;
    if (typeof event.data.email === 'string' && event.data.email.includes('@')) {
      wizEmail = event.data.email.trim();
    }
    if (!pollStarted) {
      pollStarted = true;
      void fetchAndPush();
    } else if (failedToken && failedToken !== atToken) {
      failedToken = null;
      void fetchAndPush(true);
    }
  });

  chrome.runtime.onMessage.addListener((message) => {
    if (message?.type === REFRESH_MESSAGE) void fetchAndPush(true);
  });

  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) void fetchAndPush();
  });

  window.postMessage({ type: TOKEN_REFRESH_MESSAGE }, '*');
})();
