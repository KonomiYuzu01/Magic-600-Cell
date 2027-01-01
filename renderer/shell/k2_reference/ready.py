"""Says in plain words whether this machine is ready for a run (packet.md, section 14). It changes nothing, sends nothing and starts no window.

    python -B renderer/shell/k2_reference/ready.py RUN

RUN is the folder of conduct.py, with `run.json`. Each line begins with `ok`, with `LOOK` for what a person has to judge, or with `CHANGE` for what
keeps a unit from beginning or would end one in the middle, and then it says what to do. Exit 0 if no line begins with CHANGE.

`machine` reads what the machine is, and `judged` says what that means. What cannot be read is a LOOK and never an ok. No line holds a name, a path or a
key: the folder is called "the run's folder", and of the key it says only whether there is one.
Standard library only.
"""
from __future__ import annotations

import calendar
import ctypes
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import play  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import window  # noqa: E402
from driver import Stop  # noqa: E402

CARD = "RTX 4070"  # the card of the machine that the owner named for run 2 (31 December 2026)
WIDE, HIGH = 1280, 720  # the program's window in pixels, which takes no notice of the scale
DISK, LEAST = 40, 10  # GB free before the run and in it: a long unit writes up to 1 GB of rows and 3 GB of pictures, and each of the 24 units keeps its world
PLANS = ("run.json", LAID := "laid.json")  # the run's units; under the second name until the program is sealed (start.py), and no unit begins before that
LONG_PATH = 60  # characters: the program's own files lie up to 150 deeper, and Windows ends at 260
HOURS = 48  # updates have to stay away for so long: the longest unit and a night
OK, LOOK, CHANGE = "ok", "LOOK", "CHANGE"


def asked(*command: str) -> str:
    """What a program of Windows prints, or nothing."""
    try:
        return subprocess.run(command, capture_output=True, stdin=subprocess.DEVNULL, timeout=20, creationflags=0x08000000).stdout.decode("ascii", "replace")
    except (OSError, subprocess.SubprocessError):
        return ""


def setting(group: str, name: str) -> list[int] | None:
    """A setting of the power plan, on mains and on battery. The words around the two numbers are in the language of Windows, so only the numbers count."""
    found = re.findall(r"0x([0-9a-fA-F]{8})\s*$", asked("powercfg", "/query", "SCHEME_CURRENT", group, name), re.M)
    return [int(one, 16) for one in found[-2:]] if len(found) >= 2 else None


def registry(path: str, name: str, user: bool = False) -> object:
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER if user else winreg.HKEY_LOCAL_MACHINE, path) as key:
            return winreg.QueryValueEx(key, name)[0]
    except OSError:
        return None


def tried(step) -> object:
    """What cannot be read is None."""
    try:
        return step()
    except (OSError, ValueError, KeyError, StopIteration, Stop, spend.Refused):
        return None


def machine(run: Path) -> dict:
    """What `judged` needs to know of this machine and of the run's folder."""
    begun = (run / PLANS[0]).is_file()
    plan = check.load(run / (PLANS[0] if begun else LAID))
    units = [check.load(run / name / "unit.json") for name in plan["units"]]
    api = window.Api()
    front = api.GetForegroundWindow()
    power = (ctypes.c_ubyte * 12)()
    ctypes.windll.kernel32.GetSystemPowerStatus(power)
    until = registry(r"SOFTWARE\Microsoft\WindowsUpdate\UX\Settings", "PauseUpdatesExpiryTime")
    build = check.ROOT / "packed.json"  # says when the folder was packed: no clock may stand before that
    return {
        "windows": sys.getwindowsversion().build, "python": sys.version_info[:2], "screen": tried(api.screen), "keyboard": tried(lambda: api.keyboard(front)),
        "sealed": tried(lambda: play.listing(plan["run"])[1]) if begun else None, "begun": begun,
        "swapped": bool(api.GetSystemMetrics(23)), "sticky": registry(r"Control Panel\Accessibility\StickyKeys", "Flags", user=True),
        "sleep": setting("SUB_SLEEP", "STANDBYIDLE"), "lid": setting("SUB_BUTTONS", "LIDACTION"), "mains": {0: False, 1: True}.get(power[0]),
        "updates": tried(lambda: calendar.timegm(time.strptime(until, "%Y-%m-%dT%H:%M:%SZ"))) if until else None,
        "now": time.time(), "packed": tried(lambda: check.load(build)["at"]) if build.exists() else None,
        "free": min(shutil.disk_usage(place).free for place in {run, *(Path(one["record"]["folder"]) for one in units)}) / 1e9,
        "folder": str(run), "home": str(Path.home()), "logins": sorted({one["login"] for one in units if one["channel"] == "subscription"}),
        "signed": [tried(lambda one=one: surroundings.signed(Path(one)) or (Path(one) / ".credentials.json").is_file())
                   for one in sorted({one["login"] for one in units if one["channel"] == "subscription"})],
        "client": all(shutil.which(one["client"][0]) for one in units if one["channel"] == "subscription"),
        "programs": all(Path(one["program"]).is_dir() for one in units),
        "refused": [note for name in plan["units"] if (note := refusal(run / name / "unit.json"))],
        "carry": plan["carry"], "keyed": play.keyed(), "ledger": tried(lambda: spend.Ledger().status(readonly=True)["stopped"] or "whole")}


def refusal(path: Path) -> str | None:
    """Why play.py would not begin this unit, by its file alone."""
    try:
        play.read(path)
    except Stop as stop:
        return stop.note
    except (OSError, ValueError, KeyError) as error:
        return type(error).__name__
    return None


def judged(of: dict) -> list[tuple[str, str]]:
    """What each fact means for a run, in the order in which a person would put it right."""
    said: list[tuple[str, str]] = []

    def say(good: bool | None, fine: str, wrong: str, unknown: str = "", least: str = CHANGE) -> None:
        said.append((OK, fine) if good else (LOOK, unknown) if good is None else (least, wrong))
    say(of["windows"] >= 22000, "Windows 11", "This is not Windows 11. Run 2 is meant for Windows 11.")
    say(of["python"] == (3, 14), "Python 3.14", "This is another Python than 3.14. Start the command of the run's folder, which brings its own.")
    say(of["programs"] and of["client"], "the program and Claude Code are there",
        "The program's folder is missing." if not of["programs"] else "Claude Code is not where the units look for it.")

    screen, sealed = of["screen"], of["sealed"]
    card = (sealed or screen or {}).get("card")
    say(CARD in card if card else None, f"the graphics card is the {CARD}",
        f"The run was sealed on {card}, not on the {CARD}." if sealed else
        f"The screen hangs on {card}, as in many laptops. Which one the program draws with shows when the first start opens it once, and a formal run begins on the {CARD} alone.",
        "The graphics card could not be read. The first start says with which one the program draws.", LOOK)
    if sealed and screen and (other := [name for name in play.SHOWN if screen[name] != sealed["screen"][name]]):
        was = sealed["screen"]
        said.append((CHANGE, f"The screen is not as it was when the run was sealed ({', '.join(other)}): {was['width']} by {was['height']} at {round(was['dpi'] / 0.96)}%. "
                             "Set it back, with the same screen as the main one. No unit begins before that, and none is lost."))
    say(screen["width"] >= WIDE and screen["height"] >= HIGH + 80 if screen else None, "the screen is large enough",
        f"The screen is too small: the window needs {WIDE} by {HIGH} pixels and its frame.", "The size of the screen could not be read.")
    scale = round(screen["dpi"] / 0.96) if screen else None
    say(scale == 100 if screen else None, "the scale of the screen is 100%",
        f"The scale of the screen is {scale}%. The window keeps its {WIDE} by {HIGH} pixels, so nothing is lost, but do not change the scale after the first unit.",
        "The scale of the screen could not be read. Do not change it after the first unit.", LOOK)

    say(None if of["keyboard"] is None else of["keyboard"] == window.US or of["swapped"], "the keyboard has the keys of a US one",
        "The keyboard in use has other keys than a US one. Choose \"English (United States)\" or the Chinese one with Windows key and Space, and leave it there.",
        "The keyboard could not be read. Choose \"English (United States)\".")
    say(not of["swapped"], "the mouse buttons are not swapped", "The left and right mouse buttons are swapped. Set the left one as the primary button.")
    sticky = of["sticky"]
    say(None if sticky is None else not int(sticky) & 4, "the shortcut for sticky keys is off",
        "The shortcut for sticky keys is on: five presses of Shift would put a question over the program. Turn it off in Settings, Accessibility, Keyboard.",
        "The shortcut for sticky keys could not be read. Turn it off in Settings, Accessibility, Keyboard.")

    say(of["mains"], "the machine is on mains", "The machine runs on its battery. Plug it in, and leave it plugged in.", "Is the machine plugged in? That could not be read.")
    say(of["sleep"][0] == 0 if of["sleep"] else None, "it does not go to sleep by itself on mains",
        "It goes to sleep by itself on mains. The run keeps it awake while it plays; set \"Sleep\" to \"Never\" all the same.", "When it goes to sleep could not be read. Set \"Sleep\" to \"Never\".", LOOK)
    say(of["lid"][0] == 0 if of["lid"] else None, "closing the lid does nothing on mains",
        "Closing the lid puts it to sleep. Nothing is lost, but the unit rests until it is open again. Leave it open.",
        "What closing the lid does could not be read. Leave it open: a closed lid loses nothing, but the unit rests.", LOOK)
    say(of["updates"] is not None and of["updates"] - of["now"] >= HOURS * 3600, f"updates are paused for more than {HOURS} hours",
        "Windows may install updates and restart. Nothing is lost by a restart, but nobody goes on by itself after one. Pause updates for a week in Settings, Windows Update.", least=LOOK)
    say(None if of["packed"] is None else of["now"] > of["packed"], "the clock is not behind",
        "The clock stands before the hour in which this folder was packed. Set it: the waits for the quota go by it.",
        f"The clock says {time.strftime('%Y-%m-%d %H:%M', time.localtime(of['now']))}. Is that right?")

    folder, home = of["folder"], of["home"].rstrip("\\/").lower() + "\\"
    say(folder.isascii() and " " not in folder and len(folder) <= LONG_PATH, "the run's folder has a short plain path",
        f"The path of the run's folder has a space, a letter that is not plain, or more than {LONG_PATH} characters. Move it to a short one at the top of a drive, such as m600 on drive C.")
    say(not any(place.lower().startswith(home) for place in (folder, *of["logins"])), "no folder of the run lies in your own one",
        "The run's folder or the sign-in lies in your user folder, whose path names you, and no unit would begin. Move it to a short one at the top of a drive, such as m600 on drive C.")
    need = LEAST if of["begun"] else DISK
    say(of["free"] >= need, f"{of['free']:.0f} GB are free", f"Only {of['free']:.0f} GB are free. Make room for at least {need}.")
    say(all(of["signed"]), "the sign-in for the run is there",
        "The sign-in's folder is missing, or it holds settings or texts of a person. Make an empty one and sign in there yourself." if None in of["signed"] else
        "Nobody has signed in for the run. Start Claude Code once with the run's own sign-in folder (in a packed folder: .\\go signin) and sign in yourself.")

    say(of["ledger"] == "whole", "the ledger is there", "There is no ledger on this machine yet. Make it once with \"spend.py create\"."
        if of["ledger"] is None else "The ledger is stopped, and a person has to look at it.")
    said.append((OK, "the paid way is shut, by the run's own word") if not of["carry"] else (OK, "a key for the paid way is set") if of["keyed"] else (
        LOOK, "There is no key for the paid way. The run waits then whenever the quota is used up. Set the key yourself in the window from which you start the run."))
    for note in dict.fromkeys(of["refused"]):
        said.append((CHANGE, f"A unit would not begin: {note}."))
    said.append((LOOK, "Close every program that may come to the front by itself, and use the subscription for nothing else while the run plays."))
    return said


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__.partition("\n\n")[2].partition("\n\n")[0])
        return 2
    said = judged(machine(Path(argv[0]).resolve()))
    for word, line in said:
        print(f"{word:<7}{line}")
    wrong = sum(word == CHANGE for word, _ in said)
    print("\nReady." if not wrong else f"\nNot ready: {wrong} to change.")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
