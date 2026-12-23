# Troupe

**Tell it an idea, and a crew of AI agents turns it into a video.**

Troupe is a desktop app for Mac, Windows and Linux. Instead of sending one prompt to one video model, it works the way a film crew does: a screenwriter writes the story, a director breaks it into shots, a cinematographer decides the look, a script supervisor checks that everything matches. You read, correct and approve along the way, and only then does it draw, shoot, add sound and edit.

![Starting a new film in Troupe](docs/new-film.png)

- **Bring any model, or none.** Download free models from inside the app, sign in with a subscription you already have (Claude, ChatGPT, Higgsfield), or paste an API key. You can mix them: Claude for the script, your own computer for the storyboard, Higgsfield for the clips.
- **Everything can be edited.** Click any line of the script, any character, any shot or prompt and rewrite it yourself, or ask for a change in plain words and the right agent redoes its part.
- **No surprise spending.** Before generating anything paid, Troupe shows an estimate and asks. Storyboards come first because they cost far less than clips.
- **Your files stay with you.** Films, models and keys live in a folder on your computer. If you use an online model, your text and images go only to the service you picked.
- **Five languages.** English, Italian, French, German and Spanish, for the interface and for what the agents write.

## Download

From the [latest release](https://github.com/FlamelP/troupe/releases/latest):

| | File | Requirements |
|---|---|---|
| **Mac** | `Troupe-mac.dmg` | macOS 12 or later, Apple silicon or Intel |
| **Windows** | `Troupe.exe` | Windows 10 or 11, 64-bit |
| **Linux** | `Troupe-linux-x64.tar.gz` | Any 64-bit distribution (`arm64` for ARM computers) |

**On a Mac**, open the file and drag Troupe to Applications. macOS blocks it the first time because it isn't signed with an Apple certificate: go to System Settings, Privacy & Security, and click *Open Anyway*.

**On Windows** there is nothing to install, just open `Troupe.exe`. If you see "Windows protected your PC", click *More info*, then *Run anyway*. If no window appears, install [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), which most PCs already have.

**On Linux**, extract the file and run it. Troupe opens in your browser; press Ctrl+C in the terminal to quit.

```bash
tar -xzf Troupe-linux-x64.tar.gz
./troupe
```

You also need **ffmpeg** to edit the film, mix the sound and check the clips:

```bash
brew install ffmpeg      # Mac
winget install ffmpeg    # Windows
sudo apt install ffmpeg  # Debian, Ubuntu
```

## Your first film

1. In **Models**, choose who writes and who draws and shoots.
2. Click **New film** and describe your idea, in one sentence or a whole page. Add photos of characters or places, a logo or a document if you have them. The producer asks at most three questions.
3. The crew writes the film. Read the script, edit it by hand or ask for changes.
4. Draw the **boards**, one image per shot, to see whether the film works before paying for video.
5. **Shoot** the clips. Troupe checks them, adds voices, ambient sound and music, and edits the film.
6. **Export** the film, subtitles, clips, prompts or script, or the whole project to hand to someone else.

Running jobs show at the top with the time left, and you can stop them.

## The crew

| Who | What they do |
|---|---|
| **Producer** | Asks what's missing and fixes length, format and tone. Later, decides who handles your change requests |
| **Screenwriter** | Story, scenes and characters |
| **Dialogue writer** | Lines and voice-over |
| **Script doctor** | Rereads everything for plot holes, pacing, opening and ending |
| **Casting and character designer** | A fixed visual description of each character, reused in every prompt to keep the same face |
| **Production and costume designer** | Places, costumes, make-up |
| **Director** | Shots: framing, camera, action, acting |
| **Cinematographer** | Style, palette, lenses, colour grading |
| **Gaffer** | The light in each shot |
| **Prompt engineer** | One prompt per shot, written for the chosen model |
| **Directing supervisor** | Reviews the director's choices and the prompts |
| **Script supervisor** | Checks continuity from one shot to the next |

When one of them redoes something, those who come after adapt. Their instructions are in Settings, under Advanced, and you can rewrite them (they are in Italian).

After shooting, another agent looks at frames from each clip and can have it reshot if a face is distorted or the wrong character shows up. You decide how many retries it gets.

## Models

![Choosing a video model](docs/models.png)

| | On your computer | Subscription | API key |
|---|---|---|---|
| **Writing** | Qwen, Gemma and other GGUF models from Hugging Face, or Ollama and LM Studio | Claude, ChatGPT | Claude, OpenAI, Gemini, DeepSeek, Grok, Mistral, Qwen, Kimi, GLM, MiniMax, Groq, OpenRouter |
| **Images** | FLUX.2 klein, Z-Image, ComfyUI | Higgsfield | Higgsfield |
| **Video** | FastWan, Wan 2.2, AniSora, LTX-2.5, ComfyUI | Higgsfield (Kling, Seedance, Veo and more) | Higgsfield |
| **Voices, sound, music** | Several free models | Higgsfield | ElevenLabs, Gemini |

Claude and ChatGPT subscriptions work through their official programs, Claude Code and Codex, which you install and sign in to yourself.

You can also use none of them for images and video: Troupe writes the prompts, you generate wherever you like and drop the files back in.

**Running models locally** is free, but memory matters. Troupe tells you which ones fit your computer. Images are within reach of many machines. Video is much heavier: with 16 GB of memory, a clip of a few seconds can take hours, so a powerful graphics card or an online service is a better choice. Intel Macs need Ollama and ComfyUI for local models. Each model has its own licence, shown before you download it.

## Where your files are

| | Folder |
|---|---|
| **Mac** | `~/Library/Application Support/Troupe` |
| **Windows** | `%APPDATA%\Troupe` |
| **Linux** | `~/.local/share/troupe` |

If you already have an `output` folder next to the program, Troupe uses that instead. Your API keys are in there too, so don't share the folder. To pass a film to someone, use **Export**.

## Build from source

You need [Rust](https://rustup.rs) and its WebAssembly target, which the interface is built for: `rustup target add wasm32-unknown-unknown`.

```bash
git clone https://github.com/FlamelP/troupe.git
cd troupe/troupe-rs
cargo run --release
```

This opens Troupe in your browser. Add `--features finestra` to get it in its own window on Mac and Windows.

Troupe is a single Rust program of about 7 MB, with no Electron and no Python: a small local server, the interface built into it (also Rust, compiled to WebAssembly), and the system's own web view. Local models run on [llama.cpp](https://github.com/ggml-org/llama.cpp) and [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp), which Troupe downloads when you need them.

- [`troupe-rs`](troupe-rs/README.md): the program, and how to package it
- [`troupe`](troupe/README.md): the interface, the translations and the full user guide
- [`DESIGN.md`](DESIGN.md): the rules of the interface

The code, its comments and these three documents are in Italian.
