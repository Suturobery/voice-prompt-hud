# Voice Prompt HUD

A lightweight, **iOS Liquid Glass** floating desktop voice-to-prompt HUD built with **Tauri v2**, **Rust**, and **TypeScript** — designed for **Game Developers, Web Developers, and Software Engineers** who speak **Tagalog, Taglish, English, Bisaya/Cebuano, or mixed technical speech**.

Speak naturally, let the AI recover phonetic typos and structure your intent into a crisp, agent-ready English prompt, and **1-click Send & Auto-Paste** straight into VS Code, Godot, T3 Code, Claude Code, Codex, or any active window.

---

## Features

- **iOS Liquid Glass Floating Orb & Radial Menu**
  - Always-on-top frosted glass circular mic orb with a Siri-style luminous aura.
  - Draggable anywhere on your desktop with strict screen-edge clamping and automatic **left/right radial flip** so the 4 circular quick buttons (**Record**, **Open Sheet**, **Cycle Mode**, **Settings**) always fan out cleanly toward the open screen.
  - Custom frosted-glass hover labels positioned away from your mouse cursor.
- **Zero-Friction 1-Click Orb Flow**
  - **Idle** (Mic icon) → Click to open radial menu or press `Alt + Space` (`Ctrl + Shift + Space` fallback).
  - **Recording** (Pulsing Red Stop icon) → Click orb or press `Alt + Space` to stop.
  - **Processing** (Spinning Amber icon) → Transcribes and refines your prompt.
  - **Ready** (Luminous Blue Send icon) → **Click the orb once** to copy & auto-paste directly into your active window.
- **Multilingual & All-Around Developer Skill Detection**
  - Understands **Tagalog, Taglish, English, Bisaya/Cebuano**, and recovers phonetic ASR mishearings from context.
  - Auto-detects whether you're talking about **Game Dev** (Godot 4, GDScript, Unity, shaders, TileMap, pixel art), **Web Dev** (TypeScript, React, Next.js, Tailwind, APIs), **Software/Backend** (Rust, Tauri, Python, Node.js, SQL, Git), or **UI/UX Design**.
- **Multi-Key Auto-Rotation & Automatic Provider Fallback**
  - Supports **Groq** (`whisper-large-v3` + `openai/gpt-oss-120b`) and **Google Gemini** (`gemini-2.5-flash` direct audio).
  - Paste multiple free API keys (one per line) for automatic rotation on rate limits (`429`) or quota errors.
  - Automatically falls back from your primary provider to your backup provider if all primary keys fail.
  - Built-in **Test Key** button in Settings to verify keys and latency.
- **Prompt History & Windows Auto-Start**
  - Recalls your last 8 refined prompts from the Glass Sheet **History** panel.
  - Optional **Launch automatically when Windows starts** toggle in Settings.

---

## Tech Stack

- **Desktop Shell & Backend:** [Tauri v2](https://v2.tauri.app/) + Rust (`cpal`, `hound`, `reqwest`, `arboard`, `enigo`, `tauri-plugin-global-shortcut`)
- **Frontend:** TypeScript + Vite + Vanilla CSS (GPU-accelerated iOS Liquid Glass UI, pure vector SVG icons)
- **AI Providers:** Groq (`whisper-large-v3` + `openai/gpt-oss-120b`) & Google Gemini (`gemini-2.5-flash`)

---

## Getting Started (Development)

### Prerequisites
- [Node.js](https://nodejs.org/) (v18+)
- [Rust](https://rustup.rs/) (stable toolchain)
- Windows 10/11 (WebView2 runtime)

### Run Locally
```bash
npm install
npm run tauri dev
```

### Build Standalone Windows Installer
```bash
npm run tauri build
```
The installers are generated in:
- `src-tauri/target/release/bundle/nsis/voice-prompt-hud_0.1.0_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/voice-prompt-hud_0.1.0_x64_en-US.msi`

---

## Configuration

Your API keys and custom glossary are stored **locally** in your OS config folder (`%APPDATA%\com.client.voice-prompt-hud\settings.json` and `glossary.json`) and are never committed to the repository.

1. Right-click the floating orb (or click **Orb → Settings**).
2. Choose **Groq** or **Gemini** and paste one or more API keys (one per line).
3. Click **Test Key** to verify, then **Save Settings**.

---

## License

MIT License — see [LICENSE](LICENSE) for details.
