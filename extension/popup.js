const PRISM_BASE = "http://127.0.0.1:41920";

const statusDot = document.getElementById("statusDot");
const statusText = document.getElementById("statusText");
const autopilotDesc = document.getElementById("autopilotDesc");
const interceptToggle = document.getElementById("interceptToggle");
const ruleSummary = document.getElementById("ruleSummary");
const openSetupBtn = document.getElementById("openSetupBtn");
const addForm = document.getElementById("addForm");
const urlInput = document.getElementById("urlInput");
const feedback = document.getElementById("feedback");
const downloadList = document.getElementById("downloadList");

async function loadSettings() {
  const s = await chrome.storage.sync.get({
    setupComplete: false,
    interceptEnabled: true,
    minSizeMB: 10,
    connections: 8,
    autoExtract: true,
  });
  interceptToggle.checked = s.interceptEnabled;

  if (!s.setupComplete) {
    ruleSummary.textContent = "Setup not finished";
    openSetupBtn.textContent = "Set up";
  } else {
    const sizeText = s.minSizeMB > 0 ? `${s.minSizeMB} MB+` : "All sizes";
    ruleSummary.textContent = `${sizeText} · ${s.connections} chunks${s.autoExtract ? " · Extract" : ""}`;
    openSetupBtn.textContent = "Rules";
  }
}

openSetupBtn.addEventListener("click", () => {
  chrome.tabs.create({ url: chrome.runtime.getURL("setup.html") });
});

interceptToggle.addEventListener("change", () => {
  chrome.storage.sync.set({ interceptEnabled: interceptToggle.checked });
});

addForm.addEventListener("submit", (e) => {
  e.preventDefault();
  const url = urlInput.value.trim();
  if (!url) return;
  feedback.textContent = "Sending to Prism...";

  chrome.runtime.sendMessage(
    { type: "SEND_URL", payload: { url } },
    (res) => {
      if (res?.ok) {
        urlInput.value = "";
        feedback.textContent = "Queued on autopilot.";
        refresh();
      } else {
        feedback.textContent = res?.error
          ? res.error
          : "Prism desktop is offline. Open the app first.";
      }
    }
  );
});

async function refresh() {
  try {
    const [healthRes, listRes] = await Promise.all([
      fetch(`${PRISM_BASE}/api/health?ext=1`, { headers: { "X-Prism-Extension": "1" } }),
      fetch(`${PRISM_BASE}/api/downloads?ext=1`, { headers: { "X-Prism-Extension": "1" } }),
    ]);
    if (!healthRes.ok || !listRes.ok) throw new Error("offline");

    const health = await healthRes.json();
    const items = await listRes.json();

    if (health.autopilot_enabled === false) {
      statusDot.className = "dot paused";
      statusText.textContent = "Paused";
      autopilotDesc.textContent = "Paused in Prism desktop";
    } else {
      statusDot.className = "dot online";
      statusText.textContent = "Linked";
      autopilotDesc.textContent = `${health.connections || 8} streams${health.auto_extract_zip ? " · Auto-extract ZIP" : ""}`;
    }

    if (!items.length) {
      downloadList.innerHTML = '<div class="empty">Standing by for browser downloads.</div>';
      return;
    }

    downloadList.innerHTML = items
      .slice(0, 8)
      .map((item) => {
        const pct = item.total_bytes
          ? Math.min(100, Math.round((item.downloaded_bytes / item.total_bytes) * 100))
          : 0;

        let statusClass = "active";
        let label = `${pct}%`;
        if (item.status === "completed") {
          statusClass = "done";
          label = "Done";
        } else if (item.status === "extracting") {
          statusClass = "extracting";
          label = "Extracting";
        } else if (item.status === "converting") {
          statusClass = "extracting";
          label = "Converting";
        } else if (item.status === "failed") {
          statusClass = "failed";
          label = "Failed";
        } else if (item.status === "downloading") {
          const speed = item.speed_bps > 0 ? ` · ${formatBytes(item.speed_bps)}/s` : "";
          const eta = item.eta_seconds > 0 ? ` · ${formatEta(item.eta_seconds)}` : "";
          label = `${pct}%${speed}${eta}`;
        }

        const showBar =
          item.status === "downloading" ||
          item.status === "queued" ||
          item.status === "extracting" ||
          item.status === "converting";

        let barHtml = "";
        if (showBar) {
          if (Array.isArray(item.segments) && item.segments.length > 1 && item.total_bytes > 0) {
            const chunks = item.segments
              .map((seg) => {
                const left = (seg.start / item.total_bytes) * 100;
                const width = (seg.downloaded / item.total_bytes) * 100;
                const cls = seg.stolen ? "chunk-fill stolen" : "chunk-fill";
                return `<div class="${cls}" style="left:${left.toFixed(2)}%;width:${width.toFixed(2)}%"></div>`;
              })
              .join("");
            barHtml = `<div class="bar chunk-bar">${chunks}</div>`;
          } else {
            barHtml = `<div class="bar"><div class="bar-fill ${item.status === "extracting" || item.status === "converting" ? "extracting" : ""}" style="width:${pct}%"></div></div>`;
          }
        }
        return `
          <div class="item">
            <div class="item-top">
              <span class="item-name" title="${escapeHtml(item.filename)}">${escapeHtml(item.filename)}</span>
              <span class="item-status ${statusClass}">${label}</span>
            </div>
            ${barHtml}
          </div>
        `;
      })
      .join("");
  } catch {
    statusDot.className = "dot";
    statusText.textContent = "Offline";
    autopilotDesc.textContent = "Open Prism desktop to link";
  }
}

function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let i = 0;
  let val = bytes;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i += 1;
  }
  return `${val.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

function formatEta(seconds) {
  if (seconds >= 3600) return `${Math.floor(seconds / 3600)}h ${Math.floor((seconds % 3600) / 60)}m`;
  if (seconds >= 60) return `${Math.floor(seconds / 60)}m ${seconds % 60}s`;
  return `${seconds}s`;
}

function escapeHtml(str) {
  return String(str || "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

loadSettings();
refresh();
setInterval(refresh, 1500);
