"""Use the driver's pipe, chains and choices, substituting only fake input and pictures."""
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[5]
sys.path.insert(0, str(ROOT / "renderer/shell/k2_reference"))
from private_record import CHOICES, STREAM, Chain, DONE, Record, sha, solve


class FixtureRecord(Record):
    def new(self):
        # Use the test's fresh temporary directory. A Windows sandbox cannot reopen a mode 0700 subdirectory.
        self.paths = self.files(self.root)
        self.starts = {name: found["frames"] for name, found in self.journals().items()}
        self.stream, self.choices = Chain(self.paths["stream"]), Chain(self.paths["choices"])
        self.stream.add(self.head(STREAM))
        self.choices.add(self.head(CHOICES))
        self.write()


def build():
    result = subprocess.run([os.environ["CARGO"], "test", "--offline", "--locked", "-j1", "-p", "c600-shell-host",
                             "--test", "evidence", "--no-run", "--message-format=json"],
                            cwd=ROOT / "renderer/bridge", stdout=subprocess.PIPE)
    for line in result.stdout.splitlines():
        item = json.loads(line)
        if item["reason"] == "compiler-message":
            print(item["message"]["rendered"], file=sys.stderr)
        if item.get("executable") and item["target"]["name"] == "evidence":
            host = item["executable"]
        if item.get("executable") and item["target"]["name"] == "c600-k2-fixtures":
            maker = item["executable"]
    result.check_returncode()
    print(json.dumps([host, maker]))


def play(folder, twin, host, maker):
    world = folder / "world"
    task = twin.split("_")[0] if twin.startswith("M") else "M1"
    base = "M1" if task == "M2" else task
    tasks = ["--task", base] + (["--task", "M4"] if twin == "second" else [])
    made = subprocess.run([maker, "--assets", ROOT / "assets", "--menu", ROOT / "research/jumbling/fixtures/wj-I_a.json",
                          "--out", world, *tasks], check=True, stdout=subprocess.PIPE)
    operands = json.loads(made.stdout.splitlines()[0])["operands"] if task == "M3" else {}
    journal = world / base / "session/journal"
    if task == "M2":
        env = os.environ | dict(M600_SCENE="m2-start", M600_SCENE_ROOT=str(world))
        subprocess.run([host, "--exact", "scene", "--nocapture"], env=env, check=True, stdout=subprocess.PIPE)
    data = journal.read_bytes()
    genesis = json.loads(data[8:8 + int.from_bytes(data[:4], "little")])
    record = FixtureRecord(folder, "joint", folder, dict(unit=task, build=sha(b"build"), fixture=sha(data)),
                    dict(identity=genesis["identity"], jumble=json.loads(sys.argv[5]), kernel=sys.argv[3]), world)
    record.begin([])
    assert not record.lost, record.lost
    pictures, n, pending, presses = [], 0, False, 0

    def tell(kind, **fields):
        nonlocal n
        n += 1
        record.saw(kind, n, fields)

    phases = ["save", "use"] if task == "M4" else ["play"]
    if task == "M2":
        phases = ["undo", "redo"] if twin != "M2_again" else ["undo", "look", "redo"]
    if twin in ("M4_unbroken", "M4_reopen"):
        phases = ["save"]
    for launch, phase in enumerate(phases, 1):
        line, before = record.launched(), pictures[-1][0] if pictures else 0
        env = os.environ | line.environment | dict(M600_SCENE="m1", M600_SCENE_ROOT=str(world), J4_CASE=twin,
                                                    J5_PHASE=phase, J5_OPERANDS=json.dumps(operands))
        with subprocess.Popen([host, "--exact", "scene", "--nocapture", "--test-threads=1"], env=env, **line.given,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as window:
            line.close()
            for message in window.stdout:
                if not message.startswith(">> "):
                    continue
                if message.strip() == ">> press":
                    tell("decision", what="act")
                    tell("input")
                    presses += 1
                    pending = True
                else:
                    if pending:
                        outcome = "interrupted" if twin == "unknown" and len(pictures) == 7 else DONE
                        tell("became", events=[1], outcome=outcome)
                        pending = False
                    frame = (pictures[-1][0] if pictures else 0) + (message.strip() != ">> held")
                    # The picture's number, the journal's length, and which frame of which launch it is.
                    pictures.append([frame, solve(journal.read_bytes())["frames"], launch, frame - before])
                    image = sha(str(frame).encode())
                    tell("seen", frame=image, previews=0)
                    tell("told", frame=image, seen=n)
                window.stdin.write("\n")
                window.stdin.flush()
            code = window.wait(timeout=30)
        record.exit(code)
        assert not code and not record.lost, (code, record.lost)
    assert record.close(dict(decisions=presses, actions=presses))["state"] == "kept"
    print(json.dumps([solve(data)["last"] if task in ("M3", "M8") else genesis["start"], pictures, operands]))


if __name__ == "__main__":
    if len(sys.argv) == 1:
        build()
    else:
        play(Path(sys.argv[1]), sys.argv[2], *json.loads(sys.argv[4]))
