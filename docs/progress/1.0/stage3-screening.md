# The screening script (S3-08): the design in detail

Status: a design of 31 December 2026. Nothing here is built, and no picture has been sent. The package
[S3-08](stage3-packages.md#s3-08-the-screening-script-design) holds the goal, the refusals, the reckoning of one call, the caps and the acceptance, and it wins
where the two differ. This page adds the route, what the model is told, the order of the pictures, the log of the money, and what becomes of every failure.

## 1. What must never happen

| | Never | What holds it |
| --- | --- | --- |
| P1 | A picture of the owner's machine is sent | Only a folder whose `index.json` has the format `magic600-windows-capture/1` and a commit on a pushed branch is read. `capture.ps1` alone writes that format, and it refuses to run outside a hosted runner |
| P2 | More is spent than allowed | The caps are constants in the script; a switch can only lower them. Each call is written down before it is sent |
| P3 | A missing answer reads as `fine` | Every picture starts as `cannot tell`, and only a readable line with its number changes that |
| P4 | A model that does not see decides | The control pictures are in the first batch. If it misses more than one of the four planted faults, no second batch is sent and no verdict is used |
| P5 | A picture is dropped without a word | Every scene of the index has one line in the result: a verdict, `no picture` or `not screened` |

## 2. The route

The script imports `tools/agents/gemini_call.py` and uses its function `call`, which that file offers to programs. It is the same call as the package's
command line, with the same task, caps and refusals:

```python
gemini_call.call("stage3-batch", prompt=text, files=pictures, allow_ignored=pictures, max_output_tokens=16384, hard_cap_gbp=0.65)
```

The prompt is passed as text and needs no file. The pictures are named relative to the checkout's root and lie inside it. The result holds `text`, `finish_reason` and `gbp`; a refusal raises `GeminiError` with the exit code and with
`cost_unknown`. The script never touches the key, and it does not open the wrapper's ledger.

The wrapper writes each file's path in front of its picture, and the model reads it. So the pictures of a batch are copied to `<out>/batches/b01/P01.png` and on,
the controls among them, and the script keeps the list of what each number is. A name such as `fault-clipped.png` would give the answer away.

## 3. Which pictures, and in what order

- `--in` is one capture folder, or the folder that `gh run download` fills, with one folder for each shard. All shards must name the same commit.
- Of each scene the last picture is taken. Pictures with the same SHA-256 are sent once, and the verdict goes to every scene that has it.
- With `--prior <verdicts.json>` of the last screened night, the scenes whose last picture has another digest than then, or was not screened then, come first.
  That is how "the panels changed since" is told: no list says which file draws which panel. After that the order is by name.
- The first batch holds the eight controls and up to twelve scenes, mixed with a recorded seed. Every other batch holds up to 20 scenes.

The controls stand in `tools/stage3/screening_controls/`: eight PNG files and `controls.json` with, for each, `fault` or `clean`, the kind of fault and the line
that the model is told. They are made from runner pictures of the build after the art round, so that nothing but the fault sets them apart.

## 4. What the model is told

`tools/stage3/screen_prompt.md` is the template; the script adds one line for each number: the first 300 characters of the script's `note`. All 124 scripts have
one, of 130 to 1,744 characters.

```text
Each picture shows a program's window on a machine without a graphics card. The puzzle itself is never drawn there: the views are empty,
and that is right. The window fills the screen. Compare each picture with its line below.
Answer with one JSON object on a line of its own for each picture, and nothing else:
{"id": "P01", "verdict": "fine" | "look at this" | "cannot tell", "what": "...", "where": "..."}
Use "look at this" for clipped text, a panel without content, labels that overlap, a wrong theme, or a control that the line names and the picture lacks.
```

Without the sentence about the empty views every picture would be flagged. One object on a line, not a list: when an answer is cut off, the lines before the cut
still count.

## 5. The money

| | GBP |
| --- | --- |
| Held for one call, before it is sent | 0.65 |
| Round 1 | 1.30 |
| Round 3 | 0.70 |
| Stage 3 in all | 2.00 |

- Rounds 2 and 4 have no share and are refused.
- `work/stage3/screening-spend.jsonl` in the main checkout (`gemini_call.main_checkout`) gets a line with 0.65 before a call and a line with the real cost after it. A
  call starts only while the round's sum and stage 3's sum, each with 0.65 added, stay within their caps.
- A line without its second one is a call that is still running or that died. It counts 0.65, and the script refuses to start until the integrator has closed it.
  So two runs beside each other cannot happen either.
- **How far it reaches.** The limit of 16,384 tokens counts thinking and answer together. So a call that is counted at 40,000 tokens of input or fewer really
  costs at most GBP 0.28 (0.19 for the output and 0.09 for the input), though 0.65 is held. Round 1 therefore gets at least three batches, which is 52 scenes. The
  103 scripts that play on a runner fill six; all six go out only if the first five cost GBP 0.13 each or less.

**One batch, then a stop.** Without `--go-on` the script sends the first batch, prints its cost, the number of readable answers and the cost of all batches at that
rate, and ends. The integrator reports the estimate once and starts it again with `--go-on`, which skips the batches that are done.

## 6. When a call fails

| What happens | What the script does |
| --- | --- |
| Refused at the cap (code 8): more than 40,000 tokens of input | Halves the batch. The controls stay together in the first half. A single picture that is too large is `not screened` |
| The pool is empty (7), the lock or the configuration fails (10) | Stops. The rest is `not screened` |
| The service gives an error or no answer (9) | No second try. The batch is `cannot tell`. Its cost is 0.65 when `cost_unknown` is set, else nothing |
| The answer is cut off, blocked or empty | The readable lines count; the rest is `cannot tell` |
| A number is missing, stands there twice, or has another verdict | `cannot tell` |

Thinking at the level that the wrapper sets can use up the whole limit: a code read of 30 November 2026 left three tokens for its answer. Then the controls count as
missed, the night has no verdicts, and the script stops after one batch.

If the model flags two or more of the four clean controls, the first line of the result says so. The verdicts are still used, since a flag costs only a second look.

## 7. What it leaves

In `<out>`, under `work/` and never committed: the batches with their answers, and `verdicts.json` with `verdicts.md` beside it.

```json
{
 "format": "magic600-stage3-screening/1", "round": "r1", "commit": "<40 hex>", "usable": true,
 "controls": {"planted": 4, "found": 4, "clean": 4, "flagged": 0},
 "scenes": [{"script": "tuning", "picture": "stage3-shard-2/07-tuning-chrome/0016.png", "sha256": "...", "batch": 1,
             "verdict": "look at this", "what": "clipped slider label", "where": "right dock"}]
}
```

The page lists the scenes marked `look at this` or `cannot tell` in groups of 20, each with its line, for the Claude subagent of S3-18. Its last list is
`not screened` and `no picture`.

Exit codes: 0 the verdicts can be used; 2 refused, nothing was sent; 3 they cannot be used, or the script stopped at an error. A part that did not fit under the cap
is no error, but its count stands in the first line.

## 8. Tests

`tests/test_stage3_screen.py`, with the fake service of `tests/test_gemini_call.py`, added to `CHECKS` in `tools/ci/run_headless.py`. Beside the package's list:

- a folder without an index, an index with another format, shards of two commits, rounds 2 and 4: refused, and the fake service was not called;
- the words `fault` and `clean` stand in no path and no line that is sent;
- 50,000 tokens counted: the batch is halved, and the controls stay together;
- two of four planted faults missed: no second batch, exit 3; an answer cut off in the middle of a line; the same number twice;
- a spend log with an open line: refused; two scenes with one picture: one is sent, both get the verdict;
- the scenes in the result are the scenes in the index, each once.

The controls of the tests are made PNG files, so the script can be finished before the art round; the real eight come after it.

## 9. Open

- If the first batch is cut off: fewer pictures in a batch, or a lower thinking level for this task in `gemini_models.json`. The second is a change to a critical path
  and the integrator's to decide.
- Whether 300 characters of a note say enough. The first batch shows it.
