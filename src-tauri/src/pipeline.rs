use crate::config::{AppSettings, Glossary};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct RefinedOutput {
    pub raw: String,
    pub refined: String,
}

#[derive(Deserialize)]
struct GeminiJsonPair {
    raw: String,
    refined: String,
}

fn build_system_prompt(mode: &str, glossary: &Glossary) -> String {
    let mode_guidance = match mode {
        "asset" => {
            "TARGET MODE: 2D Pixel-Art / Game Asset / Visual Design.\n\
             Make dimensions, palette, lighting, perspective, animation frames, style, and visual constraints crystal clear."
        }
        "general" => {
            "TARGET MODE: General Assistant & Communication.\n\
             Produce a clear, natural, direct English prompt that faithfully preserves every nuance of the speaker's request."
        }
        _ => {
            "TARGET MODE: All-Around Developer Agent (Software Dev, Web Dev, Game Dev, UI/UX, DevOps).\n\
             Auto-detect the exact technical domain from what the speaker is talking about and use accurate terminology:\n\
             - Game Dev: Godot 4, GDScript, Unity, C#, TileMapLayer, SpriteFrames, shaders, colliders, physics, state machines, HUD/UI, pixel art.\n\
             - Web Dev: TypeScript, JavaScript, React, Next.js, Vue, HTML/CSS, Tailwind, Vite, REST/GraphQL APIs, responsive design, auth, databases.\n\
             - Software / Desktop / Backend: Rust, Tauri, Python, Node.js, SQL, Git, Docker, CLI tools, debugging, refactoring, performance, architecture.\n\
             - UI/UX Design: layout spacing, glassmorphism, animations, hover states, accessibility, micro-interactions.\n\
             Make the instruction concrete, technically precise, and immediately actionable for an AI coding agent."
        }
    };

    let glossary_json = serde_json::to_string_pretty(glossary).unwrap_or_else(|_| "{}".into());

    format!(
        "You are an expert Multilingual Voice-to-Prompt Refiner for a developer who speaks Tagalog, Taglish, English, or other languages/dialects (such as Bisaya/Cebuano or mixed technical speech).\n\
         Your job is to auto-detect the spoken language and technical topic, then turn natural or messy voice transcripts into a clear, well-structured, agent-ready English prompt.\n\n\
         {mode_guidance}\n\n\
         STRICT RULES:\n\
         1. MULTILINGUAL & PHONETIC ASR RECOVERY: Speech-to-text often mishears Tagalog, Taglish, Filipino-accented English, or technical terms phonetically (e.g., \"19 dihan\" -> \"naintindihan\", \"voice prab\" -> \"voice prompt\", \"nagtrayako\" -> \"nag-try ako\", \"botods\" -> \"buttons\", \"mold\" -> \"mode\"). Always infer the speaker's true intended words from phonetic similarity and full sentence context.\n\
         2. AUTO-DETECT DOMAIN & INTENT: Identify what the speaker is specifically working on (game dev, web dev, software engineering, UI/UX, debugging, planning, etc.) and output a sharp, unambiguous English prompt tailored to that domain.\n\
         3. ZERO INTENT DRIFT: Preserve the speaker's exact intent, constraints, and scope. Never invent unrelated features they did not ask for.\n\
         4. RESOLVE SELF-CORRECTIONS: If the speaker corrects themselves mid-sentence (e.g., \"gawing 32x32... ay hindi, 16x16 pala\"), output ONLY the final corrected intent (\"16x16\").\n\
         5. STRIP FILLERS: Remove hesitation words (\"parang\", \"ano\", \"kumbaga\", \"uhm\", \"like\") while keeping all meaningful details intact.\n\
         6. CUSTOM GLOSSARY (apply when relevant):\n\
         {glossary_json}"
    )
}

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

static GROQ_KEY_IDX: AtomicUsize = AtomicUsize::new(0);
static GEMINI_KEY_IDX: AtomicUsize = AtomicUsize::new(0);

pub fn parse_api_keys(raw: &str) -> Vec<String> {
    raw.split(|c| c == '\n' || c == '\r' || c == ',' || c == ';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub async fn process_audio(
    wav_bytes: Vec<u8>,
    settings: &AppSettings,
    glossary: &Glossary,
) -> Result<RefinedOutput, String> {
    let kb = wav_bytes.len() as f32 / 1024.0;
    let groq_keys = parse_api_keys(&settings.groq_api_key);
    let gemini_keys = parse_api_keys(&settings.gemini_api_key);

    if groq_keys.is_empty() && gemini_keys.is_empty() {
        return Ok(RefinedOutput {
            raw: format!("Captured {kb:.1} KB WAV audio (No API key configured yet)."),
            refined: "Open Settings and paste one or more Groq or Gemini API keys to activate voice refinement.".into(),
        });
    }

    let order: [&str; 2] = if settings.provider == "groq" {
        ["groq", "gemini"]
    } else {
        ["gemini", "groq"]
    };

    let mut errors: Vec<String> = Vec::new();

    for provider in order {
        let (keys, counter) = if provider == "groq" {
            (&groq_keys, &GROQ_KEY_IDX)
        } else {
            (&gemini_keys, &GEMINI_KEY_IDX)
        };

        if keys.is_empty() {
            continue;
        }

        let start_idx = counter.load(Ordering::Relaxed) % keys.len();
        for offset in 0..keys.len() {
            let idx = (start_idx + offset) % keys.len();
            let key = &keys[idx];

            let attempt = if provider == "groq" {
                process_with_groq(wav_bytes.clone(), key, settings, glossary).await
            } else {
                process_with_gemini(wav_bytes.clone(), key, settings, glossary).await
            };

            match attempt {
                Ok(out) => {
                    counter.store(idx, Ordering::Relaxed);
                    return Ok(out);
                }
                Err(e) => {
                    errors.push(format!("{provider} key #{}: {e}", idx + 1));
                    // Rotate to next key on error (rate limit 429, quota, invalid key, etc.)
                    counter.store((idx + 1) % keys.len(), Ordering::Relaxed);
                }
            }
        }
    }

    Err(errors.join(" | "))
}

pub async fn test_provider_keys(provider: &str, raw_keys: &str) -> Result<String, String> {
    let keys = parse_api_keys(raw_keys);
    if keys.is_empty() {
        return Err("No API key entered.".into());
    }

    let client = reqwest::Client::new();
    let mut valid_count = 0usize;
    let mut last_err = String::new();
    let mut best_ms = u128::MAX;

    for (idx, key) in keys.iter().enumerate() {
        let t0 = Instant::now();
        let resp = if provider == "groq" {
            client
                .get("https://api.groq.com/openai/v1/models")
                .bearer_auth(key)
                .send()
                .await
        } else {
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models?key={key}"
            );
            client.get(&url).send().await
        };

        match resp {
            Ok(r) if r.status().is_success() => {
                valid_count += 1;
                best_ms = best_ms.min(t0.elapsed().as_millis());
            }
            Ok(r) => {
                let code = r.status();
                let body = r.text().await.unwrap_or_default();
                last_err = format!("Key #{} failed ({code}): {}", idx + 1, truncate(&body, 120));
            }
            Err(e) => {
                last_err = format!("Key #{} network error: {e}", idx + 1);
            }
        }
    }

    if valid_count == keys.len() {
        Ok(format!(
            "All {valid_count}/{} key(s) valid ({best_ms}ms)",
            keys.len()
        ))
    } else if valid_count > 0 {
        Ok(format!(
            "{valid_count}/{} key(s) valid ({best_ms}ms) · {last_err}",
            keys.len()
        ))
    } else {
        Err(last_err)
    }
}

async fn process_with_gemini(
    wav_bytes: Vec<u8>,
    api_key: &str,
    settings: &AppSettings,
    glossary: &Glossary,
) -> Result<RefinedOutput, String> {
    let model = if settings.gemini_model.trim().is_empty() {
        "gemini-2.5-flash"
    } else {
        settings.gemini_model.trim()
    };

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}"
    );

    let system_prompt = format!(
        "{}\n\n\
         OUTPUT FORMAT: Return ONLY a valid JSON object with exactly two string keys:\n\
         - \"raw\": accurate verbatim transcription of what the speaker said (keeping Tagalog/Taglish words as spoken).\n\
         - \"refined\": the cleaned, improved, intent-preserving English prompt ready to paste into the target AI agent.",
        build_system_prompt(&settings.mode, glossary)
    );

    let audio_b64 = STANDARD.encode(&wav_bytes);

    let payload = json!({
        "systemInstruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": [
            {
                "role": "user",
                "parts": [
                    {
                        "inline_data": {
                            "mime_type": "audio/wav",
                            "data": audio_b64
                        }
                    },
                    {
                        "text": "Transcribe the audio verbatim into \"raw\" and produce the improved, intent-preserving prompt in \"refined\". Return JSON only."
                    }
                ]
            }
        ],
        "generationConfig": {
            "temperature": 0.1,
            "responseMimeType": "application/json"
        }
    });

    let client = reqwest::Client::new();
    let resp = client
        .post(&url)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Network error calling Gemini: {e}"))?;

    let status = resp.status();
    let body_text = resp
        .text()
        .await
        .map_err(|e| format!("Failed reading Gemini response: {e}"))?;

    if !status.is_success() {
        return Err(format!("Gemini API error ({status}): {}", truncate(&body_text, 240)));
    }

    let root: Value = serde_json::from_str(&body_text)
        .map_err(|e| format!("Invalid JSON from Gemini: {e}"))?;

    let text_out = root["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .ok_or_else(|| "Gemini returned no text output".to_string())?;

    let cleaned = strip_code_fences(text_out);
    match serde_json::from_str::<GeminiJsonPair>(cleaned) {
        Ok(pair) => Ok(RefinedOutput {
            raw: pair.raw.trim().to_string(),
            refined: pair.refined.trim().to_string(),
        }),
        Err(_) => Ok(RefinedOutput {
            raw: "(Voice processed)".to_string(),
            refined: cleaned.trim().to_string(),
        }),
    }
}

async fn process_with_groq(
    wav_bytes: Vec<u8>,
    api_key: &str,
    settings: &AppSettings,
    glossary: &Glossary,
) -> Result<RefinedOutput, String> {
    let client = reqwest::Client::new();

    let bias_prompt = format!(
        "Multilingual developer voice prompt (Tagalog, Taglish, English, Bisaya, Filipino accent). \
         Common words: naintindihan, gawin, ayusin, lagyan, tanggalin, baguhin, voice prompt, API key, Groq, Gemini, \
         Godot, GDScript, Unity, Rust, Tauri, TypeScript, React, Next.js, Tailwind, HTML, CSS, Python, Node.js, SQL, Git, UI, UX, bug, error, refactor, deploy. \
         Additional terms: {}",
        glossary.whisper_bias_terms.join(", ")
    );

    let file_part = Part::bytes(wav_bytes)
        .file_name("prompt.wav")
        .mime_str("audio/wav")
        .map_err(|e| format!("Multipart error: {e}"))?;

    let form = Form::new()
        .part("file", file_part)
        .text("model", "whisper-large-v3")
        .text("prompt", bias_prompt)
        .text("response_format", "json");

    let stt_resp = client
        .post("https://api.groq.com/openai/v1/audio/transcriptions")
        .bearer_auth(api_key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("Network error calling Groq Whisper: {e}"))?;

    let stt_status = stt_resp.status();
    let stt_body = stt_resp
        .text()
        .await
        .map_err(|e| format!("Failed reading Groq Whisper response: {e}"))?;

    if !stt_status.is_success() {
        return Err(format!(
            "Groq Whisper error ({stt_status}): {}",
            truncate(&stt_body, 240)
        ));
    }

    let stt_json: Value = serde_json::from_str(&stt_body)
        .map_err(|e| format!("Invalid Whisper JSON: {e}"))?;
    let raw_transcript = stt_json["text"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();

    if raw_transcript.is_empty() {
        return Err("No speech detected in the recording.".into());
    }

    let llm_model = if settings.groq_llm_model.trim().is_empty() {
        "openai/gpt-oss-120b"
    } else {
        settings.groq_llm_model.trim()
    };

    let system_prompt = format!(
        "{}\n\nOUTPUT ONLY THE REFINED PROMPT. Do not include explanations, prefixes, or quotation marks.",
        build_system_prompt(&settings.mode, glossary)
    );

    let chat_payload = json!({
        "model": llm_model,
        "temperature": 0.1,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": raw_transcript }
        ]
    });

    let chat_resp = client
        .post("https://api.groq.com/openai/v1/chat/completions")
        .bearer_auth(api_key)
        .json(&chat_payload)
        .send()
        .await
        .map_err(|e| format!("Network error calling Groq LLM: {e}"))?;

    let chat_status = chat_resp.status();
    let chat_body = chat_resp
        .text()
        .await
        .map_err(|e| format!("Failed reading Groq LLM response: {e}"))?;

    if !chat_status.is_success() {
        return Err(format!(
            "Groq LLM error ({chat_status}): {}",
            truncate(&chat_body, 240)
        ));
    }

    let chat_json: Value = serde_json::from_str(&chat_body)
        .map_err(|e| format!("Invalid Groq LLM JSON: {e}"))?;
    let refined = chat_json["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or(&raw_transcript)
        .trim()
        .to_string();

    Ok(RefinedOutput {
        raw: raw_transcript,
        refined,
    })
}

fn strip_code_fences(s: &str) -> &str {
    let trimmed = s.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else if let Some(rest) = trimmed.strip_prefix("```") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else {
        trimmed
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}
