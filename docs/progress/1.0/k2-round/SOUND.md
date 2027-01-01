# SOUND. The sounds and the music in the program

Every style has its own instrument for the same 22 sounds; while a person keeps turning, the turns play a written melody, and a finished orbit plays the whole theme. The program plays the files of the passed pages by the pages' rules.

Needs: nothing for piece 1; S7 piece a and P11 piece 1 (the settings page) for piece 2; each style as it is joined for piece 3 | Before: JOINT-LOOK | Size: M | Pieces: 3

`S/` is `renderer/shell/project`, `D/` is `tools/looklab/data/design`.

## Stands already

- `S/SoundEvents.cs`: `SoundTable` (17 events of `D/sound-events.json` with their cues), `ReceiptSounds` (takes the one stream `SolveEvents`), `Sounds` (one sound for one step, settings, repeats), `ISoundSink` with only `SilentSink` behind it. `M/Appearance.cs`: `SoundChoice` (muted, level 0 to 10, one switch for each cue), kept with the own settings; rows `sound`, `sound.level`, `cue.*`. No audio file and no player exist.
- The files: private: `styles/sound/out/<set>/<name>-<variant>.ogg`, with `styles/sound/line.json` (the written lines), `player.js` (the page's player) and `five-accepted.md5` (530 checksums of the five accepted sets; the sixth, `g1`, is byte for byte `g1-bell-2027-01-01`). They are calculated by own code, no recording is in them. All ogg together are 6.2 MB. They are final: nobody renders, trims or levels them anew.
- Sets and styles: g1 `graphite`, gz1 `graphite-expanded`, gz3 `graphite-bold`, p1 `paper`, pz1 `paper-expanded`, pz2 `paper-bold`.

## To build

- **SOUND.1** `tools/design/style_sounds.py <folder of the sets>`: copies the ogg files (never wav or mp3) to `D/styles/<id>/sounds/<name>-<variant>.ogg`, writes `sounds.json` for each style (`magic600-style-sounds`, version 1: names with their number of variants, written lines, sha256, length in ms and peak of each file) and refuses a set with a missing name, a gap in the variants, a checksum that differs from the accepted ones, or a line that names a variant that is not there. `--check` proves what stands in the repository without the private folder.
- **SOUND.2** What must come out: 51 files each for `graphite`, `graphite-expanded`, `graphite-bold` and `paper`, 52 each for `paper-expanded` and `paper-bold`, 308 in all. Variants: turn 9; settle, stop 3; commit, drop, filter, find, preview, redo, refuse, room, undo 2; check-ok, done, fault, lock, unlock, run, reward, small-reward 1; grow 6 in the Graphite sets and 5 in the Paper sets; take 4 in the Graphite sets, 5 in `paper`, 6 in the two others.
- **SOUND.3** `tools/looklab/app/Chrome/Model/Style/SoundSet.cs`, without Godot: chooses the variant. A name with a written line walks along it, one entry a call, and begins again after more than four seconds of rest. Any other name: a random variant, never the same twice running. `commit` takes the variant of the last `preview` (modulo its number), because it closes what the preview left open.
- **SOUND.4** The lines, as `line.json` has them (the number is the variant):
  - `turn`: graphite `0 3 5 4 1 6 7 3 2 4 5 6 1 3 8 4`; graphite-expanded `2 5 7 5 0 7 5 7 3 5 8 5 4 8 5 8 3 6 8 6 1 8 6 8 2 6 7 6 1 7 6 7`; graphite-bold `0 5 6 1 7 5 2 6 8 5 7 0 6 5 3 8 1 5 7 0 6 8 2 5 6 7 5 4 8 6 3 7`; paper `3 7 5 1 5 7 2 6 8 4 8 6 3 6 8 2 6 7 0 8 6 1 5 6`; paper-expanded `2 5 6 7 3 5 7 2 6 7 8 6 0 8 7 5 1 8 5 7 3 6 7 2 5 6 7 8 4 8 6 7`; paper-bold `1 5 8 4 7 8 3 7 2 6 7 1 6 5 2 6 3 8 7 2 6 8 1 5 0 7 6 1 5 7 2 6`.
  - `take`: graphite none; graphite-expanded `1 2 1 3 0 3 2 3`; graphite-bold `1 2 1 3 1 2 0 2`; paper `3 1 2 4 3 2 1 0 3 1 2 4 3 0 2 1`; paper-expanded `4 5 4 2 3 1 0 1 2 4 2 0 1 5 4 3`; paper-bold `0 5 4 3 2 1 3 2 1 4 3 1 0 2 4 1`.
  - `grow`: graphite `0 1 2 3 4 1 3 5`; graphite-expanded `2 0 2 3 4 3 1 3 1 2 1 5`; graphite-bold `4 5 4 3 2 1 0 1 0 3 2 5`; paper `3 0 1 3 2 0 1 4 3 1 0 2`; paper-expanded `0 1 0 4 2 3 1 2 0 3 4 1`; paper-bold `0 4 3 2 3 1 2 1 4 3 2 1`.
- **SOUND.5** Loudness: `take`, `turn`, `stop`, `settle` and `grow` come often: each is at `max(.3, .88^n)` of its level, n being how many of these five sounded in the last 2.5 seconds, and its pitch wanders by at most .4 %. A new `turn` takes the tail of the one before: it fades from .02 s on with a time constant of .07 s. The options of a call are the place from left to right (times .7), softer (0 to 1), pitch and a delay.
- **SOUND.6** `S/SoundPlayer.cs`, an `ISoundSink`: all files of the chosen style are read and decoded once, off the window's thread, when the style comes on (`AudioStreamOggVorbis`); nothing is read at a press. 24 voices at most; the oldest of the five frequent ones gives way, never a reward. Place by five buses at -.7, -.35, 0, .35, .7, chosen by where the thing stands in the window. One limiter at -1 dB behind them; the device's loudness is never changed.
- **SOUND.7** `hush`: fade with a time constant of 8 ms and stop after 50 ms: when sound is switched off, the style changes, the solve closes, the window is minimized. A change of device or a device that is missing does not stop the program; the sign shows "no device" and the player tries again when the device list changes.
- **SOUND.8** The table: `D/sound-events.json` becomes version 2: each event names its sound of the 22 in place of `repeat.variants`, `within` and `steps` (these go: the player has the rules). Its order stays the order in which one step is given its sound.

| Event | Sound | Cue | Until the person says otherwise |
| --- | --- | --- | --- |
| a commit of one turn | `turn` | `cue.twist` | on |
| a commit of a row of steps or a macro | `commit` | `cue.twist` | on |
| the same in Jumble, sweep and repair | `turn`, `commit` | `cue.jumble_twist` | on |
| one step back, one step on | `undo`, `redo` | `cue.twist` | on |
| a jump in the history | `undo` or `redo` by its direction, once | `cue.history` | off |
| a job of the list ends | `done` | `cue.task` | on |
| a job or a script still runs 400 ms after its start | `run` | `cue.task` | on |
| a job stopped by a fault of the program | `fault` | `cue.fault` | off |
| first piece of an orbit home, a block together, colours restored | `small-reward` | `cue.milestone` | on |
| an orbit finished | `reward` | `cue.orbit` | on |
| the whole solve | `reward` | `cue.whole` | on |
| lock, unlock | `lock`, `unlock` | `cue.lock` | off |
| next piece, strip | `take` | `cue.next`, `cue.strip` | off |
| a preview comes, goes | `preview`, `drop` | `cue.preview` | off |
| the row of steps is complete and can be committed | `check-ok` | `cue.ready` | off |
| a refusal | `refuse` | `cue.refused` | off |
| a grip, macro or marker is taken, the dial reaches a stop, a held turn falls into its stop | `take`, `stop`, `settle` | `cue.hand` | off |
| another room | `room` | `cue.room` | off |
| the finder opens or goes to its hit | `find` | `cue.find` | off |
| the filter's sentence changes | `filter` | `cue.filter` | off |
| a part unfolds, a level of the lessons opens | `grow` | `cue.grow` | off |

- **SOUND.9** What counts is the commit, never the preview: with the cues that are on, looking, dragging, previews and dropped tries are silent [S1.1 to S1.4].
- **SOUND.10** One step gives one sound at once: that of its turn. What it finished follows 450 ms later, and of several finished things only the first in the table's order. A `reward` that follows another within three seconds waits until that one has ended. A whole solve is heard after the moment of stillness (`solve.still`), together with its light.
- **SOUND.11** The end of a check or a search has no sound in any setting [ADR-D02.37], and no cue that is on by default tells a good result from a bad one [D01.56]. `check-ok` says only that the row can be committed, `refuse` only that nothing happened.
- **SOUND.12** A held key or a fast hand: each commit asks for a sound; more than 25 a second are thinned to 25, and the line goes on by one for each sound that is heard. A replay of a stretch plays its turns at the speed at which it is shown, at half level; a jump plays one sound.
- **SOUND.13** While another window is in front only `done`, `small-reward` and `reward` sound; while the window is minimized only `done`. In a picture or film that the program writes there is no sound.
- **SOUND.14** Reduced motion changes no sound. Sound carries no news of its own: each event has its words and its mark on the screen (the table's column `seen`), also with sound off.
- **SOUND.15** The settings: `Sound` on or off (also the tool `sound`: on, off, no device, as three signs), level 0 to 10, one line for each cue with its switch and "Hear it" (P11.5), which plays the sound of the chosen style at the set level, walks the written line when it is pressed again, and sounds also while the cue is off. "Hear it" on `cue.twist` plays eight notes of the line.
- **SOUND.16** Style and sound: the set of the chosen style; `plain` has none of its own and takes that of `graphite` or `paper` by the theme. The swap `sounds` lets a person keep one set in all styles (JOINT-LOOK.17). A style without a file for a name is silent there and the log says it once.
- **SOUND.17** The product: the files of all six styles lie in the ZIP; `build_shell.py` copies them; `About and licences` says that the sounds are this project's own, calculated by its code, with no recording in them.
- **SOUND.18** The delay from the receipt of a commit to the first sample is at most 40 ms at the 99th percentile on the owner's machine, and the player costs at most .1 ms of the window's thread in any frame.

## Must never happen

- A sound for a preview with the default settings; two sounds at once for one step; a sound that comes when its step has been taken back.
- A press, the engine or a play waits for a sound; a file is read or decoded in a frame.
- A sound goes on in another window, after a mute, or after the end of the program.
- A level that grows with the number of sounds; a click at a start or an end.
- A file of the sets is changed, or a wav, a reference recording or a file from `ref/` enters the repository.

## Meets others

- `D/sound-events.json`, `D/motion.json` (their cues are held to each other) and `SoundEvents.cs`: this package alone. P11 has the page of settings and asks `SoundTable` for the lines. P7 and the jobs list say when a script runs. W9 gives the event "a level opens".

## Done when

1. `tests/K2SoundTests.cs`: lines, pauses, no twin variants, loudness after 20 turns, order, what is finished after what, 25 a second, hidden window, mute, table version 2, refusals of a bad set. `style_sounds.py --check` runs in CI.
2. Real window with sound on, in each of the six styles: turn twenty times fast and hear the line; stop five seconds and hear it begin again; preview, drop, commit a macro, step back and on, finish an orbit in a test copy, run a script, lose the focus, mute in the middle of a reward, pull the headphones out.
3. A recording of the program's output against the page's for ten turns, one commit and one reward: same variants, levels within 1 dB.
4. SOUND.18 measured over 200 commits.

## Cut into pieces

- SOUND-a, files and choice: SOUND.1, SOUND.2, SOUND.3, SOUND.4, SOUND.5
- SOUND-b, player and table: SOUND.6, SOUND.7, SOUND.8, SOUND.9, SOUND.10, SOUND.11, SOUND.12, SOUND.13
- SOUND-c, settings, styles, product, measure: SOUND.14, SOUND.15, SOUND.16, SOUND.17, SOUND.18

## Not here

- The film's music; new sounds; the settings page itself: P11.
- Contradictions: the hand-overs of the pages hold recipes and levels that nobody had heard: the files of 1 January replace them. Today's table has four variants, .4 s and three steps: the page's rules replace them. The page also sounds for refusals and checks; the owner's pick S1 wants only turns, jobs and finished things on: the others are there and off. The page is silent when hidden; in the program the end of a job is worth hearing then.
