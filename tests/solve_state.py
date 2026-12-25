"""The members of the window's classes that can keep something of a solve (K2 P2, after read 1).

The window outlives a solve: session.new, session.resume, session.practice and an undo open another one under it. Twice a
surface kept something of the solve that was left. So renderer/shell/solve-state.json names every member that could, and
says what a switch does with it; tests/test_renderer_shell.py (SolveState) fails while a member is missing there. Its
verdicts:

- `cleared`: the switch clears it, by the calls that the entry's name gives, from LifecycleAdapter.Clear or Shell.Switched.
- `follows`: it is read again from the solve that is open, or holds for one engine revision, and none comes back.
- `window`: the window's own (settings, layout, devices, input, measurements, the program's tables). It is kept.
- `texts`: the unsaved texts. They say themselves which opening they were read from (HeldDocument).
- `sample`: only the sample session, a sample file or the lab fills it.
- `value`: a part of a value that another member holds and replaces whole.

`members` reads the C# source without a compiler. It lists, for each class of the shell's project and of the chrome, the
fields and the properties that can change, and the collections that are filled in place. It leaves out what cannot keep a
solve: constants and tables of plain values, delegates and events, Godot's own controls, and the members of structs.
"""
from __future__ import annotations

import functools
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FOLDERS = ("renderer/shell/project", "tools/looklab/app/Chrome")
MODIFIERS = {"public", "private", "protected", "internal", "static", "readonly", "volatile", "new", "sealed", "override",
             "virtual", "abstract", "partial", "required", "unsafe", "extern", "async", "const", "event", "file"}
CONTROLS = set("Node Control Label Button LineEdit TextEdit CodeEdit VBoxContainer HBoxContainer BoxContainer CheckButton "
               "HFlowContainer CenterContainer MarginContainer PanelContainer ScrollContainer HSplitContainer PopupPanel "
               "PopupMenu ItemList ColorRect HSlider VScrollBar Timer Tween Font FontFile ImageTexture ShaderMaterial "
               "SceneTree".split())
TYPE = re.compile(r"\b(class|struct|record|interface|enum)\b(?:\s+(class|struct)\b)?\s+(\w+)")
FILLED = re.compile(r"^(?:System\.Collections\.Generic\.)?(?:List|Dictionary|HashSet|Queue|Stack|Sorted\w+|LinkedList|"
                    r"ISet|IDictionary|IList)<|\[\]$")
CHARACTER = re.compile(r"'(\\.[^']*|[^'\\])'")
STRING = re.compile(r'(\$*)(@?)(\$*)("+)')


def sources() -> list[Path]:
    return [path for folder in FOLDERS for path in sorted((ROOT / folder).rglob("*.cs"))
            if not {"obj", "bin", ".godot"} & set(path.relative_to(ROOT).parts)]


def string_end(text: str, i: int) -> int:
    """The end of the string that starts at `i`, its prefix included, with the strings in its holes."""
    start = STRING.match(text, i)
    held, verbatim, quotes, j = start.group(1) + start.group(3), start.group(2), len(start.group(4)), start.end()
    if quotes == 2:
        return j
    if quotes > 2:
        j = text.index('"' * quotes, j) + quotes
        while text[j] == '"':
            j += 1
        return j
    while text[j] != '"' or (verbatim and text[j + 1] == '"'):
        if text[j] == '"' or (text[j] == "\\" and not verbatim) or (held and text.startswith("{{", j)):
            j += 2
        elif text[j] == "{" and held:
            depth = 1
            while depth:
                j += 1
                if STRING.match(text, j):
                    j = string_end(text, j) - 1
                elif letter := CHARACTER.match(text, j):
                    j = letter.end() - 1
                else:
                    depth += (text[j] == "{") - (text[j] == "}")
            j += 1
        else:
            j += 1
    return j + 1


def blank(text: str) -> str:
    """`text` with its comments, strings, characters and directives as spaces, so that every bracket left is code."""
    out, i = [], 0
    while i < len(text):
        if text.startswith("//", i) or (text[i] == "#" and not text[text.rfind("\n", 0, i) + 1:i].strip()):
            j = text.find("\n", i)
            j = len(text) if j < 0 else j
        elif text.startswith("/*", i):
            j = text.index("*/", i) + 2
        elif STRING.match(text, i):
            j = string_end(text, i)
        elif letter := CHARACTER.match(text, i):
            j = letter.end()
        else:
            out.append(text[i])
            i += 1
            continue
        out.append(re.sub(r"[^\n]", " ", text[i:j]))
        i = j
    return "".join(out)


def close(code: str, i: int) -> int:
    """The place after the bracket that closes the one at `i`."""
    depth = 0
    while True:
        depth += (code[i] in "([{") - (code[i] in ")]}")
        i += 1
        if not depth:
            return i


def split(text: str, mark: str) -> list[str]:
    """`text` cut at each `mark` that stands outside its brackets, those of a type's arguments included."""
    flat = text
    while (inner := re.sub(r"\([^()]*\)|\[[^\[\]]*\]|\{[^{}]*\}|<[\w\s.,?_]*>", lambda m: "_" * len(m.group()), flat)) != flat:
        flat = inner
    cuts = [m.start() for m in re.finditer(r"(?<![=!<>])=(?![=>])" if mark == "=" else re.escape(mark), flat)]
    return [text[a + 1:b] for a, b in zip([-1] + cuts, cuts + [len(text)])]


def declared(text: str) -> tuple[set[str], str, str] | None:
    """The modifiers, the type and the name of a field or a property, or None for any other declaration."""
    words = " ".join(text.split())
    while words.startswith("["):
        words = words[close(words, 0):].strip()
    modifiers = set()
    while (word := re.match(r"(\w+) ", words)) and word.group(1) in MODIFIERS:
        modifiers.add(word.group(1))
        words = words[word.end():]
    cut = split(words, " ")
    if len(cut) != 2 or not re.fullmatch(r"\w+", cut[1]) or modifiers & {"const", "event"} or "delegate" in cut:
        return None
    return modifiers, cut[0], cut[1]


def types(code: str) -> dict[str, list[tuple[str, str]]]:
    """Each class and record of a file with its own members' declarations, a property's with its accessors."""
    found: dict[str, list[tuple[str, str]]] = {}

    def body(i: int, owner: str) -> int:
        start = i
        while True:
            if code[i] == "}":
                return i + 1
            if code[i] == ";":
                found.setdefault(owner, []).append((code[start:i], ""))
                i = start = i + 1
            elif code[i] in "([":
                i = close(code, i)
            elif code[i] == "{":
                head, end = code[start:i], close(code, i)
                assigned = len(split(head, "=")) > 1 or "=>" in head
                kind = None if assigned else TYPE.search(re.sub(r"\([^()]*\)", " ", head))
                if kind and "enum" not in kind.groups() and "struct" not in kind.groups():
                    body(i + 1, f"{owner}.{kind.group(3)}")
                elif not kind and not assigned:
                    found.setdefault(owner, []).append((head, " ".join(code[i:end].split())))
                    if initial := re.compile(r"\s*=(?!=)").match(code, end):
                        end = initial.end()
                        while code[end] != ";":
                            end = close(code, end) if code[end] in "([{" else end + 1
                i = end
                if not assigned:
                    start = i
            else:
                i += 1

    i = 0
    while mark := re.compile(r"[{;]").search(code, i):
        head = code[i:mark.start()]
        kind = TYPE.search(re.sub(r"\([^()]*\)", " ", head))
        i = mark.end()
        if mark.group() == "{" and kind:
            i = close(code, mark.start())
            if "enum" not in kind.groups() and "struct" not in kind.groups():
                body(mark.end(), kind.group(3))
    return found


@functools.cache
def project() -> tuple[str, ...]:
    return tuple(blank(path.read_text(encoding="utf-8")) for path in sources())


def members(codes: tuple[str, ...] | None = None) -> dict[str, set[str]]:
    """The names of the members that can keep something of a solve, by class; a class in a class is Outer.Inner."""
    codes = project() if codes is None else codes
    bases = {name: base.split(".")[-1] for code in codes
             for name, base in re.findall(r"\bclass (\w+)(?:\([^{;]*?\))?\s*:\s*([\w.]+)", code)}

    def control(kind: str) -> bool:
        name, seen = re.split(r"[<?\[]", kind)[0].split(".")[-1], set()
        while name in bases and name not in seen | CONTROLS:
            seen.add(name)
            name = bases[name]
        return name in CONTROLS

    def keeps(kind: str, fixed: bool, table: bool) -> bool:
        kind = kind.rstrip("?")
        if re.match(r"(System\.)?(Func|Action)\b", kind) or control(kind):
            return False
        if not fixed:
            return True
        held = split(kind[kind.index("<") + 1:-1], ",")[-1].strip() if kind.endswith(">") else ""
        return bool(FILLED.search(kind)) and not (held and (control(held) or re.match(r"(Func|Action)\b", held))) \
            and not (table and re.fullmatch(r"(string|int|uint|long|ulong|double|float|byte|bool|\(.*\))\[\]", kind))

    found: dict[str, set[str]] = {}
    for code in codes:
        for owner, declarations in types(code).items():
            for text, accessors in declarations:
                first, *more = split(text, ",")
                own = declared(split(first, "=")[0])
                changes = bool(re.search(r"\bset ?;", accessors)) if accessors else own and "readonly" not in own[0]
                if own and (changes or accessors in ("", "{ get; }")) and keeps(own[1], not changes, "static" in own[0]):
                    found.setdefault(owner, set()).update([own[2], *(split(name, "=")[0].strip() for name in more)])
    return found


def method(name: str) -> str:
    """The code of `Class.Method`, or nothing where no source has it."""
    owner, called = name.split(".")
    for code in project():
        if not re.search(rf"\bclass {owner}\b", code):
            continue
        if start := re.search(rf"\b(?:void|\w+\??) {called}\([^;{{]*?\)\s*(=>|{{)", code):
            brace = start.group(1) == "{"
            return code[start.start():close(code, start.end() - 1) if brace else code.index(";", start.end())]
    return ""
