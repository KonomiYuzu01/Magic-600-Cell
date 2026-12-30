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
fields and the properties that can change, the collections that are filled in place, and the parameters of a class's own
head that its body uses. It leaves out what cannot keep a solve: constants, delegates and events, Godot's own controls, and
the members of structs. An array can be filled in place whatever its declaration says, so a table of the program's words is
named too.

What `members` does not see:

- a local that a lambda or an event handler keeps, and what a delegate, a timer or a task holds;
- a read-only member of a type that `FILLED` does not name and that keeps things inside itself, such as a StringBuilder or
  a stream. A type of the project is listed under its own name;
- the members of a struct, and the parameters in a record's head, which are parts of a value;
- what is kept outside these classes: a node's metadata, a control's text, a file, the host.

`Reader.wrong` says which entries of `cleared` are not true: a step that is not called on its class or on an object of it,
and a member that the method only reads. It reads words and runs nothing, so it does not see a condition or an early return
before a call or an assignment, nor the order of two of them. What a switch really leaves is run in LookLab, for
the classes that need no Godot: K2P2NothingOfTheEarlierSolveStays, K2P2MarksBelongToTheirSolve,
K2P2WhatTheStateListFoundIsCleared and K2P2TheClassMemoryIsTheOpenSolves.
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
FILLED = re.compile(r"^(?:System\.(?:\w+\.)*)?(?:List|Dictionary|HashSet|Queue|Stack|Sorted\w+|LinkedList|Concurrent\w+|"
                    r"PriorityQueue|Immutable\w+|ConditionalWeakTable|ObservableCollection|ISet|IDictionary|IList)<|\[\]$")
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


def captured(head: str, body: str) -> list[tuple[str, str]]:
    """The parameters in a class's own head that its body uses, as the fields that they are then. One that the body never
    assigns is as good as read-only."""
    given = re.search(r"\bclass \w+(?:<[^<>]*>)?\s*\(", head)
    if not given:
        return []
    found = []
    for one in split(head[given.end():close(head, given.end() - 1) - 1], ","):
        own = declared(split(re.sub(r"^\s*(?:params|in|ref|scoped)\b", "", one), "=")[0])
        if not own or not re.search(rf"(?<![\w.]){own[2]}\b", body):
            continue
        changes = re.search(rf"(?<![\w.]){own[2]}\s*(?:(?:[-+*/%&|^]|\?\?|<<|>>)?=(?![=>])|\+\+|--)"
                            rf"|(?:\+\+|--|\b(?:ref|out)\s+){own[2]}\b", body)
        found.append((f"{'' if changes else 'readonly '}{own[1]} {own[2]}", ""))
    return found


@functools.cache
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
                    for one in captured(head, code[i:end]):
                        found.setdefault(f"{owner}.{kind.group(3)}", []).append(one)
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
                for one in captured(head, code[mark.start():i]):
                    found.setdefault(kind.group(3), []).append(one)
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

    def keeps(kind: str, fixed: bool) -> bool:
        kind = kind.rstrip("?")
        if re.match(r"(System\.)?(Func|Action)\b", kind) or control(kind):
            return False
        if not fixed:
            return True
        held = split(kind[kind.index("<") + 1:-1], ",")[-1].strip() if kind.endswith(">") else ""
        return bool(FILLED.search(kind)) and not (held and (control(held) or re.match(r"(Func|Action)\b", held)))

    found: dict[str, set[str]] = {}
    for code in codes:
        for owner, declarations in types(code).items():
            for text, accessors in declarations:
                first, *more = split(text, ",")
                own = declared(split(first, "=")[0])
                changes = bool(re.search(r"\bset ?;", accessors)) if accessors else own and "readonly" not in own[0]
                if own and (changes or accessors in ("", "{ get; }")) and keeps(own[1], not changes):
                    found.setdefault(owner, set()).update([own[2], *(split(name, "=")[0].strip() for name in more)])
    return found


@functools.cache
def method_in(owner: str, called: str, code: str) -> str:
    if f"class {owner}" not in code or not re.search(rf"\bclass {owner}\b", code):
        return ""
    start = re.search(rf"\b(?:void|\w+(?:<\w+>)?\??) {called}\([^;{{]*?\)\s*(=>|{{)", code)
    if not start:
        return ""
    return code[start.start():close(code, start.end() - 1) if start.group(1) == "{" else code.index(";", start.end())]


def method(name: str, codes: tuple[str, ...] | None = None) -> str:
    """The code of `Class.Method`, its head included, or nothing where no source has it."""
    owner, called = name.rsplit(".", 1)
    return next(filter(None, (method_in(owner.split(".")[-1], called, code) for code in (project() if codes is None else codes))), "")


class Reader:
    """Reads what a method does, for the entries of `cleared`: which members it empties itself, and on what it calls."""

    PATH = r"(?:\w+(?:<[\w.]+>)?(?:\(\))?[?!]*\.)*"

    def __init__(self, codes: tuple[str, ...] | None = None):
        self.codes = project() if codes is None else codes
        self.kinds: dict[str, dict[str, str]] = {}
        self.bases: dict[str, set[str]] = {}
        for code in self.codes:
            for name, bases in re.findall(r"\b(?:class|interface) (\w+)[^:;{]*:\s*([^{;]+)", code):
                self.bases.setdefault(name, set()).update(base.strip().split(".")[-1] for base in bases.split(","))
            for owner, declarations in types(code).items():
                held = self.kinds.setdefault(owner.split(".")[-1], {})
                for text, _ in declarations:
                    if own := declared(split(split(text, ",")[0].split("=>")[0], "=")[0]):
                        held[own[2]] = own[1]

    def is_a(self, kind: str, owner: str) -> bool:
        """Whether an `owner` can stand where a `kind` is declared."""
        return kind == owner or any(self.is_a(kind, base) for base in self.bases.get(owner, ()) if base != owner)

    def named(self, kind: str) -> str:
        return re.split(r"[?<\[]", kind)[0].split(".")[-1]

    def kind(self, path: str, body: str, owner: str) -> str | None:
        """The class of what `path` names in a method of `owner`, or None where the source does not say it."""
        at: str | None = None
        for i, step in enumerate(re.sub(r"[?!]", "", path).split(".")):
            if step.endswith("()"):
                # What a method gives: its own type, or the one it is asked for (Find<ChromeFrame>()).
                name, _, asked = step[:-2].partition("<")
                head = next((head for code in self.codes if re.search(rf"\bclass {at or owner}\b", code)
                             and (head := re.search(rf"([\w.]+)\?? {name}\(\)", code))), None)
                at = self.named(asked.rstrip(">")) if asked else self.named(head.group(1)) if head else None
            elif step == "this" and not i:
                at = owner
            elif at is None:
                at = self.local(step, body, owner) if not i else None
                # The name of a class, with its namespaces before it.
                if at is None:
                    at = self.member(owner, step) if not i else None
                if at is None and step in self.kinds:
                    at = step
            else:
                at = self.member(at, step)
        return at

    def member(self, owner: str, name: str) -> str | None:
        for one in (owner, *self.bases.get(owner, ())):
            if kind := self.kinds.get(one, {}).get(name):
                return self.named(kind)
        return None

    def local(self, name: str, body: str, owner: str) -> str | None:
        head = body[:body.index(")") + 1]
        if given := re.search(rf"[(,]\s*([\w.<>?]+) {name}\s*[,)=]", head):
            return self.named(given.group(1))
        if found := re.search(rf"([\w.?!]+) is (?:not )?\{{ \}} {name}\b", body) or re.search(rf"\bvar {name} = ([\w.?!]+);", body):
            return self.kind(found.group(1), body, owner)
        return None

    def calls(self, body: str, owner: str, step: str) -> bool:
        """Whether the method `body` of `owner` calls `step` ("Class.Method") on that class or on one of its objects."""
        called, name = step.rsplit(".", 1)
        called = called.split(".")[-1]
        for call in re.finditer(rf"(?<![\w.])({self.PATH}){name}\(", body[body.index(")"):]):
            kind = self.kind(call.group(1).rstrip("?!.") if call.group(1) else "this", body, owner)
            if kind and self.is_a(kind, called):
                return True
        return False

    def clears(self, body: str, owner: str, name: str) -> bool:
        """Whether the method `body` of `owner` empties `name` itself, takes the solve's part out of it, or gives it a value
        that is not made from it."""
        code = body[body.index(")"):]

        def own(path: str) -> bool:
            return not path or self.kind(path.rstrip("?!."), body, owner) == owner

        for call in re.finditer(rf"(?<![\w.])({self.PATH}){name}[?!]*\.Clear\(\)", code):
            if own(call.group(1)):
                return True
        if re.search(rf"\bArray\.(?:Clear|Fill)\({name}\b", code):
            return True
        # Each item is given anew, or those that a filter names are taken out.
        if re.search(rf"\bfor \(var i = 0; i < {name}\.Count; i\+\+\)\s*\{{\s*{name}\[i\] = ", code) \
                or re.search(rf"(?<![\w.]){name} = {name}\.Where\(", code) \
                or re.search(rf"\bin {name}\.Where\([^;{{]*\{{\s*{name}\.Remove\(", code):
            return True
        for given in re.finditer(rf"(?<![\w.])({self.PATH}){name} = ([^;]*)", code):
            if own(given.group(1)) and not re.search(rf"\b{name}\b", given.group(2)):
                return True
        for given in re.finditer(r"(?<![\w.])\(([^()]*)\) = ([^;]*)", code):
            names = [one.strip() for one in given.group(1).split(",")]
            if name in [one.split(".")[-1] for one in names if own(one.rpartition(".")[0])] and not re.search(rf"\b{name}\b", given.group(2)):
                return True
        return False

    def wrong(self, ledger: dict) -> list[str]:
        """What the entries of `cleared` say that the code does not do, and what is named as kept although a switch clears it."""
        found = []
        roots = {root: method(root, self.codes) for root in ("LifecycleAdapter.Clear", "Shell.Switched")}
        verdicts = {(owner, name): verdict for verdict in ("window", "sample") for owner, names in ledger[verdict].items() for name in names.split()}
        for path, entry in ledger["cleared"].items():
            steps, (holder, names) = path.split(" > "), entry.split(": ")
            owner, body = "", ""
            for i, step in enumerate(steps):
                if not i:
                    called = step == "Shell.Switched" or any(self.calls(code, root.split(".")[0], step) for root, code in roots.items())
                else:
                    called = self.calls(body, owner, step)
                if not called:
                    found.append(f"{path}: {steps[i - 1] if i else 'the switch'} does not call {step}")
                owner, body = step.rsplit(".", 1)[0], method(step, self.codes)
                if not body:
                    found.append(f"{path}: no source has {step}")
                    break
            if not body:
                continue
            if owner != holder:
                found.append(f"{path}: {steps[-1]} is no method of {holder}")
            found += [f"{path}: {steps[-1]} does not clear {holder}.{name}" for name in names.split() if not self.clears(body, owner, name)]
            # A flag that it raises asks for a redraw and forgets nothing.
            quiet = re.sub(r"\b\w+ = true\b", "", body)
            found += [f"{path}: {steps[-1]} clears {owner}.{name}, which is named as {verdict}" for (one, name), verdict in verdicts.items()
                      if one == owner and self.clears(quiet, owner, name)]
        return found
