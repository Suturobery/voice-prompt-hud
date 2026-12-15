import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

interface HudPayload {
  status: string;
  raw: string;
  refined: string;
}

interface AppSettings {
  provider: string;
  gemini_api_key: string;
  gemini_model: string;
  groq_api_key: string;
  groq_llm_model: string;
  mode: string;
  auto_paste: boolean;
  auto_start: boolean;
}

interface Glossary {
  whisper_bias_terms: string[];
  mappings: Record<string, string>;
}

interface BootstrapData {
  settings: AppSettings;
  glossary: Glossary;
  shortcut_label: string;
  config_path: string;
}

type ViewMode = "bubble" | "radial" | "sheet";

const orbDock = document.getElementById("orb-dock") as HTMLDivElement;
const orbTooltip = document.getElementById("orb-tooltip") as HTMLDivElement;
const mainOrb = document.getElementById("main-orb") as HTMLButtonElement;
const orbIconMic = document.getElementById("orb-icon-mic") as unknown as SVGElement;
const orbIconStop = document.getElementById("orb-icon-stop") as unknown as SVGElement;
const orbIconSpin = document.getElementById("orb-icon-spin") as unknown as SVGElement;
const orbIconSend = document.getElementById("orb-icon-send") as unknown as SVGElement;

const orbitRecBtn = document.getElementById("orbit-rec-btn") as HTMLButtonElement;
const orbitHudBtn = document.getElementById("orbit-hud-btn") as HTMLButtonElement;
const orbitModeBtn = document.getElementById("orbit-mode-btn") as HTMLButtonElement;
const orbitSettingsBtn = document.getElementById("orbit-settings-btn") as HTMLButtonElement;

const hud = document.getElementById("hud") as HTMLDivElement;
const statusText = document.getElementById("status-text") as HTMLSpanElement;
const shortcutPill = document.getElementById("shortcut-pill") as HTMLSpanElement;
const rawText = document.getElementById("raw-text") as HTMLDivElement;
const refinedBox = document.getElementById("refined-box") as HTMLTextAreaElement;

const modeSelect = document.getElementById("mode-select") as HTMLSelectElement;
const recBtn = document.getElementById("rec-btn") as HTMLButtonElement;
const settingsBtn = document.getElementById("settings-btn") as HTMLButtonElement;
const closeBtn = document.getElementById("close-btn") as HTMLButtonElement;
const historyBtn = document.getElementById("history-btn") as HTMLButtonElement;
const historyPanel = document.getElementById("history-panel") as HTMLDivElement;
const copyBtn = document.getElementById("copy-btn") as HTMLButtonElement;
const copyLabel = document.getElementById("copy-label") as HTMLSpanElement;
const injectBtn = document.getElementById("inject-btn") as HTMLButtonElement;

const settingsPanel = document.getElementById("settings-panel") as HTMLDivElement;
const providerSelect = document.getElementById("provider-select") as HTMLSelectElement;
const geminiKeyWrap = document.getElementById("gemini-key-wrap") as HTMLLabelElement;
const geminiModelWrap = document.getElementById("gemini-model-wrap") as HTMLLabelElement;
const groqKeyWrap = document.getElementById("groq-key-wrap") as HTMLLabelElement;
const groqModelWrap = document.getElementById("groq-model-wrap") as HTMLLabelElement;

const geminiKeyInput = document.getElementById("gemini-key-input") as HTMLTextAreaElement;
const geminiModelInput = document.getElementById("gemini-model-input") as HTMLInputElement;
const groqKeyInput = document.getElementById("groq-key-input") as HTMLTextAreaElement;
const groqModelInput = document.getElementById("groq-model-input") as HTMLInputElement;
const autopasteCheck = document.getElementById("autopaste-check") as HTMLInputElement;
const autostartCheck = document.getElementById("autostart-check") as HTMLInputElement;
const glossaryEditor = document.getElementById("glossary-editor") as HTMLTextAreaElement;
const testKeyBtn = document.getElementById("test-key-btn") as HTMLButtonElement;
const saveSettingsBtn = document.getElementById("save-settings-btn") as HTMLButtonElement;
const saveStatus = document.getElementById("save-status") as HTMLSpanElement;

let currentSettings: AppSettings | null = null;
let settingsOpen = false;
let historyOpen = false;
let currentStatus = "idle";
let viewMode: ViewMode = "bubble";
let isLeftSide = false;

const HISTORY_KEY = "voice_prompt_hud_history_v1";
function loadHistory(): string[] {
  try {
    const raw = localStorage.getItem(HISTORY_KEY);
    return raw ? (JSON.parse(raw) as string[]) : [];
  } catch {
    return [];
  }
}

function pushHistory(text: string): void {
  const clean = text.trim();
  if (!clean) return;
  const list = [clean, ...loadHistory().filter((item) => item !== clean)].slice(0, 8);
  try {
    localStorage.setItem(HISTORY_KEY, JSON.stringify(list));
  } catch {
    // ignore storage quota errors
  }
  renderHistory();
}

function renderHistory(): void {
  const list = loadHistory();
  historyPanel.innerHTML = "";
  if (list.length === 0) {
    const empty = document.createElement("div");
    empty.className = "hint";
    empty.textContent = "No recent prompts yet.";
    historyPanel.appendChild(empty);
    return;
  }
  for (const item of list) {
    const btn = document.createElement("button");
    btn.className = "history-item";
    btn.textContent = item;
    btn.title = item;
    btn.addEventListener("click", () => {
      refinedBox.value = item;
      refinedBox.focus();
      refinedBox.select();
      historyOpen = false;
      historyPanel.classList.add("hidden");
    });
    historyPanel.appendChild(btn);
  }
}

async function syncOrbSide(): Promise<void> {
  try {
    const nextLeft = await invoke<boolean>("clamp_orb_window", { isLeftSide });
    isLeftSide = nextLeft;
    orbDock.classList.toggle("side-left", isLeftSide);
  } catch {
    // ignore if window metrics are temporarily unavailable
  }
}

function showOrbTip(text: string): void {
  orbTooltip.textContent = text;
  orbTooltip.classList.add("visible");
}

function hideOrbTip(): void {
  orbTooltip.classList.remove("visible");
}

function getOrbLabel(): string {
  if (currentStatus === "recording") return "Stop Recording";
  if (currentStatus === "processing") return "Refining...";
  if (currentStatus === "ready") return "Send & Paste";
  return viewMode === "radial" ? "Close Menu" : "Voice Menu";
}

function getModeLabel(mode: string): string {
  return mode === "coding" ? "Coding" : mode === "asset" ? "Asset" : "Chat";
}

function syncOrbIcons(): void {
  const isMic = currentStatus !== "recording" && currentStatus !== "processing" && currentStatus !== "ready";
  orbIconMic.classList.remove("hidden");
  orbIconStop.classList.remove("hidden");
  orbIconSpin.classList.remove("hidden");
  orbIconSend.classList.remove("hidden");

  orbIconMic.classList.toggle("morph-out", !isMic);
  orbIconStop.classList.toggle("morph-out", currentStatus !== "recording");
  orbIconSpin.classList.toggle("morph-out", currentStatus !== "processing");
  orbIconSend.classList.toggle("morph-out", currentStatus !== "ready");
}

function applyViewMode(mode: ViewMode): void {
  viewMode = mode;
  const isSheet = mode === "sheet";
  const isRadial = mode === "radial";

  hud.className = `hud ${currentStatus}${isSheet ? "" : " hidden"}`;
  orbDock.className = `orb-dock ${currentStatus}${isLeftSide ? " side-left" : ""}${isRadial ? " radial-open" : ""}${isSheet ? " hidden" : ""}`;
  syncOrbIcons();
}

function syncModeBadge(mode: string): void {
  orbitModeBtn.classList.remove("mode-coding", "mode-asset", "mode-general");
  orbitModeBtn.classList.add(`mode-${mode}`);
}

function syncProviderFields(): void {
  const isGroq = providerSelect.value === "groq";
  geminiKeyWrap.classList.toggle("hidden", isGroq);
  geminiModelWrap.classList.toggle("hidden", isGroq);
  groqKeyWrap.classList.toggle("hidden", !isGroq);
  groqModelWrap.classList.toggle("hidden", !isGroq);
}

async function toggleSettings(force?: boolean): Promise<void> {
  settingsOpen = typeof force === "boolean" ? force : !settingsOpen;
  settingsPanel.classList.toggle("hidden", !settingsOpen);
  await invoke("set_hud_expanded", { expanded: settingsOpen });
}

async function sendCurrentPrompt(): Promise<void> {
  const text = refinedBox.value.trim();
  if (!text) return;
  if (settingsOpen) {
    await toggleSettings(false);
  }
  await invoke("inject_prompt", { text });
  currentStatus = "idle";
  statusText.textContent = "Ready";
  applyViewMode("bubble");
}

async function init(): Promise<void> {
  const data = await invoke<BootstrapData>("get_bootstrap");
  currentSettings = data.settings;

  shortcutPill.textContent = data.shortcut_label;
  modeSelect.value = data.settings.mode;
  syncModeBadge(data.settings.mode);
  providerSelect.value = data.settings.provider;
  geminiKeyInput.value = data.settings.gemini_api_key;
  geminiModelInput.value = data.settings.gemini_model;
  groqKeyInput.value = data.settings.groq_api_key;
  groqModelInput.value = data.settings.groq_llm_model;
  autopasteCheck.checked = data.settings.auto_paste;
  autostartCheck.checked = Boolean(data.settings.auto_start);
  glossaryEditor.value = JSON.stringify(data.glossary, null, 2);
  renderHistory();

  syncProviderFields();
  applyViewMode("bubble");
  await syncOrbSide();

  // Keep side detection in sync automatically whenever the user drags the orb
  let moveTimer: number | undefined;
  void getCurrentWindow().onMoved(() => {
    window.clearTimeout(moveTimer);
    moveTimer = window.setTimeout(() => {
      if (viewMode !== "sheet") {
        void syncOrbSide();
      }
    }, 120);
  });

  const hasKey =
    (data.settings.provider === "gemini" && data.settings.gemini_api_key.trim().length > 0) ||
    (data.settings.provider === "groq" && data.settings.groq_api_key.trim().length > 0);

  if (!hasKey) {
    rawText.textContent = `Ready (${data.shortcut_label}). Open Settings to add your Gemini or Groq API key.`;
  } else {
    rawText.textContent = `Press ${data.shortcut_label} (or click the orb) and speak in Tagalog, English, or Taglish...`;
  }
}

listen<HudPayload>("hud-state", (event) => {
  const { status, raw, refined } = event.payload;
  currentStatus = status;
  statusText.textContent = status;
  rawText.textContent = raw;
  refinedBox.value = refined;
  applyViewMode(viewMode);

  if (status === "ready") {
    pushHistory(refined);
    if (viewMode === "sheet") {
      refinedBox.focus();
      refinedBox.select();
    }
  }
});

listen<string>("hud-mode", (event) => {
  if (event.payload === "sheet-settings") {
    settingsOpen = true;
    settingsPanel.classList.remove("hidden");
    applyViewMode("sheet");
    return;
  }
  const next: ViewMode =
    event.payload === "bubble" || event.payload === "radial" || event.payload === "sheet"
      ? (event.payload as ViewMode)
      : "bubble";
  if (next !== "sheet" && settingsOpen) {
    settingsOpen = false;
    settingsPanel.classList.add("hidden");
  }
  applyViewMode(next);
});

// Drag-vs-Click support on the Main Glass Orb (drag > 5px moves window, quick click triggers action)
let dragStartX = 0;
let dragStartY = 0;
let isPointerDown = false;
let didDrag = false;

mainOrb.addEventListener("mousedown", (e) => {
  if (e.button !== 0) return;
  isPointerDown = true;
  didDrag = false;
  dragStartX = e.clientX;
  dragStartY = e.clientY;
});

window.addEventListener("mousemove", async (e) => {
  if (!isPointerDown || didDrag) return;
  const dx = e.clientX - dragStartX;
  const dy = e.clientY - dragStartY;
  if (Math.hypot(dx, dy) > 5) {
    didDrag = true;
    isPointerDown = false;
    hideOrbTip();
    if (viewMode === "radial") {
      applyViewMode("bubble");
    }
    try {
      await getCurrentWindow().startDragging();
    } finally {
      // Windows swallows mouseup during native drag, so reset didDrag immediately
      // and clamp/sync side right after drop so the very next click works!
      window.setTimeout(() => {
        didDrag = false;
        void syncOrbSide();
      }, 60);
    }
  }
});

window.addEventListener("mouseup", () => {
  isPointerDown = false;
});

// Main Glass Orb: smart single-click behavior
mainOrb.addEventListener("click", async () => {
  if (didDrag) {
    didDrag = false;
    return;
  }
  if (currentStatus === "recording") {
    await invoke("toggle_recording");
    return;
  }
  if (currentStatus === "processing") {
    return;
  }
  if (currentStatus === "ready") {
    // 1-click Send & Paste directly from the orb!
    await sendCurrentPrompt();
    return;
  }
  // Idle/error: detect which side of screen we're on, then toggle radial buttons smoothly
  await syncOrbSide();
  applyViewMode(viewMode === "radial" ? "bubble" : "radial");
});

// Right-click the orb anytime to open the full iOS Liquid Glass Sheet
mainOrb.addEventListener("contextmenu", async (e) => {
  e.preventDefault();
  await invoke("expand_hud");
});

// Custom iOS Glass Hover Labels (never blocked by mouse cursor)
mainOrb.addEventListener("mouseenter", () => showOrbTip(getOrbLabel()));
mainOrb.addEventListener("mouseleave", hideOrbTip);

orbitRecBtn.addEventListener("mouseenter", () => showOrbTip("Record Voice"));
orbitRecBtn.addEventListener("mouseleave", hideOrbTip);

orbitHudBtn.addEventListener("mouseenter", () => showOrbTip("Open Sheet"));
orbitHudBtn.addEventListener("mouseleave", hideOrbTip);

orbitModeBtn.addEventListener("mouseenter", () => {
  const m = currentSettings?.mode ?? "coding";
  showOrbTip(`Mode: ${getModeLabel(m)}`);
});
orbitModeBtn.addEventListener("mouseleave", hideOrbTip);

orbitSettingsBtn.addEventListener("mouseenter", () => showOrbTip("Settings"));
orbitSettingsBtn.addEventListener("mouseleave", hideOrbTip);

orbitRecBtn.addEventListener("click", async () => {
  hideOrbTip();
  applyViewMode("bubble");
  await invoke("toggle_recording");
});

orbitHudBtn.addEventListener("click", async () => {
  hideOrbTip();
  await invoke("expand_hud");
});

orbitModeBtn.addEventListener("click", async () => {
  if (!currentSettings) return;
  const order = ["coding", "asset", "general"];
  const next = order[(order.indexOf(currentSettings.mode) + 1) % order.length];
  currentSettings.mode = next;
  modeSelect.value = next;
  syncModeBadge(next);
  showOrbTip(`Mode: ${getModeLabel(next)}`);
  await invoke("save_app_settings", { settings: currentSettings });
});

orbitSettingsBtn.addEventListener("click", async () => {
  hideOrbTip();
  await invoke("open_settings");
});

providerSelect.addEventListener("change", syncProviderFields);

modeSelect.addEventListener("change", async () => {
  if (!currentSettings) return;
  currentSettings.mode = modeSelect.value;
  syncModeBadge(modeSelect.value);
  await invoke("save_app_settings", { settings: currentSettings });
});

recBtn.addEventListener("click", async () => {
  await invoke("toggle_recording");
});

settingsBtn.addEventListener("click", async () => {
  await toggleSettings();
});

closeBtn.addEventListener("click", async () => {
  if (settingsOpen) {
    await toggleSettings(false);
  }
  await invoke("hide_hud");
});

historyBtn.addEventListener("click", () => {
  historyOpen = !historyOpen;
  if (historyOpen) {
    renderHistory();
  }
  historyPanel.classList.toggle("hidden", !historyOpen);
});

copyBtn.addEventListener("click", async () => {
  const text = refinedBox.value.trim();
  if (!text) return;
  await invoke("copy_prompt", { text });
  copyLabel.textContent = "Copied";
  setTimeout(() => {
    copyLabel.textContent = "Copy";
  }, 1000);
});

injectBtn.addEventListener("click", async () => {
  await sendCurrentPrompt();
});

testKeyBtn.addEventListener("click", async () => {
  const provider = providerSelect.value;
  const keys = provider === "groq" ? groqKeyInput.value : geminiKeyInput.value;
  saveStatus.style.color = "#38bdf8";
  saveStatus.textContent = "Testing API key(s)...";
  try {
    const msg = await invoke<string>("test_api_keys", { provider, keys });
    saveStatus.style.color = "#4ade80";
    saveStatus.textContent = msg;
  } catch (err) {
    saveStatus.style.color = "#fb7185";
    saveStatus.textContent = String(err);
  }
});

saveSettingsBtn.addEventListener("click", async () => {
  saveStatus.style.color = "#4ade80";
  try {
    const parsedGlossary = JSON.parse(glossaryEditor.value) as Glossary;
    const updated: AppSettings = {
      provider: providerSelect.value,
      gemini_api_key: geminiKeyInput.value.trim(),
      gemini_model: geminiModelInput.value.trim() || "gemini-2.5-flash",
      groq_api_key: groqKeyInput.value.trim(),
      groq_llm_model: groqModelInput.value.trim() || "openai/gpt-oss-120b",
      mode: modeSelect.value,
      auto_paste: autopasteCheck.checked,
      auto_start: autostartCheck.checked,
    };

    await invoke("save_app_settings", { settings: updated });
    await invoke("save_app_glossary", { glossary: parsedGlossary });
    currentSettings = updated;

    saveStatus.textContent = "Saved! Ready to record.";
    setTimeout(async () => {
      saveStatus.textContent = "";
      await toggleSettings(false);
    }, 800);
  } catch (err) {
    saveStatus.style.color = "#fb7185";
    saveStatus.textContent = `Save error: ${String(err)}`;
  }
});

window.addEventListener("keydown", async (e) => {
  if (e.key === "Escape") {
    if (settingsOpen) {
      await toggleSettings(false);
    } else {
      await invoke("hide_hud");
    }
  } else if (e.key === "Enter" && !e.shiftKey && document.activeElement === refinedBox) {
    e.preventDefault();
    await sendCurrentPrompt();
  }
});

void init();
