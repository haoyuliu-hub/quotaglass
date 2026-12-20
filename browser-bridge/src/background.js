// MIT-adapted from JoshuaWang2211/ai-quota-deck browser-bridge/src/background.js
const NATIVE_HOST = 'com.aiquotaisland.bridge';
const QUOTA_MESSAGE = 'ai-quota-island:quota';
const REFRESH_MESSAGE = 'ai-quota-island:refresh';
const REFRESH_ALARM = 'quotaglass-refresh';
const REFRESH_INTERVAL_MINUTES = 3;

let hostPort = null;

function expectedProvider(url) {
  if (typeof url !== 'string') return null;
  if (url.startsWith('https://gemini.google.com/')) return 'gemini';
  if (url.startsWith('https://grok.com/')) return 'grok';
  return null;
}

function validQuotaMessage(message, sender) {
  return (
    message?.type === QUOTA_MESSAGE &&
    message.version === 1 &&
    message.provider === expectedProvider(sender.url) &&
    sender.frameId === 0 &&
    Number.isInteger(message.observed_at) &&
    message.observed_at > 0 &&
    message.payload &&
    typeof message.payload === 'object'
  );
}

function connectHost() {
  if (hostPort) return hostPort;
  try {
    hostPort = chrome.runtime.connectNative(NATIVE_HOST);
    hostPort.onMessage.addListener(() => {});
    hostPort.onDisconnect.addListener(() => {
      void chrome.runtime.lastError;
      hostPort = null;
    });
    return hostPort;
  } catch {
    hostPort = null;
    return null;
  }
}

async function forwardQuota(message) {
  const port = connectHost();
  if (!port) return;
  const { type: _ignored, ...payload } = message;
  try {
    port.postMessage(payload);
  } catch {
    hostPort = null;
  }
}

function sendPing() {
  const port = connectHost();
  if (!port) return;
  try {
    port.postMessage({
      version: 1,
      provider: 'ping',
      observed_at: Math.floor(Date.now() / 1000),
      payload: { extension_version: chrome.runtime.getManifest().version },
    });
  } catch {
    hostPort = null;
  }
}

async function refreshOpenTabs() {
  sendPing();
  const tabs = await chrome.tabs.query({
    url: ['https://gemini.google.com/*', 'https://grok.com/*'],
  });
  for (const tab of tabs) {
    if (tab.id != null) {
      chrome.tabs.sendMessage(tab.id, { type: REFRESH_MESSAGE }, () => void chrome.runtime.lastError);
    }
  }
}

chrome.runtime.onMessage.addListener((message, sender) => {
  if (validQuotaMessage(message, sender)) {
    void forwardQuota(message);
  }
});

chrome.action.onClicked.addListener(() => {
  void refreshOpenTabs();
});

chrome.runtime.onInstalled.addListener(() => {
  void refreshOpenTabs();
});

chrome.runtime.onStartup.addListener(() => {
  void refreshOpenTabs();
});

chrome.alarms.create(REFRESH_ALARM, { periodInMinutes: REFRESH_INTERVAL_MINUTES });
chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === REFRESH_ALARM) void refreshOpenTabs();
});

sendPing();
