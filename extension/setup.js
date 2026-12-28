const PRISM_BASE = "http://127.0.0.1:41920";

const DEFAULTS = {
  setupComplete: false,
  interceptEnabled: true,
  minSizeMB: 10,
  connections: 8,
  allFileTypes: true,
  fileTypes: ["archives", "installers", "media", "images"],
  autoExtract: true,
};

const setupPanel = document.getElementById("setupPanel");
const donePanel = document.getElementById("donePanel");
const setupForm = document.getElementById("setupForm");
const minSizeSelect = document.getElementById("minSizeSelect");
const customWrap = document.getElementById("customWrap");
const customSizeInput = document.getElementById("customSizeInput");
const connectionsSelect = document.getElementById("connectionsSelect");
const allTypesCheck = document.getElementById("allTypesCheck");
const typeGrid = document.getElementById("typeGrid");
const autoExtractCheck = document.getElementById("autoExtractCheck");
const bridgeLine = document.getElementById("bridgeLine");
const summaryText = document.getElementById("summaryText");
const editRulesBtn = document.getElementById("editRulesBtn");

const PRESET_SIZES = new Set([0, 5, 10, 25, 50, 100]);

async function loadCurrent() {
  const s = { ...DEFAULTS, ...(await chrome.storage.sync.get(DEFAULTS)) };

  if (PRESET_SIZES.has(s.minSizeMB)) {
    minSizeSelect.value = String(s.minSizeMB);
    customWrap.classList.add("hidden");
  } else {
    minSizeSelect.value = "custom";
    customSizeInput.value = String(s.minSizeMB);
    customWrap.classList.remove("hidden");
  }

  connectionsSelect.value = String(s.connections);
  allTypesCheck.checked = s.allFileTypes;
  typeGrid.classList.toggle("hidden", s.allFileTypes);

  const typeSet = new Set(s.fileTypes || DEFAULTS.fileTypes);
  document.querySelectorAll('input[data-type]').forEach((box) => {
    box.checked = typeSet.has(box.dataset.type);
  });

  autoExtractCheck.checked = s.autoExtract;
}

minSizeSelect.addEventListener("change", () => {
  customWrap.classList.toggle("hidden", minSizeSelect.value !== "custom");
});

allTypesCheck.addEventListener("change", () => {
  typeGrid.classList.toggle("hidden", allTypesCheck.checked);
});

setupForm.addEventListener("submit", async (e) => {
  e.preventDefault();

  const minSizeMB =
    minSizeSelect.value === "custom"
      ? Math.max(1, Number(customSizeInput.value) || 10)
      : Number(minSizeSelect.value) || 0;

  const connections = Number(connectionsSelect.value) || 8;
  const allFileTypes = allTypesCheck.checked;
  const fileTypes = Array.from(document.querySelectorAll("input[data-type]:checked")).map(
    (el) => el.dataset.type
  );
  const autoExtract = autoExtractCheck.checked;

  await chrome.storage.sync.set({
    setupComplete: true,
    interceptEnabled: true,
    minSizeMB,
    connections,
    allFileTypes,
    fileTypes,
    autoExtract,
  });

  const sizeLabel = minSizeMB > 0 ? `${minSizeMB} MB+` : "all sizes";
  const typeLabel = allFileTypes ? "all file types" : `${fileTypes.length} file type group(s)`;
  summaryText.textContent = `Catching ${sizeLabel} (${typeLabel}) with ${connections} parallel chunks${
    autoExtract ? " and auto-extracting ZIP archives" : ""
  }. You can close this tab now.`;

  setupPanel.classList.add("hidden");
  donePanel.classList.remove("hidden");
});

editRulesBtn.addEventListener("click", () => {
  donePanel.classList.add("hidden");
  setupPanel.classList.remove("hidden");
});

async function checkBridge() {
  try {
    const res = await fetch(`${PRISM_BASE}/api/health?ext=1`, {
      headers: { "X-Prism-Extension": "1" },
    });
    if (res.ok) {
      bridgeLine.textContent = "Prism desktop app is linked and verified!";
      bridgeLine.className = "bridge-line ok";
      return;
    }
  } catch {
    // Offline
  }
  bridgeLine.textContent = "Waiting for Prism desktop app — open it to complete linking.";
  bridgeLine.className = "bridge-line";
}

loadCurrent();
checkBridge();
setInterval(checkBridge, 1500);
