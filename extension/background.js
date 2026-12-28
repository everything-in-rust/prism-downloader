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
  archives: ["zip", "rar", "7z", "tar", "gz", "tgz", "xz", "txz", "bz2", "zst", "tzst"],
  installers: ["exe", "msi", "dmg", "pkg", "deb", "rpm", "appimage", "apk"],
  media: ["mp4", "mkv", "mov", "avi", "webm", "flv", "m3u8", "mp3", "flac", "wav", "m4a", "ogg", "opus"],
  images: ["iso", "img", "bin", "vhd", "vhdx", "png", "jpg", "jpeg", "webp", "gif", "bmp", "tiff"],
};

const handlingIds = new Set();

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
  const minBytes = Math.max(0, Number(settings.minSizeMB) || 0) * 1024 * 1024;
  const knownSize = item.totalBytes > 0 ? item.totalBytes : item.fileSize > 0 ? item.fileSize : 0;
  if (minBytes > 0 && knownSize > 0 && knownSize < minBytes) {
    return false;
  }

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
    const res = await fetch(`${PRISM_BASE}/api/health?ext=1`, {
      signal: controller.signal,
      headers: { "X-Prism-Extension": "1" },
    });
    clearTimeout(timer);
    if (!res.ok) return null;
    return res.json();
  } catch {
    return null;
  }
}

async function getCookieHeader(url) {
  if (!chrome.cookies || typeof chrome.cookies.getAll !== "function") return null;
  try {
    const cookies = await chrome.cookies.getAll({ url });
    if (!cookies || cookies.length === 0) return null;
    return cookies.map((c) => `${c.name}=${c.value}`).join("; ");
  } catch {
    return null;
  }
}

async function sendToPrism({ url, filename, referrer, connections, autoExtract, cookies, strict }) {
  const res = await fetch(`${PRISM_BASE}/api/downloads?ext=1`, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "X-Prism-Extension": "1",
    },
    body: JSON.stringify({
      url,
      filename: filename || null,
      referrer: referrer || null,
      cookies: cookies || null,
      strict: strict === true,
      connections: connections || null,
      auto_extract: typeof autoExtract === "boolean" ? autoExtract : null,
    }),
  });
  if (!res.ok) {
    let message = `Prism bridge returned HTTP ${res.status}`;
    try {
      const data = await res.json();
      if (data && data.error) message = data.error;
    } catch {
      // Keep the HTTP status message.
    }
    throw new Error(message);
  }
  return res.json();
}

function scheduleHeartbeat() {
  chrome.alarms.create("prism-heartbeat", { periodInMinutes: 0.5 });
  fetchPrismHealth();
}

chrome.runtime.onInstalled.addListener((details) => {
  chrome.contextMenus.create({
    id: "prism-download-link",
    title: "Download with Prism",
    contexts: ["link", "video", "audio", "image", "page"],
  });

  scheduleHeartbeat();

  if (details.reason === "install") {
    chrome.tabs.create({ url: chrome.runtime.getURL("setup.html") });
  }
});

chrome.runtime.onStartup.addListener(scheduleHeartbeat);
chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === "prism-heartbeat") {
    fetchPrismHealth();
  }
});

// Immediate ping whenever the service worker wakes up.
fetchPrismHealth();

chrome.contextMenus.onClicked.addListener(async (info) => {
  if (info.menuItemId !== "prism-download-link") return;
  const targetUrl = info.linkUrl || info.srcUrl || info.pageUrl;
  if (!targetUrl) return;
  const settings = await getSettings();
  try {
    const cookies = await getCookieHeader(targetUrl);
    await sendToPrism({
      url: targetUrl,
      referrer: info.pageUrl,
      cookies,
      strict: false,
      connections: settings.connections,
      autoExtract: settings.autoExtract,
    });
    chrome.notifications.create({
      type: "basic",
      iconUrl: chrome.runtime.getURL("icons/icon128.png"),
      title: "Sent to Prism Downloader",
      message: targetUrl,
    });
  } catch (err) {
    console.warn("Prism bridge unreachable:", err);
  }
});

chrome.downloads.onCreated.addListener(async (item) => {
  const rawUrl = item.finalUrl || item.url || "";
  if (
    !rawUrl.startsWith("http://") &&
    !rawUrl.startsWith("https://") &&
    !rawUrl.toLowerCase().startsWith("magnet:?")
  ) {
    return;
  }
  // Never intercept Prism Downloader's own GitHub Actions/Releases downloads.
  if (rawUrl.includes("open-sorcerer-lab/prism-downloader") || rawUrl.includes("prism-downloader-")) {
    return;
  }
  if (handlingIds.has(item.id)) return;

  const settings = await getSettings();
  if (!settings.interceptEnabled) return;
  if (!matchesRule(item, settings)) return;

  // Pause Chrome's download immediately so it doesn't waste bandwidth while checking Prism.
  handlingIds.add(item.id);
  let paused = false;
  try {
    const health = await fetchPrismHealth();
    if (!health || health.autopilot_enabled === false) {
      return;
    }

    try {
      await chrome.downloads.pause(item.id);
      paused = true;
    } catch {
      // Some downloads cannot be paused before metadata finishes; cancel handles them below.
    }

    const cookies = await getCookieHeader(rawUrl);
    await sendToPrism({
      url: rawUrl,
      filename: item.filename ? item.filename.split(/[\\/]/).pop() : null,
      referrer: item.referrer || null,
      cookies,
      // Browser handoffs expect a real file: reject HTML/login/challenge pages so Chrome finishes them.
      strict: true,
      connections: settings.connections,
      autoExtract: settings.autoExtract,
    });

    // Fully stop and remove the duplicate download from Chrome so only Prism downloads it!
    await chrome.downloads.cancel(item.id);
    await chrome.downloads.erase({ id: item.id });
    paused = false;
  } catch (err) {
    console.warn("Prism declined this download, resuming browser download:", err?.message || err);
    if (paused) {
      try {
        await chrome.downloads.resume(item.id);
      } catch {
        // Ignore if already completed/canceled.
      }
    }
  } finally {
    setTimeout(() => handlingIds.delete(item.id), 5000);
  }
});

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg?.type === "SEND_URL") {
    getSettings().then(async (settings) => {
      try {
        const cookies = await getCookieHeader(msg.payload.url);
        const data = await sendToPrism({
          ...msg.payload,
          cookies,
          strict: false,
          connections: settings.connections,
          autoExtract: settings.autoExtract,
        });
        sendResponse({ ok: true, data });
      } catch (err) {
        sendResponse({ ok: false, error: err.message });
      }
    });
    return true;
  }
  if (msg?.type === "CHECK_STATUS") {
    fetchPrismHealth().then((health) => sendResponse({ health }));
    return true;
  }
});
