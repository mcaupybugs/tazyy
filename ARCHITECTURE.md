# How tazyy works

One Rust and Tauri app. Everything runs on your own computer.

```
     Hold Option (Mac) or right Ctrl (Windows, Linux)
                         │
                         ▼
   Hotkey listener       src/platform/      key events from the system
                         │
                         ▼
   Recorder              src/audio.rs       microphone → 16 kHz mono
                         │  you let go
                         ▼
   Speech to text        src/stt.rs         Parakeet 0.6B, 4-bit
                         │  "at 5 no wait 6"
                         ▼
   Spoken commands       src/cleanup.rs     plain code: "scratch that", "to X, no sorry, to Y"
                         │
                         ▼
   Cleanup model         src/cleanup.rs     Qwen3.5 2B, 4-bit, optional
                         │
                         ▼
   Safety check          src/cleanup.rs     changed too much? use the text from before the model
                         │
                         ▼
   Finishing touches     src/dictionary.rs  your words, then no last full stop in chat apps
                         │
                         ▼
   Paste                 src/platform/      clipboard + paste keys, then the old clipboard returns
```

## Threads

`src/engine.rs` runs three, so a slow model never blocks a key press: hotkey, recorder, models.

Both models load at launch and unload when idle (5 minutes on Apple Silicon, an hour elsewhere, where loading is slower). Pressing the key loads them again.

## Why both code and a model?

A 2B model is small enough to feel instant, but it misses many corrections. Clear commands are handled in code, which is predictable. The model does what code can't: fillers, punctuation and looser corrections.

Two checks guard its output. One rejects text that adds or drops too much, or that answers the dictation. The other rejects text where the corrected word went missing.

## Speed

Measured on an M2 with 16 GB:

| | Short sentence | 9 s of speech |
|---|---|---|
| Speech to text | 0.1 to 0.3 s | 0.2 s |
| Cleanup | 0.2 to 0.5 s | about 1 s |

The cleanup instructions are processed once at load and reused for every sentence.

## Systems

| | Hotkey | Paste | Models run on |
|---|---|---|---|
| macOS | Event tap | Cmd+V | GPU (Metal) on Apple Silicon, processor on Intel |
| Windows | Low-level keyboard hook | Ctrl+V | Processor |
| Linux (X11) | XInput 2 raw events | Ctrl+V through XTest | Processor |

## Two copies of ggml

`transcribe-cpp` and `llama-cpp-2` each contain their own version of ggml. They clash inside one binary, so the speech library ships as separate files next to the app (see `build.rs`).

## Details

- The voice icon is a transparent, click-through window at the top of the screen. macOS reports the notch's size, and the icon widens around it. Other screens get a small tab.
- The dictionary is `dictionary.txt`: one word per line, or `word = misheard, misheard`. Words under five letters only match exactly, because "Cal" sounds like "call".
- Clips under 0.3 s, or silent, are ignored.
- Pressing another key while holding the hotkey cancels the dictation, so shortcuts still work.
- Model downloads resume after an interruption and are checked by SHA-256.
- `TAZYY_DATA` points the app at another data folder, which is useful for testing.
