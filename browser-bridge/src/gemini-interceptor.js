// MIT-adapted from JoshuaWang2211/ai-quota-deck browser-bridge/src/gemini-interceptor.js
// MAIN world: token stays strictly inside this tab for same-origin RPC fetch.
(function installAiQuotaIslandTokenRelay() {
  const TOKEN_MESSAGE = 'AI_QUOTA_ISLAND_GEMINI_AT_TOKEN';
  const REFRESH_MESSAGE = 'AI_QUOTA_ISLAND_GEMINI_REFRESH_TOKEN';
  const INITIAL_RETRY_DELAYS_MS = [1000, 3000, 7000, 15000, 30000];
  const PERIODIC_REFRESH_MS = 10 * 60 * 1000;

  function postToken() {
    const token = window.WIZ_global_data?.SNlM0e;
    const rawEmail = window.WIZ_global_data?.oPEP7c;
    const email = typeof rawEmail === 'string' && rawEmail.includes('@') ? rawEmail.trim() : undefined;
    if (token) window.postMessage({ type: TOKEN_MESSAGE, token, ...(email ? { email } : {}) }, '*');
  }

  postToken();
  INITIAL_RETRY_DELAYS_MS.forEach((delay) => setTimeout(postToken, delay));
  setInterval(postToken, PERIODIC_REFRESH_MS);

  window.addEventListener('message', (event) => {
    if (event.source === window && event.data?.type === REFRESH_MESSAGE) postToken();
  });
})();
