# Voice assistant: measured test of listening, voice and response times

> Analysis only: no changes to the app's code in this task. It is the basis for the tasks
> `voce-assistente` and `voce-dialogo`.
> Measured on 2026-12-19, between 02:54 and 03:42, on the user's PC: Windows 10 (19045),
> Intel i7-1185G7 (4 cores, 8 threads), Iris Xe (not used: everything ran on the CPU),
> 16 GB of RAM, mains power, "Performance" power plan, Claude Code 2.1.353.

## Summary

- **A natural conversation is within reach on this PC.** From the end of the sentence to the
  first word of the answer: **1.83 s median** (1.65-2.04 s, 4 turns) with Haiku and early
  transcription. Without early transcription it is 2.20 s (1.83-2.64 s, 6 turns).
- **Not every turn stays within 2 seconds.** When the model thinks before answering, or calls a
  tool, the first word came after up to 5.2 s. The assistant needs an immediate spoken or audible cue there.
- **The engine used by dictation today is not suitable.** `whisper-cli` with `small` takes 7-8 s per
  sentence; keeping the model loaded brings it to about 6 s, and to about 2 s with a reduced context.
- **Choices**: Parakeet v3 on sherpa-onnx for transcription, Silero VAD for speech detection, the
  Windows voices to start with (Piper "paola" as the optional better voice, if the user prefers
  it), one Claude Code process kept open with `stream-json`, on Haiku with low effort.
- **Hands-free**: continuous listening costs about 0.3% of one core. What is missing is an Italian
  wake word: none of the ready-made models checked has one.

| Piece | First choice | If it fails |
| --- | --- | --- |
| Transcription | Parakeet TDT 0.6b v3 int8, always loaded, on sherpa-onnx | `whisper-server` with `small` and `audio_ctx` 512 |
| Speech detection | Silero VAD v6.3, 700 ms of silence, transcription started at 200 ms | Push-to-talk: the user closes the turn |
| Voice | Windows voices (Elsa, Cosimo) | Piper `it_IT-paola-medium`, in a separate process |
| Claude | One open `claude -p` process with `stream-json`, `haiku`, `--effort low` | Restart the process; `sonnet` if the answers are not good enough |

## 1. Method

- **One measurement at a time.** No build, test or other benchmark was running. The app, its web
  views, the Claude Code session that ran the test, a video-call client, an idle
  virtual machine (`vmmem`) and Windows Defender were open. Total CPU sampled before and after each
  block was 3-31%; the peak came from `vmmem`, right after the Parakeet block. Some worst cases
  are probably due to this, and they were kept.
- **Test audio is synthetic**: 4 short sentences (1.5-2.1 s) and 4 medium ones (4.6-6.3 s), read by
  Elsa, Cosimo and Piper "paola", at 16 kHz with pink noise at 20 dB. Nothing was recorded from the
  user's microphone. **A real voice, with hesitations, an accent and a room around it, may give
  different results**, for errors and pauses above all.
- **Cold** means that the model was removed from the Windows file cache (by opening it with
  `FILE_FLAG_NO_BUFFERING`) and loaded by a new process. **Warm** means already loaded and used once.
- **Word errors** are computed on few words (17 for the short sentences and 62 for the medium ones,
  for each voice), so a few points of difference mean nothing.
- **Time to first sound** stops when the audio is ready to play, plus the silence the voice puts
  before the first word where stated. The delay of the microphone and of the speakers was **not**
  measured: it is added to the totals.
- Claude: 58 model requests in total, short ones, on the user's plan.

Tables show "median (min-max)" in seconds, unless stated otherwise.

## 2. Transcription

4 threads, the same as the app. `whisper-cli` ran with the same arguments as
`src-tauri/src/dictation/engine.rs`, on 16 runs per row (two voices); the others on 24-36 runs
(three voices). For this reason the error rates of the first two rows are not directly comparable
with the others.

| Engine and model | Short sentence | Medium sentence | CPU, medium | Memory | Errors short / medium |
| --- | --- | --- | --- | --- | --- |
| `whisper-cli` `base`, one process per sentence | 2.09 (1.90-2.67) | 2.57 (2.30-3.53) | 9.4 s | 302 MB | 21% / 16% |
| `whisper-cli` `small`, one process per sentence | 7.05 (6.56-10.10) | 7.97 (7.59-10.05) | 29.5 s | 768 MB | 6% / 7% |
| `whisper-server` `base` | 1.55 (1.48-2.36) | 1.72 (1.65-3.77) | 7.1 s | 258 MB | 28% / 13% |
| `whisper-server` `base`, reduced context | 0.54 (0.52-1.08) | 0.65 (0.63-0.68) | 2.8 s | 258 MB | 22% / 12% |
| `whisper-server` `small` | 5.85 (5.55-8.78) | 6.33 (6.00-8.46) | 25.1 s | 653 MB | 14% / 8% |
| `whisper-server` `small`, reduced context | 1.91 (1.84-2.64) | 2.23 (2.16-3.22) | 9.1 s | 653 MB | 22% / 7% |
| **Parakeet v3 int8** (sherpa-onnx) | **0.22 (0.15-0.38)** | **0.48 (0.35-1.32)** | 2.5 s | 823 MB | 18% / **3%** |
| FastConformer int8, 10 languages (sherpa-onnx) | 0.12 (0.08-0.16) | 0.25 (0.19-0.63) | 1.7 s | 263 MB | 31% / 11% |

Cold start, 3 runs each:

| Case | Median (min-max) |
| --- | --- |
| `whisper-cli` `base` / `small`, whole sentence | 2.03 (1.83-3.10) / 7.10 (5.78-8.69) |
| `whisper-server` `base` / `small`, until it accepts requests | 0.68 (0.67-0.69) / 1.34 (1.34-1.55) |
| Parakeet v3, load | 2.27 (2.23-2.56); warm 2.01 (1.98-2.15) |
| FastConformer, load | 1.14 (1.11-1.14); warm 1.08 (1.08-1.75) |

What they mean:

- **Loading the model is not the main cost**: with `small`, keeping it loaded saves 1-2 s out of 7-8.
  Whisper always processes a 30-second window, so a 2-second sentence costs almost as much as a
  6-second one.
- The **reduced context** (`audio_ctx`, 512 for these sentences) shortens that window. A setting of
  384 was tried and dropped: with `base` the errors doubled (27 words out of 79 against 13).
- Parakeet's time grows with the length of the sentence, and it stays below half a second for the
  medium ones.
- Nearly all of Parakeet's errors on short sentences come from a single one, "Mostrami i task in
  coda", which every engine got wrong in some voice: an English word inside a very short Italian
  sentence. This is the weak point to test with the user's real voice.

### Choice

**Parakeet v3 int8 on sherpa-onnx**, loaded when voice mode opens and released when it closes: about
820 MB is too much to keep for an unused feature. It is also the fastest one with acceptable
errors. sherpa-onnx runs Silero VAD too, so one native runtime covers listening. The official "no-tts" Windows
package does not contain espeak-ng (see [licences](#9-downloads-and-licences)).

Two ways to integrate it, to be decided in `voce-assistente`: the `sherpa-onnx` Rust crate (check
its publisher before adding it), or a separate process, which isolates crashes and returns the
memory. Neither was built here: the measurements use the official Python package, and the official
executable gave a consistent time (0.44 s on a 6.3 s sentence).

**Alternative**: `whisper-server` with `small` and a reduced context. It is in the same archive the
app already downloads, but it must be added to the files in `catalog.rs`
(SHA-256 `a97456e747f28e7bb09c1dac35f40d94404c5ecffa74aaaaa7a3753ea6543121`). It costs about 2 s more
per sentence, which rules out the 2-second goal. **Security**: it has no authentication and answers
`Access-Control-Allow-Origin: *`, so any web page open on the PC could call it. It would need a
random port and a random `--request-path`, only while voice mode is open.

## 3. Project names

8 invented names, mixing Italian and English ("Acme Booking", "Magazzino Hub", "Checkout Lite"...),
in 3 sentences and 3 voices: 72 recordings. "With the list" means that the transcribed words are
compared with the known names, ignoring spaces and punctuation, and the closest one is taken above
75% similarity.

| Engine | Written exactly | Found with the list | Wrong name | Time |
| --- | --- | --- | --- | --- |
| Whisper `base` | 24/72 | 63/72 | 0 | 0.59 |
| Whisper `base` + names as initial prompt | 40/72 | 66/72 | 1 | 0.68 |
| Whisper `small` | 32/72 | 61/72 | 0 | 2.06 |
| Whisper `small` + names as initial prompt | 54/72 | **70/72** | 0 | 2.32 |
| **Parakeet v3** | 43/72 | **68/72** | 0 | **0.31** |
| Parakeet v3 + expected words (beam search) | 46/72 | 68/72 | 0 | 0.45 |
| FastConformer | 15/72 | 51/72 | 0 | 0.16 |

Whisper rows use the reduced context.

- **The comparison with the list matters more than the engine.** With Parakeet, the expected words add
  almost nothing and cost 0.14 s: not worth it.
- All 4 of Parakeet's misses are "Checkout Lite" (out of 9 attempts). A name like this needs an
  alias the user can set ("how I say it").
- **The list alone is not enough**: with every engine, "apri il progetto del magazzino" (a generic
  sentence) was taken for "Magazzino Hub", 3 times out of 24 sentences with no name. The match must
  be given to Claude as a *suggestion*, and an action that changes something must say the name
  back before running.

## 4. Speech detection

Silero VAD v6.3 on 32 ms blocks, one thread. Start: 3 blocks in a row above 0.5. End: probability
below 0.35 for the whole silence. An artificial pause was inserted in the middle of 24 sentences.

| Silence that closes the turn | End detected after | Split, no pause | Split, 400 ms pause | Split, 600 ms | Split, 800 ms |
| --- | --- | --- | --- | --- | --- |
| 300 ms | 0.35 (0.32-0.42) | 2/24 | 24/24 | 24/24 | 24/24 |
| 500 ms | 0.58 (0.54-0.64) | 0/24 | 3/24 | 22/24 | 24/24 |
| **700 ms** | 0.77 (0.73-0.83) | 0/24 | 0/24 | 3/24 | 24/24 |
| 1000 ms | 1.06 (1.02-1.12) | 0/24 | 0/24 | 0/24 | 2/24 |

- Speech start is recognised after 0.11 s (0.08-0.14): the app must keep at least the last 300 ms of
  audio, or the first syllable is lost.
- With louder noise (10 and 5 dB) and 500 ms of silence, no start was missed and the end moved by
  about 20 ms; one case reached 1.36 s.
- No false start in 120 s of pink noise. Television, music and other people talking were **not** tested.

**Choice**: 700 ms, with **early transcription**: after 200 ms of silence transcription starts, and it
is thrown away if the user goes on talking. With Parakeet it is ready before the turn closes, so
the 700 ms cost less than they seem. The silence should be a setting (500-1000 ms): real pauses are
longer and less regular than these. **Alternative**: push-to-talk, which removes the waiting
and the split sentences and is also the simplest first version.

## 5. Voice

10 runs per sentence after the first. Short: "Ho creato il task." Medium: about 3 s of speech.
Long: about 5 s. The time does not include the silence before the first word, shown separately.

| Voice | Short | Medium | Long | Silence before the voice | Load, cold | Memory | Download |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Windows Elsa | 0.006 (max 0.03) | 0.017 (max 0.04) | 0.018 (max 0.05) | 0.10 | 0.12 | 23 MB | none |
| Windows Cosimo | 0.009 (max 0.03) | 0.014 (max 0.04) | 0.016 (max 0.03) | 0.11 | 0.11 | 27 MB | none |
| Piper paola, medium | 0.044 (max 0.05) | 0.125 (max 0.13) | 0.225 (max 0.49) | 0.11-0.13 | 0.59 | 293 MB | 63 MB |
| Piper riccardo, x_low | 0.030 (max 0.04) | 0.087 (max 0.10) | 0.149 (max 0.17) | 0.05 | 0.66 | 202 MB | 28 MB |
| Piper serena, medium | 0.049 (max 0.07) | 0.190 (max 0.21) | 0.321 (max 0.34) | 0.04 | 0.89 | 243 MB | 64 MB |
| Piper serena, high | 0.39 (max 0.41) | 1.26 (max 2.44) | 1.98 (max 2.59) | 0.04 | 1.01 | 307 MB | 114 MB |
| Kokoro sara | 0.87 (max 1.39) | 1.94 (max 2.56) | 3.20 (max 3.75) | 0.04-0.06 | 1.28 | 599 MB | 326 + 28 MB |
| Kokoro nicola | 0.83 (max 1.37) | 2.23 (max 2.91) | 3.37 (max 4.01) | 0.07-0.09 | 1.35 | 615 MB | 326 + 28 MB |
| Kokoro sara, int8 | 0.72 (max 0.76) | 1.71 (max 3.08) | 2.77 (max 3.47) | 0.04-0.06 | 0.93 | 371 MB | 92 + 28 MB |

Piper also needs its engine (35 MB, plus ONNX Runtime). Speed: the Windows voices and the x_low and
medium Piper voices take less than 10% of the duration of the speech they produce; Piper "high"
about 36-38%; Kokoro 50-64%, with peaks at 100%.

- **Kokoro is ruled out on this PC**: 0.7-3.4 s before the first sound uses up the whole budget.
- **Sound quality was not judged**: it needs the user's ear. The samples are in
  `%TEMP%\cli-companion-voci`, one WAV per voice, all with the same sentence.

### Choice

**Start with the Windows voices**: immediate, already installed, no download and no licence to
manage. They were measured through `Windows.Media.SpeechSynthesis`; `speechSynthesis` in WebView2
was not measured, and neither was the choice of the output device. **If the user finds them too
robotic, Piper "paola" medium**: it adds 0.04-0.2 s and has the clearest licence of the Piper
voices, but its engine is GPL (next sections). The code should have one "voice" interface, so
changing engine does not touch the dialogue.

## 6. Claude

One process kept open, no built-in tools, none of the user's settings or MCP servers, a short system
prompt asking for a short first sentence. Time from sending the text.

| | Haiku 5.5 | Sonnet 5.5 |
| --- | --- | --- |
| Process ready (3 starts) | 0.27 (0.25-0.35) | 0.25 (0.24-0.35) |
| First text, first request of the session (2) | 0.74 and 1.22 | 0.82 and 0.82 |
| First text, following requests (6) | 1.11 (0.52-2.54) | 0.65 (0.56-1.32) |
| First complete sentence, following requests (6) | 1.33 (0.62-2.98) | 0.89 (0.80-1.56) |
| First complete sentence, in the full chain (10 / 8) | 0.74 (0.63-0.99) | 0.87 (0.60-4.21) |
| With a tool (4): call starts | 0.69 (0.59-0.93) | 0.67 (0.62-0.68) |
| With a tool (4): result back to Claude | 0.82 (0.72-1.06) | 0.99 (0.95-1.02) |
| With a tool (4): first complete sentence | 1.48 (1.31-1.77) | 1.81 (1.73-1.96) |
| Memory, CPU at rest | 211 MB, 0.6% of one core | 212 MB, 0.6% of one core |

The very first start of the day, in the preliminary check, took 0.70 s. The fake MCP tool answers
immediately: a real one adds its own time.

- The two models are close, and the few runs do not allow a ranking. What makes the difference is
  **thinking**: Sonnet thought in 4 of the 8 turns of the full chain, up to 4.2 s before the first
  sentence; Haiku in none of 10, but in 1 of the 2 with the tool
  (3.7 s) and once in the separate test. According to the
  [documentation](https://code.claude.com/docs/en/model-config.md) thinking cannot be turned off on
  these models: `--effort low` is the only lever, and it was already in use.
- A tool call doubles the requests: Claude decides, the tool answers, Claude speaks.

### Choice

**One process for the whole conversation, on `haiku` with `--effort low`**, started when voice mode
opens. Options, all used in the test: `--tools ""`, `--strict-mcp-config`, `--restricted`,
`--setting-sources ""`, `--no-session-persistence`, `--system-prompt`, and `--mcp-config` with
`--allowedTools` for the app's tools only. Three details to carry over:

- send the `initialize` control request at start: the reply says the process is ready, with no
  request to the model;
- remove the `CLAUDE*` and `CLI_COMPANION*` variables from the environment, or the new session
  inherits those of the session that starts it;
- put `"alwaysLoad": true` on the MCP server, so its tools are there from the first turn.

The initial message still lists 7 installed plugins, but no hook event appeared in the sessions with
the tool. Check it again when Claude Code is updated.

**If the process dies**: restart it. It costs about 0.3 s plus a first request of 0.7-1.2 s, but with
`--no-session-persistence` the conversation is lost, so the app must keep the last exchanges and
send them again. One process per sentence with `--resume` was not measured.

## 7. Full chain

Audio delivered in real time, like a microphone: Silero VAD (700 ms), Parakeet, Claude, Piper "paola"
on the first sentence. The time starts at the real end of the speech and stops at the first spoken
word.

| Case | Turns | First word |
| --- | --- | --- |
| **Haiku, early transcription** | 4 | **1.83 (1.65-2.04)** |
| Haiku, transcription after the end of the turn | 6 | 2.20 (1.83-2.64) |
| Sonnet, early transcription | 4 | 1.98 (1.81-5.19) |
| Sonnet, transcription after the end of the turn | 4 | 2.13 (1.86-3.51) |
| Haiku with a tool call, transcription after the end | 2 | 2.92 and 4.98 |

Where the time goes, with Haiku and early transcription: about 0.75 s to close the turn, 0 s for
transcription (already done), 0.6-1.0 s for Claude's first sentence, about 0.3 s for the voice
(0.1 s of which is silence at the start of the audio; one case took 0.8 s).

Following sentences were always ready before the previous one ended: **no gap** in 20 cases.

### Is a natural conversation possible?

**Yes, for questions and short answers: about 2 seconds, as required.** The margin is thin, though:
the delay of the microphone and speakers is to be added, and tool calls go beyond it. The
improvements below are **calculated from the measurements**, not measured in the chain:

| Change | Effect |
| --- | --- |
| Silence of 500 ms instead of 700 | about -0.2 s, but more split sentences |
| Windows voice instead of Piper | about -0.2 s |
| Removing the silence at the start of the voice's audio | about -0.1 s |
| Push-to-talk (the turn closes when the key is released) | about -0.4 s on a medium sentence: transcription is no longer hidden by the silence |
| `whisper-server` `small` instead of Parakeet | about **+1.3-1.7 s** with early transcription |
| `whisper-cli` `small`, as dictation works today | about **+6.5-7.5 s** with early transcription |

For slow turns the remedy is not speed but **feedback**: a short sound when the turn closes, and a
ready-made sentence ("Controllo subito") when a tool call starts. That event arrives after about
0.7 s, so the wait is covered.

## 8. Hands-free

| Measurement | Result |
| --- | --- |
| Continuous listening with Silero VAD, 3 runs of 120 s in real time | 0.30% of one core (max 0.46%) |
| One 32 ms block | 0.125 ms (99% below 0.21, max 0.34) |
| Memory of the whole test process | 74 MB |
| Each medium sentence transcribed with Parakeet | about 2.5 s of CPU and 823 MB loaded |

Listening all the time is therefore **cheap**; transcribing everything is not. With a television
on, Parakeet would use a little less than half a core without interruption (calculated: 2.5 s of CPU
for 5.5 s of speech). The consumption of the open microphone was not measured.

**Wake word.** Among the sources checked there is no ready-made Italian model: sherpa-onnx has
keyword models for Chinese and English only, and openWakeWord states that it supports only English,
with pre-trained models under CC BY-NC-SA 4.0 (non-commercial).

**Recommended next step**, in this order:

1. `voce-assistente` and `voce-dialogo` with voice mode opened by a key or a button; the microphone
   then stays open for the conversation, and closes after a period of silence.
2. Only then, a trial of hands-free opening: VAD always on, transcription only of the first 2 seconds
   after speech starts, and the assistant's name searched in the text with the comparison of section
   3. It needs no new model, but false activations must be measured over hours of real room
   audio, with the user's consent.
3. If false activations or consumption are too high, train an Italian wake word model.

Two requirements to settle first: a **visible indicator** whenever the microphone is open, with
nothing kept or logged of what is discarded; and **echo**, because with speakers the assistant hears
itself. The web view's echo cancellation was not tested: until then, stop listening while the
assistant speaks, or use headphones.

## 9. Downloads and licences

Everything came from the official sources, into a temporary folder that was then deleted.

| File | Version | Bytes | SHA-256 |
| --- | --- | --- | --- |
| `whisper-bin-x64.zip` | b5454 (1.9.5) | 8,928,640 | `6ba69e3482d7826214f90a6a9c84ca07782aec1e1d0c6a7c30c994fd5d816ccb` |
| `ggml-base.bin` | commit `5359861` | 147,951,465 | `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe` |
| `ggml-small.bin` | commit `5359861` | 487,601,967 | `1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b` |
| `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2` | release `asr-models` | 488,251,891 | `a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1` |
| `sherpa-onnx-nemo-fast-conformer-transducer-be-de-en-es-fr-hr-it-pl-ru-uk-20k-int8.tar.bz2` | release `asr-models` | 106,546,673 | `06072bad277f0f4c29cc866d7c62b0e47936da39afafeae453faa925025ccad6` |
| `sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts.tar.bz2` | 2.0.4 | 32,427,158 | `156c0bc9d11c2e487988af145b1884e52b407930e4fbe5f0ff16fb65c7a639a8` |
| `silero_vad.onnx` | v6.3 | 2,204,103 | `f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31` |
| `piper_tts-1.9.2-cp39-abi3-win_amd64.whl` | 1.9.2 | 34,802,488 | `0c89e953a9a8dd43fbac1137774607a6d8dc41364575c8ac743e17f5b1ff526c` (published, not recomputed) |
| `it_IT-paola-medium.onnx` | commit `f91ed70` | 63,221,984 | `f9b8658aa8c01f8280aa88488f6e7643a639b6225a81514c40440a01f6364a20` |
| `it_IT-riccardo-x_low.onnx` | commit `f91ed70` | 28,130,791 | `1368de15f123275a7ef951c9e5e30be0f58a032daa14a0da44037443c1d1d21b` |
| `it_IT-serena-medium.onnx` | commit `f91ed70` | 63,516,051 | `fe4e26b2c1236e2a44d2e295cad564d94a0d8b0a9fca1ccdfd70dd4af3116eb5` |
| `it_IT-serena-high.onnx` | commit `f91ed70` | 114,204,024 | `7462fbdf03727fb4c0c161286ad538fe6436b7e4b1c3059ef52930032475955f` |
| `kokoro-v1.0.onnx` | `model-files-v1.0` | 325,532,387 | `7d5df8ecf7d4b1878015a32686053fd0eebe2bc377234608764cc0ef3636a6c5` |
| `kokoro-v1.0.int8.onnx` | `model-files-v1.0` | 92,361,271 | `6e742170d309016e5891a994e1ce1559c702a2ccd0075e67ef7157974f6406cb` |
| `voices-v1.0.bin` | `model-files-v1.0` | 28,214,398 | `bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d` |
| `python.3.13.17.nupkg` (only to run the tests) | 3.13.17 | 14,826,465 | `dce409744b088f94c6e37ba41f8100c384c27e029e843237364c602d30d475e5` |

The Python packages came from PyPI: `kokoro-onnx` 0.6.1, `onnxruntime` 1.32.0, `sherpa-onnx` 2.0.4,
`numpy` 2.5.5, `psutil` 7.2.2, `winrt-Windows.Media.SpeechSynthesis`.

| Component | Licence | Source |
| --- | --- | --- |
| whisper.cpp and its models | MIT | [repository](https://github.com/ggml-org/whisper.cpp), [models](https://huggingface.co/ggerganov/whisper.cpp) |
| sherpa-onnx | Apache 2.0 | [repository](https://github.com/k2-fsa/sherpa-onnx) |
| Parakeet TDT 0.6b v3 | CC BY 4.0: attribution is required | [NVIDIA's page](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) |
| FastConformer | not confirmed | the model's page did not show it |
| Silero VAD | MIT | [repository](https://github.com/snakers4/silero-vad) |
| Windows voices | part of Windows, used through its API, not redistributed | - |
| Piper, current engine (`piper1-gpl`) | **GPL 3.0 or later** | [repository](https://github.com/OHF-Voice/piper1-gpl) |
| Piper, old engine | MIT, but archived | [repository](https://github.com/rhasspy/piper) |
| Voice "paola" | dataset declared CC0; the base model was trained on Hi-Fi TTS, CC BY 4.0 | [MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/blob/main/it/it_IT/paola/medium/MODEL_CARD), [Hi-Fi TTS](https://www.openslr.org/109/) |
| Voice "serena" | CC BY 4.0 dataset, generated with another synthetic voice | [dataset](https://huggingface.co/datasets/committa/serena-synthetic-it-27h) |
| Voice "riccardo" | **not verifiable**: the card points to a site that cannot be reached | [MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/blob/main/it/it_IT/riccardo/x_low/MODEL_CARD) |
| Kokoro | Apache 2.0, but Italian goes through espeak-ng, **GPL 3.0 or later** | [model](https://huggingface.co/hexgrad/Kokoro-82M), [espeak-ng](https://github.com/espeak-ng/espeak-ng) |

- **Both Piper and Kokoro depend on GPL code for Italian**: the Apache licence of Kokoro does not
  avoid it. This project has no licence file yet, so before distributing Piper someone must decide
  on this. Downloading it at the user's request and running it as a separate program, as dictation
  already does with its engine, keeps it apart from the app's code; it is not legal advice.

## 10. Commands to repeat the tests

Run from a folder with the files extracted from the archives (`parakeet` and `sherpa` are the
folders of the model and of the `bin` of sherpa-onnx) and `frase.wav`, 16 kHz mono 16-bit, in Git
Bash. All of them were run in this form.

```bash
# Whisper, one process per sentence (the app's arguments)
./whisper-cli.exe -m ggml-small.bin -l it -t 4 -f - -of dictation --no-timestamps --no-prints --suppress-nst < frase.wav

# Whisper always loaded, then a request with a reduced context
./whisper-server.exe -m ggml-small.bin -l it -t 4 -nt -sns --host 127.0.0.1 --port 8178
curl -F file=@frase.wav -F response_format=json -F temperature=0.0 -F audio_ctx=512 http://127.0.0.1:8178/inference

# Parakeet v3 (prints the time taken)
./sherpa/sherpa-onnx-offline.exe --encoder=parakeet/encoder.int8.onnx --decoder=parakeet/decoder.int8.onnx --joiner=parakeet/joiner.int8.onnx --tokens=parakeet/tokens.txt --model-type=nemo_transducer --num-threads=4 frase.wav

# Silero VAD: prints start and end of the speech
./sherpa/sherpa-onnx-vad.exe --silero-vad-model=silero_vad.onnx --silero-vad-threshold=0.5 --silero-vad-min-silence-duration=0.7 frase.wav voce.wav

# Piper (package piper-tts 1.9.2)
echo "Ho creato il task." | python -m piper_tts -m it_IT-paola-medium.onnx -f risposta.wav

# Claude (one request on the plan)
echo '{"type":"user","message":{"role":"user","content":"Ciao, mi senti?"}}' | claude -p --model haiku --effort low --input-format stream-json --output-format stream-json --verbose --include-partial-messages --tools "" --strict-mcp-config --restricted --setting-sources "" --no-session-persistence --system-prompt "Sei un assistente vocale: rispondi in italiano con una frase breve."
```

The scripts that produced the tables, with the raw results, are next to the voice samples, in
`%TEMP%\cli-companion-voci\misure`. It is a temporary folder: copy it elsewhere to keep it.

## 11. Limits

- Synthetic audio, few sentences, no real microphone, no speakers, no echo.
- The full chain has 20 turns in total, 2 of them with a tool: enough to say what is reachable, not
  to promise a worst case. Claude's times also depend on the network and on the time of day: these
  were measured at night.
- The laptop was on mains power: on battery it was not measured.
- Not measured: `speechSynthesis` in WebView2, integrated graphics acceleration, memory pressure with
  several agents running, a long conversation that fills the context.
- The memory figures come from different kinds of process (executables and Python), so they give
  an order of magnitude.
