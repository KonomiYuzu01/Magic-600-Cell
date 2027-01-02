using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;

// P3.9: the question of an undo that would leave the solve (W12.4). One question for every way to it, and no yes but the solver's.
internal static partial class Program
{
    private sealed class P3LeaveHost : ISolveHost
    {
        public string Folder = @"C:\solves\two", Session = "s2"; public string? Earlier = @"C:\solves\one"; public int Undo = 1; public ulong Job; public string? Refuses; public bool Stands;
        public readonly List<string> Rows = new();
        public bool Is(object? library, IntPtr handle) => true;
        private string Status => $$"""{"folder":{{System.Text.Json.JsonSerializer.Serialize(Folder)}},"session":"{{Session}}","revision":{"session":"{{Session}}","epoch":1,"mode":"jumble-off","state":7},"engine_revision":7,"practice":null,"mechanical":{"undo":{{(Undo == 0 ? "null" : $$"""{"order":1,"target":{{Undo}}}""")}},"redo":null},"undo_leaves_to":{{System.Text.Json.JsonSerializer.Serialize(Earlier)}}}""";
        public (bool Taken, string Answer, string Why) Lifecycle(string request)
        {
            if (request == "{}") return (true, Status, "");
            Rows.Add(request); if (Refuses is { } why) return (false, "", why);
            (Folder, Session, Earlier) = (Earlier!, "s1", null); return (true, Status, "");
        }
        public (ulong Job, string? Answer, string? Why) Begin(string request) { if (Job == 0) return (0, null, null); Rows.Add(request); return (Job, null, null); }
        public (bool Stands, ulong Done, ulong Total)? At(ulong job) => (Stands, 1, 2);
        public (string? Answer, string? Why) Take(ulong job, string? givesUp = null) { (Folder, Session, Earlier) = (Earlier!, "s1", null); return (Status, null); }
    }

    private const string P3Leaves = "KN5:input.confirmation_required: this undo leaves this solve and goes back to the earlier one, `one`";

    public static void P3AnUndoOverTheStartAsksOnce()
    {
        var host = new P3LeaveHost(); var life = new SessionLifecycle(host, "menu"); life.Begins(false, null); Equal(life.Follow(), null); Equal(life.Open.Session, "s2");
        // Of a key, which names no row: the host's newest step is the one that is asked about.
        SolveCall call = life.Leaves(P3Leaves)!; Equal(call.End, SolveEnd.Asked); SolveQuestion asks = life.Question!; Equal(asks.Title, "Leave this solve?"); Equal(string.Join("|", asks.Answers), "Leave this solve|Cancel");
        Equal(asks.Lines[0], "this undo leaves this solve and goes back to the earlier one, `one`"); Equal(asks.Row, "session.undo"); Equal(host.Rows.Count, 0);
        // Nothing but a press on the question is a yes.
        Equal(life.Run("session.undo", "confirm", null).End, SolveEnd.Refused); Equal(life.Run("session.undo", "confirm", new UserEvent("key", "Ctrl+Z")).End, SolveEnd.Refused); Equal(host.Rows.Count, 0);
        Equal(life.Run("session.undo", "confirm", UserEvent.Click("session question")).End, SolveEnd.Switched); Equal(host.Rows.Single(), """{"row":"session.undo","args":{"hint":{"order":1,"target":1},"confirm":true}}"""); Equal(life.Open.Session, "s1"); Equal(life.Question, null);
        // There is nothing to ask where the host knows no way back, or a turn came meanwhile; its refusal is said then.
        Equal(life.Leaves(P3Leaves), null); host.Earlier = @"C:\solves\zero"; host.Undo = 0; Equal(life.Leaves(P3Leaves), null); host.Undo = 1;
        Equal(life.Leaves("KN5:stale.undo_superseded: the practice starts here"), null); Equal(life.Leaves(P3Leaves, "filter.save", "{}"), null);
        // A second refusal is shown and not asked again.
        Equal(life.Leaves(P3Leaves, "session.undo", "{}")!.End, SolveEnd.Asked); host.Refuses = "KN5:input.confirmation_required: the step is another one"; call = life.Run("session.undo", "confirm", UserEvent.Click("session question")); Equal(call.End, SolveEnd.Refused); Equal(call.Words, "the step is another one"); Equal(life.Question, null);
    }

    public static void P3AGoToTheStartAsksTheSameAndWaitsBeside()
    {
        var host = new P3LeaveHost { Job = 4 }; var life = new SessionLifecycle(host, "menu"); life.Begins(false, null); life.Follow(); Loss lost = new("A running job: scan", Of: "session 3"); life.Drops = () => [lost];
        Equal(life.Leaves(P3Leaves, "session.rollback", """{"hint":{"order":9,"target":0}}""")!.End, SolveEnd.Asked); Check(life.Question!.Lines.Contains(lost.Words) && life.Question.Loses && life.Question.Begins == "Cancel", "what would be lost is not named: " + string.Join("|", life.Question.Lines));
        // The earlier solve is read beside the frame, and the open one is there until it stands.
        Equal(life.Run("session.rollback", "confirm", UserEvent.Click("session question")).End, SolveEnd.Opens); Equal(host.Rows.Single(), """{"row":"session.rollback","args":{"hint":{"order":9,"target":0},"confirm":true}}"""); Equal(life.Open.Session, "s2");
        for (int i = 0; i < 200; i++) Equal(life.Step(), null); host.Stands = true; SolveCall? end = null; for (int i = 0; i < 200 && end == null; i++) end = life.Step(); Equal(end?.End, SolveEnd.Switched); Equal(life.Open.Session, "s1");
    }
}
