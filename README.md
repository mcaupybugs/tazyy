# tazyy

**Voice typing that writes what you meant, not what you said.** It runs entirely on your own computer: no cloud, no account, no subscription.

Hold a key, talk, let go. Clean text appears wherever your cursor is.

<img src="docs/pill.png" width="420" alt="The small white tazyy pill with moving sound bars, shown while you speak">

| You say | tazyy types |
|---|---|
| "Um, let's meet at 5, no wait, 6, and bring the the report." | Let's meet at 6 and bring the report. |
| "Hey man, how are you? Actually, instead of this, let's write hi, how have you been doing." | Hi, how have you been doing? |
| "I will come by car, actually scratch that, I will take the train." | I will take the train. |
| "What's the capital of France?" | What's the capital of France? |

It types your question. It never answers it.

## Install

**macOS and Linux**

```bash
curl -fsSL https://raw.githubusercontent.com/mcaupybugs/tazyy/main/install.sh | bash
```

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/mcaupybugs/tazyy/main/install.ps1 | iex
```

Then tazyy opens a small setup window where you download the models.

<img src="docs/setup.png" width="460" alt="The setup window: speech model installed, cleanup model downloading, Accessibility allowed">

| | Hold to talk | Needs |
|---|---|---|
| **macOS** | Either Option key | macOS 13 or later, Apple Silicon or Intel |
| **Windows** | Right Ctrl | Windows 10 or 11, 64-bit, a processor with AVX2 |
| **Linux** | Right Ctrl | An X11 session, x86-64 with AVX2, glibc 2.35 or later |

The Mac version on Apple Silicon is the one used every day. **The Windows, Linux and Intel Mac versions are new** and have only been through automated tests, so please [report what breaks](https://github.com/mcaupybugs/tazyy/issues). On Linux, Wayland isn't supported yet.

### Why a script?

tazyy isn't signed with a paid Apple or Microsoft certificate. If you download it in a browser, your system will warn you about an unknown developer. The script avoids that, checks the download against its published checksum, and doesn't change any system security setting. Read [install.sh](install.sh) or [install.ps1](install.ps1) first if you like: they're short.

On a Mac, you still allow two things yourself: **Accessibility** (to notice the key and paste) and the **Microphone**. macOS ties Accessibility to one exact build, so after an update the script clears tazyy's old entry and you allow it again.

## Correcting yourself

| Say | What happens |
|---|---|
| "5, no wait, 6" · "to Karan, no sorry, to Meena" · "Monday, I mean Tuesday" | Keeps the new version |
| "scratch that" · "cut that sentence" · "remove the last line" | Drops the last sentence |
| "let me start over" · "delete everything" | Drops everything so far |
| "instead of this, let's write …" | Keeps only what follows |

Ordinary sentences are left alone: "Can you delete that file?" stays as it is.

It isn't perfect. Two corrections in one sentence are often kept as you said them, and the cleanup model sometimes drops a few words. English only, for now.

## Models

| | Size | What it does |
|---|---|---|
| **Speech:** NVIDIA Parakeet Unified 0.6B | 477 MB | Turns your voice into text. Required. |
| **Cleanup:** Qwen3.5 2B | 1.3 GB | Removes fillers, fixes punctuation and corrections. Optional. |

On an M2 Mac, a short sentence takes roughly half a second after you let go. The app uses about 155 MB of memory with the speech model alone and about 400 MB with both, plus up to 1.3 GB of file cache for the cleanup model. On Windows and Linux both models run on the processor, so the cleanup step is slower. Leave it out if it feels slow.

## Privacy

Your voice and text never leave your computer. tazyy goes online only to download the models. It keeps your most recent recording as `last.wav` in its data folder and overwrites it each time.

## Names and jargon

Choose **Edit dictionary** from the tazyy icon and add names, one per line. "Jithub" becomes "GitHub" if GitHub is in the list.

## Uninstall

| | Delete |
|---|---|
| **macOS** | `/Applications/tazyy.app` and `~/Library/Application Support/com.mcaupybugs.tazyy` |
| **Windows** | `%LOCALAPPDATA%\Programs\tazyy`, `%APPDATA%\com.mcaupybugs.tazyy` and the Start menu shortcut |
| **Linux** | `~/.local/share/tazyy`, `~/.local/share/com.mcaupybugs.tazyy`, `~/.local/bin/tazyy` and `~/.local/share/applications/tazyy.desktop` |

## Build it yourself

You need Rust, CMake and, on a Mac, Node. On Linux, also install the packages listed in [the build workflow](.github/workflows/build.yml).

```bash
./package.sh
```

```bash
cargo test --release
```

To see how the cleanup does on the test sentences:

```bash
cargo run --release --example bench -- path/to/Qwen3.5-2B-Q4_K_M.gguf runon
```

[ARCHITECTURE.md](ARCHITECTURE.md) explains how the parts fit together.

## Built on

[transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) and the Parakeet model files from the makers of [Handy](https://github.com/cjpais/Handy), [llama.cpp](https://github.com/ggml-org/llama.cpp), [Tauri](https://tauri.app), NVIDIA Parakeet and Qwen.
