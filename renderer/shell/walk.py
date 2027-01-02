"""Plays a walk through the program's real window that names controls and no pixels.

    python renderer/shell/walk.py renderer/shell/walks/short.py --program DIR --start DIR [--out DIR]

With M600_PLACES the program writes a list of what can be pressed or read now (tools/looklab/app/Chrome/Model/SeenControls.cs). A walk is a
file with STATE, the start state to open, LIMIT, its seconds, and a function `walk`, in which one writes:

    press("session.undo")                          a control by its name, or by the row of the command that it runs
    key("J"); key("Ctrl+K"); write("O01.C1.ab")    keys go where the program has its focus; `write` needs a field that has it
    see("locks.layer.Pieces", closed=True)         that it is there and stands so; also open, on, enabled, focused, covered
    gone("steps.loose")                            that it is not there
    words("steps.says", "Pieces is closed")        that these words stand in it
    shot("the two steps")                          a picture, only where a picture is the result
    close()                                        the window is asked to close, and the program ends by itself

`words="Moves"` in press, see and gone means the one among several that has these words. A step waits up to 3 seconds for what it names (`within=`
for longer), and a press until the control stands still, is enabled and is not covered. A step that does not go ends the walk with the name, the
nearest names and the last list. Nothing in a walk can go on after that, and a walk in which a step was never reached has failed too.

A walk ends at once when a person touches the keyboard or the mouse. Exit code: 0 the walk went, 1 it did not, 3 a person ended it.
--program is a program folder as renderer/shell/program.py lays it, --start the folder of the prepared states; the play gets a copy. What it
writes (the world with the solve, pictures, the lists) is private and goes to --out, a new folder, which by default is a temporary one.
"""
from __future__ import annotations

import argparse
import ast
import ctypes
import difflib
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "k2_reference"))
import window  # noqa: E402

FORMAT, VARIABLE = "magic600-places-1", "M600_PLACES"
WAIT, STILL, POLL = 3.0, .3, .04  # the program looks at its window every .2 s and writes only what changed
QUICK, SETTLE, START, END = .15, 1.5, 90, 20
VERBS = ("press", "key", "write", "see", "gone", "words", "shot", "close")
STATES = {"closed": ("is", "closed"), "open": ("is", "open"), "on": ("on", True), "enabled": ("enabled", True), "focused": ("focused", True), "covered": ("covered", True)}


class Fault(BaseException):
    """A step did not go. No `except Exception` of a walk takes it, and Walk keeps it whatever a walk takes."""


class Person(BaseException):
    """Somebody else has the machine now."""


def nearest(name: str, places: list[dict], most: int = 6) -> list[str]:
    """The names, and the rows of commands, that are most like this one."""
    names = sorted({one[key] for one in places for key in ("name", "row") if key in one})
    close = difflib.get_close_matches(name, names, most, .5)
    part, last = name.split(".")[0] + ".", name.split(".")[-1].lower()
    return (close + [one for one in names if one not in close and (one.startswith(part) or last in one.lower())])[:most]


def line_of(one: dict) -> str:
    signs = [sign for sign in ("covered", "twice", "on", "focused") if one.get(sign)] + ([] if one.get("enabled", True) else ["disabled"]) + ([one["is"]] if "is" in one else [])
    return f"{one['name']}  {one['kind']}  {one['words']!r}  {one['at']}" + (f"  row {one['row']}" if "row" in one else "") + (f"  ({', '.join(signs)})" if signs else "")


class Walk:
    """The steps of one walk. `api` is window.Api, `ended` answers the program's exit code or None, `person` whether somebody touched the machine."""

    def __init__(self, api, listing: Path, out: Path, ended, person, limit: float = 90, clock=time, say=print) -> None:
        self.api, self.listing, self.out, self.ended, self.person, self.clock, self.say = api, listing, out, ended, person, clock, say
        self.until = clock.monotonic() + limit
        self.list: dict | None = None
        self.raw, self.since = None, clock.monotonic()
        self.failed: BaseException | None = None
        self.done: set[int] = set()
        self.closing = self.closed = False
        self.pictures, self.down = 0, []

    # ---- what the program says -----------------------------------------------------------------------------------------

    def look(self) -> None:
        """Takes the list if there is another one. A list is whole or it is none: one that is no list ends the walk."""
        self.alive()
        try:
            raw = self.listing.read_bytes()
        except OSError:  # not written yet, or just being put in its place
            return
        if raw == self.raw:
            return
        try:
            found = json.loads(raw)
        except ValueError:
            raise Fault("the program's list is no whole one") from None
        if not isinstance(found, dict) or found.get("format") != FORMAT:
            raise Fault("the program's list has another form than this player reads")
        self.raw, self.list, self.since = raw, found, self.clock.monotonic()

    def alive(self) -> None:
        if self.failed:
            raise self.failed
        if self.person():
            raise Person("a person touched the machine")
        if self.clock.monotonic() > self.until:
            raise Fault("the walk's time is over")
        if not self.closing and (code := self.ended()) is not None:
            raise Fault(f"the program has ended by itself, with exit code {code}")

    @property
    def places(self) -> list[dict]:
        return self.list["places"] if self.list else []

    def named(self, name: str, words: str | None = None) -> list[dict]:
        """Those of this name, or if there are none, of this command; of them those with these words."""
        of = [one for one in self.places if one["name"] == name] or [one for one in self.places if one.get("row") == name]
        return of if words is None else [one for one in of if words in one["words"]]

    def handle(self, one: dict) -> int:
        return self.list["windows"][one.get("window", 0)][0]

    def rest(self, least: float = STILL, most: float = SETTLE) -> None:
        """Until the program has had time to look at its window again and says nothing new, or for `most` seconds: something may always move."""
        begun = self.clock.monotonic()
        while (now := self.clock.monotonic()) - begun < most:
            self.look()
            if now - max(begun, self.since) >= least:
                return
            self.clock.sleep(POLL)

    def wait(self, within: float, asks) -> dict:
        """What `asks` finds, as soon as it finds it. Until then it says why not."""
        end = self.clock.monotonic() + within
        while True:
            self.look()
            found = asks()
            if isinstance(found, dict):
                return found
            if self.clock.monotonic() >= end:
                raise Fault(found)
            self.clock.sleep(POLL)

    def one(self, name: str, words: str | None) -> dict | str:
        found = self.named(name, words)
        if len(found) == 1:
            return found[0]
        having = f" with the words {words!r}" if words is not None else ""
        if found:
            return f"{len(found)} controls have this name{having}, so it names none: {' | '.join(line_of(one) for one in found[:4])}"
        if words is not None and (others := self.named(name)):
            return f"nothing of this name has the words {words!r}: {' | '.join(repr(one['words']) for one in others[:4])}"
        return "there is no such control. Nearest: " + (", ".join(nearest(name, self.places)) or "none")

    # ---- input ---------------------------------------------------------------------------------------------------------

    def ours(self, handle: int | None = None) -> int:
        """The program's window in front, and that is the one of the control if it is given."""
        front = self.api.front()
        if front not in self.api.windows():
            raise Fault("another program's window is in front")
        if handle is not None and front != handle:
            self.api.bring_to_front(handle)
            if self.api.front() != handle:
                raise Fault("the control's window does not come to the front")
        return self.api.front()

    def send(self, events: list[tuple], check=None) -> None:
        try:
            for event in events:
                self.alive()
                if check:
                    check(event)
                self.ours()
                hold = event[0] in ("key", "button", "letter") and event[-1] is True
                if hold:
                    self.down.append(event)
                if not self.api.send(event):
                    raise Fault("Windows took no input")
                if event[0] in ("key", "button", "letter") and event[-1] is False:
                    self.down = [one for one in self.down if one[:-1] != event[:-1]]
                self.clock.sleep(window.LETTER if event[0] == "letter" else window.GAP)
        finally:
            self.release()

    def release(self) -> None:
        """Nothing stays down, however a step ends."""
        while self.down:
            self.api.send((*self.down.pop()[:-1], False))

    # ---- the steps -----------------------------------------------------------------------------------------------------

    def press(self, name: str, words: str | None = None, button: str = "left", within: float = WAIT) -> None:
        begun, same, last = self.clock.monotonic(), self.clock.monotonic(), None

        def ready() -> dict | str:
            nonlocal same, last
            before = self.clock.monotonic()
            found = self.one(name, words)
            if isinstance(found, str):
                last = None
                return found
            if not found["enabled"]:
                last = None
                return "it is there and disabled: " + line_of(found)
            if "press" not in found:
                last = None
                return ("it is covered: " if found.get("covered") else "it is nothing to press: ") + line_of(found)
            handle = self.handle(found)
            x, y = found["press"]
            _, width, height = self.list["windows"][found.get("window", 0)]
            # A program that does not answer at once may have moved it and not said so yet.
            answers = self.api.answers(handle)
            now, where = self.clock.monotonic(), (handle, tuple(found["at"]), x, y)
            if not answers or now - before > QUICK or where != last:
                last, same = where, now
                return "it does not stand still: " + line_of(found)
            if tuple(self.api.size(handle)) != (width, height) or not (0 <= x < width and 0 <= y < height):
                return "it is outside the window: " + line_of(found)
            return found if now - same >= STILL else "it does not stand still: " + line_of(found)

        while True:
            found = self.wait(max(0., within - (self.clock.monotonic() - begun)), ready)
            handle = self.ours(self.handle(found))
            place = self.api.on_screen(handle, *found["press"])
            if self.api.under(*place) != handle:
                raise Fault("another window lies over it: " + line_of(found))
            self.send([("move", *place)])
            # Under the pointer a list may open, a drawer may come out. What is pressed is what stands there after that.
            self.rest(STILL, STILL + POLL)
            again = self.one(name, words)
            if isinstance(again, dict) and again.get("press") == found["press"] and again["at"] == found["at"] and again["enabled"] and self.handle(again) == handle:
                break
            last = None
            if self.clock.monotonic() - begun > within:
                raise Fault("it does not stay under the pointer: " + (again if isinstance(again, str) else line_of(again)))

        def same_place(_: tuple) -> None:
            if tuple(self.api.pointer()) != tuple(place):
                raise Person("somebody else moved the pointer")
            if self.api.under(*place) != handle:
                raise Fault("another window came over it: " + line_of(found))
        self.send([("button", button, True), ("button", button, False)], same_place)
        self.rest()

    def key(self, chord: str, times: int = 1) -> None:
        *held, name = chord.split("+")
        unknown = [one for one in (name, *held) if one not in window.SCAN]
        if unknown:
            raise Fault(f"there is no key {', '.join(unknown)}")
        for _ in range(times):
            self.ours()
            self.send(window.events({"do": "press", "key": name, "with": held}))
            self.rest()

    def write(self, text: str, within: float = WAIT) -> None:
        def field() -> dict | str:
            return next((one for one in self.places if one["focused"] and one["kind"] == "field" and one["enabled"]), "no field has the keys")
        self.wait(within, field)
        self.ours()
        self.send(window.events({"do": "type", "text": text}))
        self.rest()

    def see(self, name: str, words: str | None = None, within: float = WAIT, **stands: bool) -> dict:
        if unknown := set(stands) - set(STATES):
            raise Fault(f"nothing stands as {', '.join(sorted(unknown))}; there are {', '.join(STATES)}")

        def so() -> dict | str:
            found = self.one(name, words)
            if isinstance(found, str):
                return found
            # What has no lock is neither closed nor open.
            lacks = [state for state, wanted in stands.items() if (STATES[state][0] == "is" and "is" not in found) or (found.get(STATES[state][0]) == STATES[state][1]) is not wanted]
            return f"it is there and not {', '.join(f'{one}={stands[one]}' for one in lacks)}: {line_of(found)}" if lacks else found
        return self.wait(within, so)

    def gone(self, name: str, words: str | None = None, within: float = WAIT) -> None:
        since = self.clock.monotonic()

        def away() -> dict | str:
            nonlocal since
            if found := self.named(name, words):
                since = self.clock.monotonic()
                return "it is still there: " + line_of(found[0])
            # One list without it may be from before it came.
            return {} if self.list and self.clock.monotonic() - since >= STILL else "it is not gone for long enough"
        self.wait(within, away)

    def words(self, name: str, text: str, within: float = WAIT) -> str:
        def said() -> dict | str:
            found = self.one(name, None)
            if isinstance(found, str) or text in found["words"]:
                return found
            return f"the words {text!r} do not stand in it: {line_of(found)}"
        return self.wait(within, said)["words"]

    def shot(self, what: str) -> Path:
        self.rest()
        self.pictures += 1
        return self.picture(f"shot-{self.pictures:02d}.png")

    def picture(self, name: str) -> Path:
        handle = self.ours()
        width, height = self.api.size(handle)
        drawn = self.api.draw(handle, width, height)
        if not drawn:
            raise Fault("the window gives no picture")
        path = self.out / name
        path.write_bytes(window.png(drawn, width, height))
        return path

    def close(self, answer: str | None = None, within: float = END) -> None:
        """Asks the window to close, as its cross does. `answer`: the button of the question that has to come."""
        self.look()
        self.closing = True
        self.api.ask_to_close(self.list["windows"][0][0])
        if answer:
            self.press(answer)
        end = self.clock.monotonic() + within
        while (code := self.ended()) is None:
            self.look()
            if self.clock.monotonic() >= end:
                raise Fault(f"the program has not ended in {within:g} s")
            self.clock.sleep(POLL)
        if code != 0:
            raise Fault(f"the program ended with exit code {code}")
        self.closed = True

    # ---- the walk ------------------------------------------------------------------------------------------------------

    def step(self, number: int, line: int, verb: str, arguments: tuple, named: dict):
        """One step of the walk's file. Once one has failed, every later one fails as it did, whoever took the first."""
        if self.failed:
            raise self.failed
        if self.closed:
            self.failed = Fault(f"line {line}, {verb}: the program is closed already")
            raise self.failed
        said = ", ".join([*map(repr, arguments), *(f"{key}={value!r}" for key, value in named.items())])
        try:
            answer = getattr(self, verb)(*arguments, **named)
        except Fault as why:
            self.failed = Fault(f"line {line}, {verb}({said}): {why}")
        except Person as why:
            self.failed = why
        except Exception as why:  # a wrong argument of the walk, or a call of Windows
            self.failed = Fault(f"line {line}, {verb}({said}): {type(why).__name__}: {why}")
        if self.failed:
            raise self.failed from None
        self.done.add(number)
        self.say(f"{verb}({said})")
        return answer


def read(path: Path) -> tuple[dict, dict[int, tuple[int, str]], object]:
    """A walk's file: its constants, its steps as number: (line, verb), and its code, in which each step says its own number."""
    tree = ast.parse(path.read_text(encoding="utf-8"), str(path))
    steps: dict[int, tuple[int, str]] = {}
    called = {id(node.func) for node in ast.walk(tree) if isinstance(node, ast.Call)}
    for node in ast.walk(tree):
        if isinstance(node, ast.Name) and node.id in VERBS and (id(node) not in called or not isinstance(node.ctx, ast.Load)):
            raise Fault(f"line {node.lineno}: {node.id} can only be called, or nobody knows whether its step was made")
        if isinstance(node, (ast.FunctionDef, ast.ClassDef, ast.arg)) and getattr(node, "name", getattr(node, "arg", None)) in VERBS:
            raise Fault(f"line {node.lineno}: a walk makes no step of its own under the name of one")
    for node in [one for one in ast.walk(tree) if isinstance(one, ast.Call) and isinstance(one.func, ast.Name) and one.func.id in VERBS]:
        number = len(steps) + 1
        steps[number] = (node.lineno, node.func.id)
        node.args[:0] = [ast.copy_location(ast.Constant(one), node) for one in (number, node.lineno)]
    given = {node.targets[0].id: node.value.value for node in tree.body
             if isinstance(node, ast.Assign) and isinstance(node.targets[0], ast.Name) and isinstance(node.value, ast.Constant)}
    if not steps or not any(isinstance(node, ast.FunctionDef) and node.name == "walk" for node in tree.body):
        raise Fault("the file has no function `walk` with steps in it")
    return given, steps, compile(tree, str(path), "exec")


def run(walk: Walk, steps: dict[int, tuple[int, str]], code: object) -> str | None:
    """Plays it. The answer is why it did not go, or None."""
    def verb(name: str):
        return lambda number, line, *arguments, **named: walk.step(number, line, name, arguments, named)
    names = {"__name__": "walk", **{name: verb(name) for name in VERBS}}
    try:
        exec(code, names)  # noqa: S102 (a walk is code of this repository)
        names["walk"]()
    except (Fault, Person) as why:
        walk.failed = walk.failed or why
    except BaseException as why:  # a walk that ends itself has not come to its end
        walk.failed = walk.failed or Fault(f"the walk broke off: {type(why).__name__}: {why}")
    finally:
        walk.release()
    if walk.failed is None and (missed := [steps[number] for number in sorted(steps) if number not in walk.done]):
        walk.failed = Fault("steps that were never made: " + ", ".join(f"line {line} {name}" for line, name in missed))
    return None if walk.failed is None else str(walk.failed)


# ---- the machine -------------------------------------------------------------------------------------------------------

def watch(player: int) -> int:
    """A process of its own, so that no work of the player delays it: it ends with 3 as soon as a key or a mouse was used that no program sent,
    and with 0 when the player has ended. It records nothing."""
    from ctypes import wintypes as w
    user, system, hit = ctypes.WinDLL("user32", use_last_error=True), ctypes.WinDLL("kernel32", use_last_error=True), []
    hooked = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, ctypes.c_int, w.WPARAM, w.LPARAM)
    user.CallNextHookEx.argtypes, user.CallNextHookEx.restype = [w.HHOOK, ctypes.c_int, w.WPARAM, w.LPARAM], ctypes.c_ssize_t
    user.SetWindowsHookExW.argtypes, user.SetWindowsHookExW.restype = [ctypes.c_int, hooked, w.HINSTANCE, w.DWORD], w.HHOOK
    system.OpenProcess.restype, system.WaitForSingleObject.argtypes = w.HANDLE, [w.HANDLE, w.DWORD]

    def hook(offset: int, sent: int):
        def heard(number, what, at):
            if number >= 0 and not ctypes.cast(at + offset, ctypes.POINTER(w.DWORD))[0] & sent:
                hit.append(1)
            return user.CallNextHookEx(None, number, what, at)
        return hooked(heard)
    keys, mouse = hook(8, 0x10), hook(12, 0x01)  # the flags of a key and of the mouse, and the bit that a program sent it
    alive, message = system.OpenProcess(0x100000, False, player), w.MSG()
    if not alive or not user.SetWindowsHookExW(13, keys, None, 0) or not user.SetWindowsHookExW(14, mouse, None, 0):
        return 4
    print("watching", flush=True)
    while system.WaitForSingleObject(alive, 0) != 0:
        user.MsgWaitForMultipleObjects(0, None, False, 100, 0x4FF)
        while user.PeekMessageW(ctypes.byref(message), None, 0, 0, 1):
            pass
        if hit:
            return 3
    return 0


class Watcher:
    """Ends the program in the moment in which the watching process ends, whatever the player is doing then. Without it nothing is played."""

    def __init__(self, command: list[str], end) -> None:
        self.touched, self.over = threading.Event(), False
        self.process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, text=True)
        if self.process.stdout.readline().strip() != "watching":
            self.process.kill()
            raise Fault("nobody watches for a person, so nothing is played")

        def wait() -> None:
            self.process.wait()
            if not self.over:
                self.touched.set()
                end()
        threading.Thread(target=wait, daemon=True).start()

    def stop(self) -> None:
        self.over = True
        self.process.kill()
        self.process.wait()


def variables(world: Path, events: Path, program: Path, build: Path, listing: Path, identity: str, fixed: dict, overlay: str, runtime: str) -> dict[str, str]:
    """What the program gets beside its world. M600_UNIT is never in it: whoever plays a unit gets no list, and the program refuses one there."""
    return {name: str(build / path) for name, path in fixed.items()} | {
        "M600_CHROME": "1", "M600_RUN_ID": "walk", "M600_EVENTS_DIR": str(events), "M600_SESSION_DIR": str(world / "session"),
        "M600_OVERLAY_DIR": str(world / overlay), "M600_BUILD_IDENTITY": identity, VARIABLE: str(listing)} | (
        {"DOTNET_ROOT": str(program / runtime)} if (program / runtime).is_dir() else {})


def play(path: Path, program: Path, start: Path, out: Path, times: bool = False) -> int:
    import build_product
    import facts
    import surroundings
    import unit
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        raise SystemExit("--out is not empty")
    log, begun = (out / "walk.txt").open("w", encoding="utf-8"), time.monotonic()

    def say(text: str) -> None:
        line = f"{time.monotonic() - begun:6.1f} {text}"
        print(line, flush=True)
        print(line, file=log, flush=True)

    api = walk = watcher = None
    why, code = None, 1
    try:
        given, steps, compiled = read(path)
        state, world, listing = given.get("STATE", "M1"), out / "world", out / "places.json"
        surroundings.prepare(world, start / state, json.loads((start / f"{state}.json").read_text(encoding="utf-8")), program / facts.OVERLAY)
        (world / "home" / "Desktop").mkdir(parents=True, exist_ok=True)
        events = world / "events" / "1"
        events.mkdir(parents=True)
        build = next(program.rglob(Path(build_product.HOST_DLL).name)).parents[1]
        added = variables(world, events, program, build, listing, json.loads((build / "product.json").read_text(encoding="utf-8"))["identity"], unit.FIXED_ENV, facts.OVERLAY, unit.RUNTIME)
        api = window.Api()
        watcher = Watcher([sys.executable, "-I", str(Path(__file__).resolve()), "--watch", str(os.getpid())], lambda: api.end_job())
        begun = time.monotonic()
        process = api.start([str(unit.find_engine(program, build)), "--path", str(build / build_product.PROJECT), "--rendering-driver", "d3d12", "--render-thread", "safe",
                             "--windowed", "--resolution", "1280x720", "--log-file", str(events / "godot.log"), *(["--", "--play-times", str(out / "play-times.tsv")] if times else [])], surroundings.environment(world, added), world)
        walk = Walk(api, listing, out, process.poll, watcher.touched.is_set, float(given.get("LIMIT", 90)), say=say)
        while not (walk.list and api.windows()):
            walk.look()
            if time.monotonic() - begun > START:
                raise Fault("the program does not say what stands in its window")
            time.sleep(POLL)
        home = walk.list["windows"][0][0]
        if api.keyboard(home) != window.US:
            raise Fault("the keyboard is no US one, or the mouse buttons are swapped")
        walk.rest(1, 15)
        if api.front() != home:
            api.bring_to_front(home)
        say("the window is there")
        why = run(walk, steps, compiled)
        wrong = [one for one in sorted(world.glob("events/**/errors.log")) if one.read_text(encoding="utf-8", errors="replace").strip()]
        if why is None and wrong:
            why = "the program wrote errors: " + wrong[0].read_text(encoding="utf-8", errors="replace").strip()[:600]
        code = 0 if why is None else 1
    except (Fault, Person) as fault:
        why = str(fault)
    except Exception as fault:  # a folder that is no program or no start state, a program that does not start
        why = f"{type(fault).__name__}: {fault}"
    finally:
        if watcher and watcher.touched.is_set():
            why, code = "a person touched the machine: the walk ended at once", 3
        if walk and why and walk.list:
            (out / "last-list.txt").write_text("\n".join(map(line_of, walk.places)) + "\n", encoding="utf-8")
            if code != 3 and process.poll() is None:
                try:
                    walk.failed = None
                    walk.picture("failed.png")
                except (Fault, Person, OSError):
                    pass
        if watcher:
            watcher.stop()
        if api:
            api.end_job()
    say(f"THE WALK WENT: {len(walk.done)} steps" if code == 0 else f"THE WALK DID NOT GO: {why}")
    if code == 1 and walk and walk.list:
        say(f"the last list, {len(walk.places)} names, and what the window showed: {out}")
    log.close()
    return code


def main(arguments: list[str]) -> int:
    if arguments[:1] == ["--watch"]:
        return watch(int(arguments[1]))
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("walk", type=Path)
    parser.add_argument("--program", type=Path, required=True)
    parser.add_argument("--start", type=Path, required=True)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--play-times", action="store_true", help="write when each picture of a play was shown, to play-times.tsv in --out (tools/looklab/play_times.py reads it)")
    given = parser.parse_args(arguments)
    if sys.platform != "win32":
        raise SystemExit("a walk needs the program's real window on Windows")
    return play(given.walk.resolve(), given.program.resolve(), given.start.resolve(), (given.out or Path(tempfile.mkdtemp(prefix="walk-"))).resolve(), given.play_times)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
