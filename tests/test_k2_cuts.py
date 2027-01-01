"""Long unit. Never replay input, lose or double a decision, forget a stop, renew
a wait on noise, charge a rest, resume changed files or expose private text.

Phase           hang again gone  exit 0/4/other   silent repeat dead cancel quota  SIG x2  kill/reboot write
Opening          W    H     G       C/C/C           T     T     P     -     P       R   R      V       X
Waiting          W    H     G       C/C/C           T     T     P     D     P       R   R      B       X
Reply on disk    W    H     G       C/C/C           T     T     P     D     P       R   R      D       X
Deciding         W    H     G       C/C/C           T     T     P     D     P       R   R      D       X
Input begun      W    H     G       E/U/C           T     T     P     D     P       R   R      I       X
Looking          W    H     G       E/U/C           T     T     P     D     P       R   R      I       X
Rest requested   W    H     G       E/U/C           T     T     P     D     P       R   R      B       X
Sealing          W    H     G       K/K+/C          K     K     K     -     K       K   K      K       X
Going on         W    H     G       C/C/C           T     T     P     -     P       R   R      V       X

Events apply when observed. W waits within one deadline, H stops on timeout,
G waits for exit or stops. C crash. Only after input and before a look, E
reopens if authorised or stops as solver close, U stops for unsaved text.
T bounds protocol waits by progress and thinking by time left. P pauses,
never paying. D counts a whole reply once, drops withdrawn calls. R rests
between decisions. B begins again with the counts, I also names uncertain
input without resending it, V verifies seals before opening. K keeps the
end (+ unsaved annotation), resumes only a pause. X stops for damaged
evidence. Every restart checks the chain. Only a death on active time
costs a minute. A torn line is not a row. A final result is final.
"""
import io
import json
import ntpath
import queue
import shutil
import threading
import unittest
from pathlib import PureWindowsPath
from unittest import mock

import test_k2_driver as fake
from test_k2_driver import Died, Stop, driver, fakes, play, record, serve, spend, surroundings, window


class Walk(fake.Case):
    """The fake client owns a fixed script, independent of the driver's counts.
    Its requests and its replies are separate steps. Across a cut it requests
    only work for which there is no input row, even if the journal is empty.
    No real client, prompt change or replay of an uncertain press is involved.
    """

    def run_script(self, cuts=()):
        self.doCleanups()
        self.setUp()
        cuts = iter(cuts)
        target = next(cuts, None)
        writes, sent = [], []
        turns = [[], [fake.act(fake.press("U"))], [], []]
        replace = spend.replaced

        def client():
            unit.begin()
            box = queue.Queue()
            talk = serve.Talk(unit.tools, box, queue.Queue(), queue.Queue(), unit.note, self.clock)
            talk.proven = True
            # The client has already sent these complete replies. Its one
            # outstanding request can still be made after a new picture.
            given = len(replies)
            if given == 2 and not inputs:
                # Dispatch the scripted client's unbegun call only. The
                # driver never reconstructs input on behalf of a solver.
                block = talk.own(replies[-1])["content"][-1]
                self.assertIn(block["id"], unit.ids)
                unit.call(block["name"], block["input"])
            for n, turn in enumerate(turns[given:], given + 1):
                for event in fakes.stream(fakes.reply(turn, n, serve.PREFIX), serve.MODEL):
                    box.put(("report", {"type": "stream_event", "event": event}))
                box.put(fake.Subscription.asks(n, call="toolu_2_0") if turn else fake.Subscription.OVER)
            box.put(("gone", "past the last turn"))
            talk.until(unit)

        def put(kind, **fields):
            writes.append(kind)
            return append(kind, **fields)

        def mark(path, value):
            nonlocal target
            if not log.size or "next" in value:  # catching up with the previous file's last whole row, or the row is only announced and not there yet
                return replace(path, value)
            if not target or len(writes) != target[0]:
                return replace(path, value)
            mode, target = target[1], next(cuts, None)
            if mode == "half":
                line = log.path.read_bytes().splitlines(keepends=True)[-1]
                with log.path.open("r+b") as file:
                    file.truncate(log.size - len(line) // 2)
            elif mode == "whole":
                replace(path, value)
            self.die()  # "unmarked" leaves a whole row just before its mark

        rows = []
        for _ in range(7):
            if rows and rows[-1]["kind"] == "result" and rows[-1]["class"] != "paused":
                self.assertRaisesRegex(Stop, "the unit has ended", self.unit, long=True, channel="subscription")
                break
            unit = self.unit(long=True, channel="subscription", rest=lambda: bool(self.program.done))
            log, append = unit.evidence, unit.evidence.put
            log.put = put
            rows = self.rows()  # now that this driver has made the last row whole, or taken it away
            attempt = [row["kind"] for row in rows]
            if "began" in attempt:
                attempt = attempt[len(attempt) - 1 - attempt[::-1].index("began"):]
            charged = (rows[-1]["active"] if rows else 0) + (60 if "told" in attempt and "end" not in attempt else 0)
            replies = [row["reply"] for row in rows if row["kind"] == "reply"]
            inputs = [row for row in rows if row["kind"] == "input"]
            self.assertEqual(unit.used, {"decisions": len(replies), "actions": len(inputs)})
            self.assertEqual(unit.quiet, (0, 1, 0, 1, 2)[unit.used["decisions"]])
            self.assertEqual(unit.seconds(), charged)
            try:
                with mock.patch.object(spend, "replaced", mark):
                    unit.played(client)
            except Died:
                self.clock.sleep(100000)
            sent += self.program.done
            rows = self.rows()
        self.assertIsNone(target)
        result = rows[-1]
        self.assertEqual(result["class"], "solver")
        self.assertEqual(len([row for row in rows if row["kind"] == "result" and row["class"] != "paused"]), 1)
        mark = json.loads(log.mark.read_bytes())
        self.assertEqual(mark["rows"], len(rows))
        record.read(log.folder, mark["head"])
        replies = [row["reply"] for row in rows if row["kind"] == "reply"]
        self.assertEqual(replies, [fakes.reply(turn, n, serve.PREFIX) for n, turn in enumerate(turns, 1)])
        self.assertEqual(driver.Before(rows).used, result["used"])
        decisions = [row for row in rows if row["kind"] == "decision"]
        self.assertEqual(len(decisions), len({row["reply"] for row in decisions}))
        for row in decisions:
            self.assertEqual(row["what"], "call" if row["reply"] == "msg_2" else "silent")
        self.assertEqual(len(sent), len(self.program.turns()))
        self.assertLessEqual(len(sent), 1)
        if not sent:
            self.assertIn(self.rows("input")[0]["n"], [row["unknown"] for row in self.rows("began")])
        return writes, (result["reason"], result["used"], [row["action"] for row in rows if row["kind"] == "input"])

    def test_each_row_and_two_kills(self):
        trace, expected = self.run_script()
        self.assertEqual(expected, ("two replies without a call", {"decisions": 4, "actions": 1}, [fake.press("U")]))
        for first, kind in enumerate(trace, 1):
            for mode in ("whole", "half"):
                with self.subTest(first=first, kind=kind, mode=mode):
                    path, answer = self.run_script([(first, mode)])
                    self.assertEqual(answer, expected)
                    # Sample one second cut per prefix in the actual resumed
                    # trace. Alternate whole and torn, offset by a fixed stride.
                    if len(path) > first:
                        second = first + 1 + (first * 7) % (len(path) - first)
                        other = ("whole", "half")[first % 2]
                        with self.subTest(second=second, other=other):
                            self.assertEqual(self.run_script([(first, mode), (second, other)])[1], expected)

    def test_two_kills_before_the_mark(self):
        self.run_script([(4, "unmarked"), (5, "unmarked")])

    def test_legacy_end_keeps_its_ruling(self):
        # Rows from the first run have no resume_end field.
        unit = self.unit(long=True)
        unit.note("began", pins=unit.pins, unknown=None)
        unit.ends = [Stop("finish", "done")]
        unit.note("end", **unit.became())
        result = self.unit(long=True).played(None)
        self.assertEqual((result["reason"], result["also"]), ("driver died", [["finish", "done"]]))

    def test_same_first_opening_fault_live_and_after_a_cut(self):
        for cut in (False, True):
            with self.subTest(cut=cut):
                self.setUp()
                unit = self.unit(long=True, ready={"build": "another", "sample": True})
                if cut:
                    append = unit.evidence.put
                    unit.evidence.put = lambda kind, **fields: (append(kind, **fields), kind == "opened" and self.die())[0]
                    self.assertRaises(Died, self.play, unit)
                    unit = self.unit(long=True)
                result = self.play(unit)
                self.assertEqual((result["reason"], [reason for reason, _ in result["also"]]), ("sample data", ["wrong identity"]))

    def test_kill_while_recording_failed_input(self):
        for failure in (Stop("channel failure"), driver.Exited(3)):  # neither is an end of a long unit
            with self.subTest(failure=failure):
                self.setUp()
                unit = self.unit(long=True, faults={"do 1": failure})
                append = unit.evidence.put

                def put(kind, **fields):
                    head = append(kind, **fields)
                    if kind == "became":
                        self.die()
                    return head
                unit.evidence.put = put
                self.assertRaises(Died, self.play, unit, fake.act(fake.press("U")))
                pressed = [call for call in self.program.calls if call == "do"]
                result = self.play(self.unit(long=True), fake.finish())
                self.ends(result, "finish", "finished")
                self.assertEqual((result["used"]["actions"], len(pressed), self.program.calls.count("do")), (1, 1, 0))  # counted once, and never repeated

    def test_reused_message_id_in_a_new_conversation_is_a_new_reply(self):
        for step in range(2):
            unit = self.unit(long=True)
            reply = fakes.reply([] if step else "cut", 1)

            def turn():
                unit.begin()
                unit.note("reply", reply=reply)
                if not step:
                    unit.decide(reply)
                self.die()
            self.assertRaises(Died, unit.played, turn)
        unit = self.unit(long=True)
        self.assertEqual((unit.used["decisions"], unit.quiet), (2, 1))
        self.ends(self.play(unit, []), "two replies without a call")

    def test_two_signals_after_the_reply(self):
        handlers = {}

        def run(path, rest, **way):
            unit = self.unit(long=True, rest=rest)

            def turn():
                unit.begin()
                reply = fakes.reply([], 1)
                unit.note("reply", reply=reply)
                for _ in range(2):
                    handlers[play.signal.SIGINT]()
                unit.tell(unit.decide(reply))
            return unit.played(turn)
        with mock.patch.object(play.signal, "signal", handlers.__setitem__), mock.patch.object(play, "play", run), \
                mock.patch.object(play.check, "load", return_value={"long": True}), mock.patch("sys.stdout", io.StringIO()):
            self.assertEqual(play.main(["unit.json"]), 0)
        self.assertEqual([row["what"] for row in self.rows("decision")], ["silent"])
        self.assertEqual(self.rows("result")[0]["used"]["decisions"], 1)
        self.ends(self.play(self.unit(long=True), []), "two replies without a call")


class Waits(fake.Case):
    drawn = staticmethod(fake.Windows.drawn)
    opened = fake.Windows.opened

    def setUp(self):
        super().setUp()
        self.api, self.ready = fakes.Windows(), self.folder / "ready.json"
        self.ready.write_text(json.dumps(fakes.READY))
        (self.folder / "previews").write_bytes(b"")
        self.api.pixels = [self.drawn(1)]
        self.window = window.Window(lambda: ([], {}, self.folder, self.ready), self.api, self.clock)
        self.opened()

    def test_repeated_hangs_share_one_bound(self):
        # Each poll finds the window alive again just long enough to draw.
        pattern = iter([False, True, True] * 100)
        self.api.answers = lambda *_: next(pattern, True)
        with mock.patch.object(window, "OPEN", 2), self.assertRaisesRegex(Stop, "no answer"):
            self.window.see()
        self.assertLess(self.clock.now, 2 + window.REST + 1)

    def test_gone_during_the_wait(self):
        def gone(*_):
            if self.clock.now > 1:
                self.api.found.clear()
            return False
        self.api.answers = gone
        self.assertRaisesRegex(Stop, "still runs", self.window.see)
        self.assertLess(self.clock.now, window.CLOSE + 2)

    def test_draw_itself_blocks(self):
        release = threading.Event()
        self.api.draw = lambda *_: (release.wait(2), self.drawn(2))[1]
        try:
            with mock.patch.object(window, "OPEN", 0.1), mock.patch.object(window, "REST", 0.1):
                with self.assertRaisesRegex(Stop, "no answer"):
                    self.window.see()
        finally:
            release.set()


class Client(fake.Case):
    quota = staticmethod(fake.Subscription.quota)
    talk = fake.Subscription.talk
    carried = fake.Subscription.carried
    asks = staticmethod(fake.Subscription.asks)
    says = staticmethod(fake.Subscription.says)

    def test_overage_never_enables_a_call(self):
        for status, fields in (("allowed", {"isUsingOverage": True}), ("allowed", {"rateLimitType": "overage"}),
                               ("allowed", {"overageStatus": "allowed", "isUsingOverage": True}), ("rejected", {"overageStatus": "allowed"})):
            with self.subTest(status, fields=fields):
                result = self.carried(self.quota(status, **fields), self.says(fake.used(1)), self.asks(1), long=True)
                self.ends(result, "no reply", "paused")
                self.assertIn("overage", result["note"])
                self.assertEqual(result["used"], {"decisions": 0, "actions": 0})
                self.ends(self.play(self.unit(long=True), fake.finish()), "finish")

    def test_an_ordinary_notice_stops_nothing(self):
        # What the client of run 1 said each time: the plan has room, and paid extra use is off. A used-up plan says when it is back.
        for long in (False, True):
            with self.subTest(long=long):
                self.setUp()
                result = self.carried(self.quota("allowed"), self.says(fake.used(1)), self.asks(1), self.quota("allowed_warning"),
                                      self.says(fake.used(2)), self.asks(2), long=long)
                self.assertEqual(result["used"], {"decisions": 2, "actions": 2})
                self.assertNotIn("overage", result["note"])
        self.setUp()
        result = self.carried(self.quota("rejected"), long=True)
        self.ends(result, "no reply", "paused")
        self.assertIn("the quota five_hour is used up until 2026-12-29", result["note"])

    def test_a_signal_before_the_call_arrives_lets_the_call_happen(self):
        # The reply is whole and its decision is counted; the client asks for its call later than one look into the empty box.
        for name, given, kinds in (("actions", None, ["input", "became"]), ("finish", {"statement": "done"}, [])):
            with self.subTest(name):
                self.setUp()
                unit = self.unit(long=True, rest=lambda: bool(self.rows("reply")))
                talk = self.talk(unit)
                turn = fake.used(1) if given is None else fake.used(1, name, given)
                events = iter([*self.says(turn), None, None, None, self.asks(1, name if given else "act", given)])

                def get(timeout):
                    self.clock.sleep(timeout)
                    if (event := next(events, None)) is None:
                        raise queue.Empty
                    return event
                with mock.patch.object(self.box, "get", get):
                    result = unit.played(lambda: (unit.begin(), talk.until(unit)))
                self.assertEqual(result["used"]["decisions"], 1)
                self.assertEqual([row["kind"] for row in self.rows() if row["kind"] in ("input", "became")], kinds)
                self.assertEqual(result["reason"], "paused" if given is None else "finish")

    def test_a_client_that_stands_still_in_a_reply_is_not_waited_for_until_the_minutes_end(self):
        begun = self.says(fake.used(1), whole=False)
        for name, words, reason in (("silent", 0, "no reply"), ("thinking", 200, "finish")):
            with self.subTest(name):
                self.setUp()
                unit = self.unit(long=True)
                unit.task["limits"]["minutes"] = 24 * 60
                talk = self.talk(unit)
                talk.proven = talk.turning = True
                start = begun[:2]
                noise = [("report", {"type": "system", "subtype": "thinking_tokens"})] * words
                rest = [*self.says(fake.used(2, "finish", {"statement": "done"})), self.asks(2, "finish", {"statement": "done"})] if words else []
                events = iter([*start, *noise, *rest])

                def get(timeout):
                    if (event := next(events, None)) is None:
                        self.clock.sleep(timeout)
                        raise queue.Empty
                    self.clock.sleep(30)
                    return event
                with mock.patch.object(self.box, "get", get):
                    result = unit.played(lambda: (unit.begin(), talk.until(unit)))
                self.assertEqual(result["reason"], reason, result)
                if not words:
                    self.assertEqual(result["class"], "paused")
                    self.assertIn("stands still", result["note"])
                    self.assertLess(self.clock.now, serve.STILL + 120)

    def test_words_without_progress(self):
        for first, noise, bound, reason in (
                (self.quota("rejected"), self.quota("rejected"), serve.GRACE, "no reply"),
                (self.quota("rejected"), ("report", {"type": "system", "subtype": "waiting"}), serve.GRACE, "no reply"),
                (self.quota("allowed"), ("report", {"type": "system", "subtype": "api_retry"}), serve.PATIENCE, "no reply"),
                (self.asks(1), ("asked", {"jsonrpc": "2.0", "id": 2, "method": "ping"}), serve.PATIENCE, "channel failure")):
            with self.subTest(first=first):
                self.setUp()
                unit = self.unit(long=True)
                talk = self.talk(unit)
                events = iter([first] + [noise] * 18)

                def get(timeout):
                    self.clock.sleep(bound / 8)
                    return next(events, ("gone", "too late"))
                with mock.patch.object(self.box, "get", get):
                    result = unit.played(lambda: (unit.begin(), talk.until(unit)))
                self.assertEqual(result["reason"], reason)
                self.assertLess(self.clock.now, 2 + bound * 1.5)
                if bound == serve.GRACE:
                    self.assertIn("five_hour", result["note"])

    def test_pause_during_client_silence(self):
        unit = self.unit(long=True, rest=lambda: self.clock.now >= 3)
        talk = self.talk(unit)

        def tick(timeout):
            self.clock.sleep(timeout)
            raise queue.Empty
        with mock.patch.object(self.box, "get", tick):
            result = unit.played(lambda: (unit.begin(), talk.until(unit)))
        self.ends(result, "paused")
        self.assertLess(self.clock.now, 5)

    def test_client_withdraws_pending_request(self):
        cancel = "asked", {"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 1}}
        result = self.carried(self.asks(1), cancel, self.says(fake.used(1)), self.says(fake.used(2)), self.asks(2))
        self.assertEqual((result["used"], set(self.said)), ({"decisions": 2, "actions": 1}, {2}))

    def test_no_foreign_text_in_a_failure(self):
        secret = "C:\\private\\" + fake.FAKE
        for error in (OSError(5, secret, secret), ValueError(secret), KeyError(secret)):
            self.assertNotIn(secret, driver.fault(error))
        for stop in driver.unready(fakes.READY | {"session": secret}, fake.start()["ready"]) + driver.unlike({"card": secret}, {"card": "ours"}):
            with self.subTest(kind=stop.reason):
                self.assertNotIn(fake.FAKE, driver.fault(stop))
        for report in ({"type": "system", "subtype": "init", "apiKeySource": secret},
                       {"type": "result", "subtype": secret, "api_error_status": secret},
                       {"type": "stream_event", "event": {"type": "message_start", "message": {"model": secret}}}):
            with self.subTest(report=report["type"]):
                self.assertNotIn(fake.FAKE, self.carried(("report", report))["note"])

    def test_lone_surrogate_survives_the_log_and_a_rest(self):
        text = "note\ud800"
        result = self.carried(self.says(fake.used(1, "note", {"text": text})), self.asks(1, "note"), long=True)
        self.ends(result, "no reply", "paused")
        self.assertEqual(self.rows("note")[0]["text"], text)
        unit = self.unit(long=True)
        self.assertEqual(unit.back, text)
        self.assertEqual(surroundings.Search([], self.world, {"note": unit.back}).first, [])


class Files(fake.Case):
    def test_unc_and_already_extended(self):
        with mock.patch.object(surroundings, "os", name="nt") as system, mock.patch.object(surroundings, "Path", PureWindowsPath):
            system.name, system.path = "nt", ntpath
            for raw, full in ((r"\\server\share\file", r"\\?\UNC\server\share\file"), (r"C:\file", r"\\?\C:\file")):
                path = surroundings.far(PureWindowsPath(raw))
                self.assertEqual(str(path), full)
                self.assertEqual(surroundings.far(path), path)

    def test_long_files_in_the_seal(self):
        self.addCleanup(shutil.rmtree, surroundings.far(self.folder), True)
        log = self.unit().evidence
        relative = "/".join(["long" * 12] * 6 + ["shader"])
        path = surroundings.far(self.world) / relative
        path.parent.mkdir(parents=True)
        path.write_bytes(b"code")
        self.assertEqual(log.files()[relative], [4, record.sha(b"code")])

    def test_start_identity(self):
        path = fake.Play.file(self, long=True)
        state = self.folder / "made" / "EJ4.json"
        self.assertEqual(play.read(path)[2]["task"], "EJ4")
        fields = json.loads(state.read_bytes())
        for other in ("EJ", "EJ4-h1", None):
            state.write_text(json.dumps(fields | {"task": other}))
            self.assertRaisesRegex(Stop, "fixture", play.read, path)


if __name__ == "__main__":
    unittest.main()
