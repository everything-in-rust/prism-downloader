const PRISM_BASE = "http://127.0.0.1:41920";
const DEFAULT_SETTINGS = {
  setupComplete: false,
  interceptEnabled: true,
  minSizeMB: 10,
  connections: 8,
  allFileTypes: true,
  fileTypes: ["archives", "installers", "media", "images"],
  autoExtract: true,
};

const TYPE_EXTENSIONS = {
  archives: ["zip", "rar", "7z", "tar", "gz", "xz", "bz2", "zst"],
  installers: ["exe", "msi", "dmg", "pkg", "deb", "rpm", "appimage", "apk"],
  media: ["mp4", "mkv", "mov", "avi", "webm", "mp3", "flac", "wav", "m4a"],
  images: ["iso", "img", "bin", "vhd", "vhdx"],
};

const recentlyCanceled = new Set();

async function getSettings() {
  const stored = await chrome.storage.sync.get(DEFAULT_SETTINGS);
  return { ...DEFAULT_SETTINGS, ...stored };
}

function getFileExtension(item) {
  const raw = item.filename || item.finalUrl || item.url || "";
  const clean = raw.split("?")[0].split("#")[0];
  const last = clean.split(/[\\/]/).pop() || "";
  const dot = last.lastIndexOf(".");
  if (dot <= 0 || dot === last.length - 1) return "";
  return last.slice(dot + 1).toLowerCase();
}

function matchesRule(item, settings) {
  // Check minimum file size when browser already knows the byte length.
  const minBytes = Math.max(0, Number(settings.minSizeMB) || 0) * 1024 * 1024;
  const knownSize = item.totalBytes > 0 ? item.totalBytes : item.fileSize > 0 ? item.fileSize : 0;
  if (minBytes > 0 && knownSize > 0 && knownSize < minBytes) {
    return false;
  }

  // Check file type filter unless "all file types" is enabled.
  if (!settings.allFileTypes) {
    const allowedGroups = Array.isArray(settings.fileTypes) ? settings.fileTypes : [];
    const ext = getFileExtension(item);
    if (!ext) return false;
    const allowed = allowedGroups.some((group) => (TYPE_EXTENSIONS[group] || []).includes(ext));
    if (!allowed) return false;
  }

  return true;
}

async function fetchPrismHealth() {
  try {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 900);
    const res = await fetch(`${PRISM_BASE}/api/health`, { signal: controller.signal });
    clearTimeout(timer);
    if (!res.ok) return null;
    return res.json();
  } catch {
    return null;
  }
}

async function sendToPrism({ url, filename, referrer, connections, autoExtract }) {
  const res = await fetch(`${PRISM_BASE}/api/downloads`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      url,
      filename: filename || null,
      referrer: referrer || null,
      connections: connections || null,
      auto_extract: typeof autoExtract === "boolean" ? autoExtract : null,
    }),
  });
  if (!res.ok) {
    throw new Error(`Prism bridge returned HTTP ${res.status}`);
  }
  return res.json();
}

chrome.runtime.onInstalled.addListener((details) => {
  chrome.contextMenus.create({
    id: "prism-download-link",
    title: "Download with Prism",
    contexts: ["link"],
  });

  if (details.reason === "install") {
    chrome.tabs.create({ url: chrome.runtime.getURL("setup.html") });
  }
});

chrome.contextMenus.onClicked.addListener(async (info) => {
  if (info.menuItemId !== "prism-download-link" || !info.linkUrl) return;
  const settings = await getSettings();
  try {
    await sendToPrism({
      url: info.linkUrl,
      referrer: info.pageUrl,
      connections: settings.connections,
      autoExtract: settings.autoExtract,
    });
    chrome.notifications.create({
      type: "basic",
      iconUrl: "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI2NCIgaGVpZ2h0PSI2NCI+PHJlY3Qgd2lkdGg9IjY0IiBoZWlnaHQ9IjY0IiByeD0iMTQiIGZpbGw9IiMwYjBmMTciLz48cG9seWdvbiBwb2ludHM9IjMyLDE0IDUyLDUwIDEyLDUwIiBmaWxsPSJub25lIiBzdHJva2U9IiMyMmQzZWUiIHN0cm9rZS13aWR0aD0iNCIvPjwvc3ZnPg==",
      title: "Sent to Prism Downloader",
      message: info.linkUrl,
    });
  } catch (err) {
    console.warn("Prism bridge unreachable:", err);
  }
});

chrome.downloads.onCreated.addListener(async (item) => {
  if (!item.url || (!item.url.startsWith("http://") && !item.url.startsWith("https://"))) {
    return;
  }
  if (recentlyCanceled.has(item.id)) return;

  const settings = await getSettings();
  if (!settings.interceptEnabled) return;
  if (!matchesRule(item, settings)) return;

  // Respect desktop autopilot state: if app is closed or paused, let the browser handle it.
  const health = await fetchPrismHealth();
  if (!health || health.autopilot_enabled === false) return;

  const url = item.finalUrl || item.url;
  try {
    recentlyCanceled.add(item.id);
    await sendToPrism({
      url,
      filename: item.filename ? item.filename.split(/[\\/]/).pop() : null,
      referrer: item.referrer || null,
      connections: settings.connections,
      autoExtract: settings.autoExtract,
    });
    await chrome.downloads.cancel(item.id);
    await chrome.downloads.erase({ id: item.id });
  } catch (err) {
    console.warn("Failed to hand off download to Prism, keeping browser download:", err);
  } finally {
    setTimeout(() => recentlyCanceled.delete(item.id), 5000);
  }
});

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg?.type === "SEND_URL") {
    getSettings().then((settings) => {
      sendToPrism({
        ...msg.payload,
        connections: settings.connections,
        autoExtract: settings.autoExtract,
      })
        .then((data) => sendResponse({ ok: true, data }))
        .catch((err) => sendResponse({ ok: false, error: err.message }));
    });
    return true;
  }
  if (msg?.type === "CHECK_STATUS") {
    fetchPrismHealth().then((health) => sendResponse({ health }));
    return true;
  }
});
