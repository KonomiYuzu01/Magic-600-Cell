using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using Magic600.Chrome;
using Magic600.Shell;

// K2 wiring package P3, the test that decides (work/k2-review/contract-6.md): a small model of the window, the queue of posted
// input and the host's rules, walked over every sequence of up to six steps. It must show four things. No text is lost
// without the solver's word. No text reaches another document or solve. Nothing is confirmed that the host has not said.
// Leaving is always possible. States that are alike in every field are walked once, so the sequences are all covered.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P3ModelTests() => new (string, Action)[]
    {
        ("K2P3ModelHoldsForEverySequenceOfSix", K2P3ModelHoldsForEverySequenceOfSix),
        ("K2P3ModelFindsEachBrokenRule", K2P3ModelFindsEachBrokenRule),
        ("K2P3TheWindowHoldsForEverySequence", K2P3TheWindowHoldsForEverySequence),
    };

    // One step. Type, Back (one step in the field's own history), Other (the other document of the tabs), Close, Discard, Open (the
    // file of a closed document), SaveAs, Switch, Leave, Confirm (yes to the question that stands: about leaving, or about a file that
    // is there), Copy and Take (the session's text) are the solver's. Undo, Reopen and Foreign are posted
    // and wait for the next call that drains: an undo over the solve's opening, a close and reopening of the first document,
    // and an edit of it by another part of the window. Crash: the next answer does not read, though the host did what was
    // asked, and after two of them no answer reads any more. Refuse: the host refuses the next edit, row or exit.
    private enum K2P3Act { Type, Back, Other, Undo, Reopen, Foreign, Step, Close, Discard, Open, SaveAs, Switch, Crash, Refuse, Leave, Confirm, Copy, Take }

    // A world with the ledger of what was written in it and what the host did.
    private abstract class K2P3World
    {
        // The texts that somebody wrote and nobody replaced, saw go or gave up, and the clipboard.
        private readonly SortedSet<string> alive = new(StringComparer.Ordinal), clipboard = new(StringComparer.Ordinal);
        private int written;
        public string? Broken { get; private set; }
        public abstract bool Quit { get; }
        public abstract bool Asked { get; }
        public abstract void Do(K2P3Act act);
        protected abstract string Host { get; }
        protected abstract string Window { get; }
        // Where a text is: in a document, a file, what the last exit kept, or the window's one refused text.
        protected abstract IEnumerable<string> Documents { get; }
        protected abstract IEnumerable<string> Files { get; }
        protected abstract IEnumerable<string> Kept { get; }
        protected abstract string? Refused { get; }
        // What the window said that it did, and what the host did, in the same words.
        protected abstract IEnumerable<string> Told { get; }
        protected abstract IEnumerable<string> Done { get; }

        protected string Writes(string by, string? over) { string text = by + ++written; if (over != null) alive.Remove(over); alive.Add(text); return text; }
        protected void Again(string text) => alive.Add(text);
        protected void GivesUp(params string?[] texts) { foreach (string? text in texts) if (text != null) alive.Remove(text); }
        protected void GivesUpAll() => alive.Clear();
        protected void Copies(string text) => clipboard.Add(text);
        protected void Breaks(string why) => Broken ??= why;
        // Everything that a later step can meet, by its digest: a walk has very many states.
        public Guid State => new(SHA256.HashData(Encoding.UTF8.GetBytes($"{Host}|{Window}|{string.Join(',', alive)}|{string.Join(',', clipboard)}|{written}")).AsSpan(0, 16));
        public void Look()
        {
            var safe = Files.Concat(clipboard).Concat(Quit ? Kept : Documents.Append(Refused ?? "")).ToHashSet();
            if (alive.FirstOrDefault(text => !safe.Contains(text)) is { } lost) Breaks($"the text {lost} is lost without the solver's word");
            var done = Done.ToHashSet();
            if (Told.FirstOrDefault(word => !done.Contains(word)) is { } word) Breaks($"the window says `{word}`, which the host has not said");
        }
    }

    private static readonly K2P3Act[] K2P3Acts = Enum.GetValues<K2P3Act>();

    // Walks every sequence of up to `depth` steps. The answer is how many states there are and the shortest sequence that breaks a rule.
    private static (int States, long Walks, string? Broken) K2P3Walk(Func<K2P3World> make, int depth, bool merge = true)
    {
        static K2P3World At(Func<K2P3World> make, K2P3Act[] path) { K2P3World world = make(); foreach (K2P3Act act in path) { world.Do(act); world.Look(); } return world; }
        // From everywhere the solver gets out: they leave, and decide where they are asked.
        static string? Leaves(K2P3World world)
        {
            for (int press = 0; press < 5 && !world.Quit; press++) { world.Do(world.Asked ? K2P3Act.Confirm : K2P3Act.Leave); world.Look(); }
            return world.Broken ?? (world.Quit ? null : "the solver cannot leave");
        }
        var seen = new HashSet<Guid> { make().State }; var front = new List<K2P3Act[]> { Array.Empty<K2P3Act>() }; long walks = 0;
        for (int step = 0; step <= depth; step++)
        {
            string? broken = front.AsParallel().AsOrdered().Select(path => Leaves(At(make, path)) is { } why ? $"{why}: {string.Join(", ", path)}" : null).FirstOrDefault(why => why != null);
            if (broken != null) return (seen.Count, walks, broken);
            if (step == depth) break;
            var next = front.AsParallel().AsOrdered().SelectMany(path => K2P3Acts.Select(act => path.Append(act).ToArray())).Select(path => (Path: path, World: At(make, path))).Select(one => (one.Path, one.World.Quit, one.World.Broken, one.World.State)).ToList();
            walks += next.Count;
            if (next.FirstOrDefault(one => one.Broken != null) is { Path: { } wrong } first) return (seen.Count, walks, $"{first.Broken}: {string.Join(", ", wrong)}");
            front = next.Where(one => (seen.Add(one.State) || !merge) && !one.Quit).Select(one => one.Path).ToList();
        }
        return (seen.Count, walks, null);
    }

    // The host's rules, as services.rs, documents.rs and lifecycle.rs have them. A call compares what the window showed after the
    // posted input was answered and under the same admission; an edit does not answer it and is busy meanwhile.
    private sealed class K2P3Rules
    {
        public sealed record Doc(string Id, int Number, int Edit, string Text, string? File, string? Saved) { public bool Dirty => Text != Saved; }
        // Kind: "ok", "stale", "busy", "refused", "there" for a file that nobody said may go, or "unread" for an answer that does not
        // read. Now: what an exit has to say next, the opening and what is unsaved, where it was for another state.
        public sealed record Answer(string Kind, Doc? Of = null, string? Word = null, (int Opening, Doc[] Unsaved)? Now = null);
        public int Opening; public string Solve = "B";
        public readonly List<Doc> Docs = new();
        public readonly SortedDictionary<string, string> Files = new(StringComparer.Ordinal) { ["Ax"] = "ax", ["Ay"] = "ay", ["Bx"] = "bx", ["By"] = "by" };
        public string[] Kept = Array.Empty<string>();
        public readonly HashSet<string> Done = new();
        public readonly Queue<K2P3Act> Posted = new();
        public int Crash, Refuse, Numbers;
        public Func<string, string> Foreign = over => over;
        public K2P3Rules() => Opens("B");
        // Another opening counts its documents from the start, so an id and a number come again.
        private void Opens(string solve) { Opening++; Solve = solve; Docs.Clear(); Numbers = 0; Insert("x", solve + "x"); Insert("y", solve + "y"); }
        private void Insert(string id, string file) { Docs.Add(new Doc(id, ++Numbers, Numbers, Files[file], file, Files[file])); Docs.Sort((one, other) => string.CompareOrdinal(one.Id, other.Id)); }
        public bool Unsaved => Docs.Any(doc => doc.Dirty);
        private void Put(Doc doc) => Docs[Docs.FindIndex(one => one.Id == doc.Id)] = doc;
        public void Drain()
        {
            while (Posted.TryDequeue(out K2P3Act act))
            {
                Doc? first = Docs.Find(doc => doc.Id == "x");
                if (act == K2P3Act.Undo && Solve == "B" && !Unsaved) Opens("A");
                if (act == K2P3Act.Reopen && first is { Dirty: false, File: { } file }) { Docs.Remove(first); Insert("x", file); }
                if (act == K2P3Act.Foreign && first != null) Put(first with { Text = Foreign(first.Text), Edit = ++Numbers });
            }
        }
        // One crash is of the next answer, and two of every answer from then on.
        private bool Crashes() { if (Crash == 0) return false; if (Crash == 1) Crash = 0; return true; }
        private Answer Says(Answer answer) => Crashes() ? new Answer("unread") : answer;
        private bool Refuses() { if (Refuse == 0) return false; Refuse--; return true; }
        private bool Stale(int opening, Doc? shown) => opening != Opening || shown != null && !Docs.Contains(shown);
        public Answer Edit(int opening, Doc shown, string text)
        {
            if (Posted.Count > 0) return new Answer("busy");
            if (Refuses()) return Says(new Answer("refused"));
            if (Stale(opening, shown)) return Says(new Answer("stale"));
            Doc made = shown with { Text = text, Edit = ++Numbers }; Put(made); return Says(new Answer("ok", made));
        }
        public Answer Invoke(int opening, Doc? shown, K2P3Act row, bool replace = false)
        {
            Drain();
            if (Stale(opening, shown)) return Says(new Answer("stale"));
            if (Refuses()) return Says(new Answer("refused"));
            string word; Doc? made = shown;
            switch (row)
            {
                case K2P3Act.Close when shown!.Dirty: return Says(new Answer("refused"));
                case K2P3Act.Close or K2P3Act.Discard: Docs.Remove(shown!); word = $"closed {Opening}.{shown!.Id}.{shown.Number}"; break;
                case K2P3Act.Open:
                    string? shut = new[] { "x", "y" }.FirstOrDefault(id => Docs.All(doc => doc.Id != id)); if (shut == null) return Says(new Answer("refused"));
                    Insert(shut, Solve + shut); made = Docs.Find(doc => doc.Id == shut); word = $"opened {Opening}.{shut}.{made!.Number}"; break;
                case K2P3Act.SaveAs when !replace && shown!.File != Solve + shown.Id + "2" && Files.ContainsKey(Solve + shown.Id + "2"): return Says(new Answer("there"));
                case K2P3Act.SaveAs: Files[Solve + shown!.Id + "2"] = shown.Text; Put(made = shown with { File = Solve + shown.Id + "2", Saved = shown.Text }); word = $"saved {made.File} {shown.Edit}"; break;
                default: if (Unsaved) return Says(new Answer("refused")); Opens(Solve == "A" ? "B" : "A"); word = $"solve {Solve} {Opening}"; break;
            }
            Done.Add(word); return Says(new Answer("ok", made, word));
        }
        // Every unsaved document goes into the log, or the exit fails. They stay unsaved.
        public Answer Exit(int opening, IReadOnlyList<Doc> unsaved)
        {
            Drain();
            if (Stale(opening, null) || !unsaved.Select(doc => (doc.Id, doc.Number, doc.Edit)).SequenceEqual(Docs.Where(doc => doc.Dirty).Select(doc => (doc.Id, doc.Number, doc.Edit)))) return Says(new Answer("stale", Now: (Opening, Docs.Where(doc => doc.Dirty).ToArray())));
            if (Refuses()) return Says(new Answer("refused"));
            Kept = Docs.Where(doc => doc.Dirty).Select(doc => doc.Text).ToArray(); Done.Add("left"); return Says(new Answer("ok", Word: "left"));
        }
        public (int Opening, Doc[] Docs)? Documents() { Drain(); return Crashes() ? null : (Opening, Docs.ToArray()); }
    }

    // A rule that a wrong window leaves out, each of which the walk has to find.
    private enum K2P3Wrong { None, EditsWhatIsThere, DropsARefusedText, BelievesEveryAnswer, DiscardsWhatIsThere, ASecondCloseIsConsent, WaitsForTheAnswer, FollowsOverARefusedText, ActsBesideACopiedText, ReplacesUnasked, AnOldYesIsForTheNextExit }

    // The window as the contract has it. It keeps what it shows, one refused text and one question, about leaving or about a file that
    // is there, and nothing else.
    private sealed class K2P3Model : K2P3World
    {
        private readonly K2P3Rules host = new();
        private readonly K2P3Wrong wrong;
        private readonly HashSet<string> told = new();
        private int opening; private K2P3Rules.Doc[] shown = Array.Empty<K2P3Rules.Doc>(); private string active = "x";
        // Unread: the last reading failed. Behind: receipts came since, whose documents are not read yet.
        private bool unread, behind;
        // The refused text, with the document that the field shows with it. Next: what the solver's yes asks the host for, where the
        // exit before was for another state.
        private (string Text, bool Copied, string Of)? refused;
        // First: nothing was asked of the host yet, and a yes to what no exit keeps does so.
        private (string Now, string?[] Texts, bool Unread, (int Opening, K2P3Rules.Doc[] Unsaved)? Next, bool First)? question;
        private (int Opening, K2P3Rules.Doc Of, string File)? file;
        private bool quit;
        public K2P3Model(K2P3Wrong wrong = K2P3Wrong.None) { this.wrong = wrong; host.Foreign = over => Writes("f", over); Read(); }
        public override bool Quit => quit;
        public override bool Asked => question != null;
        protected override string Host => $"{host.Opening}{host.Solve}{host.Numbers}[{string.Join(' ', host.Docs)}]{string.Join(' ', host.Files)}[{string.Join(' ', host.Kept)}]{string.Join(' ', host.Posted)}{host.Crash}{host.Refuse}";
        protected override string Window => $"{Now}{active}{refused}{question?.Now}{question?.Unread}{question?.First}{question?.Next?.Opening}[{string.Join<K2P3Rules.Doc>(' ', question?.Next?.Unsaved ?? Array.Empty<K2P3Rules.Doc>())}]{file}[{string.Join(' ', question?.Texts ?? Array.Empty<string?>())}]{quit}{string.Join(' ', told.Order(StringComparer.Ordinal))}";
        protected override IEnumerable<string> Documents => host.Docs.Select(doc => doc.Text);
        protected override IEnumerable<string> Files => host.Files.Values;
        protected override IEnumerable<string> Kept => host.Kept;
        protected override string? Refused => refused?.Text;
        protected override IEnumerable<string> Told => told;
        protected override IEnumerable<string> Done => host.Done;

        // What the window shows, and what a decision of the solver is made for.
        private string Now => $"{opening}[{string.Join(' ', (object[])shown)}]{unread}{behind}{(Stopped ? refused!.Value.Text : "")}";
        private K2P3Rules.Doc? Active => shown.FirstOrDefault(doc => doc.Id == active) ?? shown.FirstOrDefault();
        private bool Stopped => refused is { Copied: false };
        private string Of(K2P3Rules.Doc doc) => $"{opening}.{doc.Id}.{doc.Number}";
        // A copied text stays in view until another script comes.
        private void Read()
        {
            if (host.Documents() is not var (at, docs)) { unread = true; return; }
            (opening, shown, unread, behind) = (at, docs, false, false); if (refused is { Copied: true, Of: var of } && Active is { } now && Of(now) != of || wrong == K2P3Wrong.FollowsOverARefusedText) refused = null;
        }
        private bool Ran(K2P3Rules.Answer answer) { if (answer.Kind == "ok" && answer.Word != null) told.Add(answer.Word); return answer.Kind == "ok"; }

        private void Type()
        {
            if (unread || refused != null || Active is not { } doc) return;
            string text = Writes("t", doc.Text), solve = opening == host.Opening ? host.Solve : "gone"; refused = (text, false, Of(doc));
            K2P3Rules.Doc before = doc;
            if (wrong == K2P3Wrong.EditsWhatIsThere) { host.Drain(); before = host.Docs.Find(one => one.Id == doc.Id) ?? doc; }
            var answer = host.Edit(wrong == K2P3Wrong.EditsWhatIsThere ? host.Opening : opening, before, text);
            // The posted input is answered once, and the same edit goes again with what the window showed.
            if (answer.Kind == "busy") { host.Drain(); behind = true; answer = host.Edit(opening, before, text); }
            if (host.Docs.Any(one => one.Text == text) && (host.Solve != solve || host.Docs.All(one => one.Text != text || (one.Id, one.Number) != (doc.Id, doc.Number)))) Breaks($"the text {text} reached another document");
            if (answer.Kind == "ok") { shown = shown.Select(one => one.Id == doc.Id ? answer.Of! : one).ToArray(); refused = null; }
            else if (wrong == K2P3Wrong.DropsARefusedText || wrong == K2P3Wrong.BelievesEveryAnswer && answer.Kind == "unread") refused = null;
        }

        private void Row(K2P3Act row)
        {
            bool on = row is K2P3Act.Close or K2P3Act.Discard or K2P3Act.SaveAs; K2P3Rules.Doc? doc = Active;
            if (Stopped || on && (doc == null || refused != null && wrong != K2P3Wrong.ActsBesideACopiedText)) return;
            if (on && refused != null) Breaks($"{row} is of {doc!.Text}, and the field shows {refused.Value.Text}");
            if (row == K2P3Act.Discard)
            {
                GivesUp(doc!.Text);
                if (wrong == K2P3Wrong.DiscardsWhatIsThere) { host.Drain(); doc = host.Docs.Find(one => one.Id == doc.Id) ?? doc; }
            }
            var answer = host.Invoke(wrong == K2P3Wrong.DiscardsWhatIsThere ? host.Opening : opening, on ? doc : null, row, wrong == K2P3Wrong.ReplacesUnasked);
            if (answer.Kind == "there") file = (opening, doc!, $"{host.Solve}{doc!.Id}2");
            if (!Ran(answer) && wrong == K2P3Wrong.BelievesEveryAnswer && answer.Kind == "unread") told.Add($"{row} {doc?.Id}");
            // A discard that did not happen gave up nothing. Nobody has to take the word again: the text is still there.
            Read();
        }

        // The solver's yes for a file that is there: the same row again, for the document and the opening that they were asked about.
        private void Replace((int Opening, K2P3Rules.Doc Of, string File) asked)
        {
            file = null; if (Stopped) return;
            string had = host.Files[asked.File]; Ran(host.Invoke(asked.Opening, asked.Of, K2P3Act.SaveAs, true)); if (host.Files[asked.File] != had) GivesUp(had);
            Read();
        }

        // The one way out. Next and gone: the yes to a question whose exit was for another state, and the refused text that it named.
        private void Leave((int Opening, K2P3Rules.Doc[] Unsaved)? next = null, string? gone = null)
        {
            (question, file) = (null, null); string? own = Stopped ? refused!.Value.Text : null;
            if (own != null && own != gone) { question = (Now, new[] { own }, false, null, true); return; }
            var (at, unsaved) = next ?? (opening, shown.Where(doc => doc.Dirty).ToArray()); var answer = host.Exit(at, unsaved); bool kept = Ran(answer);
            if (kept && (own == null || own == gone)) { GivesUp(own); quit = true; return; }
            Read();
            if (wrong == K2P3Wrong.WaitsForTheAnswer && answer.Kind == "unread") return;
            // The session is another one than the solver was shown: they see what is unsaved now, and their yes asks for the exit again.
            question = answer.Now is { } now ? ("", new[] { own }, false, now, false)
                : (Now, (kept ? Array.Empty<string?>() : shown.Where(doc => doc.Dirty).Select(doc => (string?)doc.Text)).Append(own).ToArray(), unread, null, false);
        }

        // The second decision is for exactly this answer. Where the window shows something else by now, they are asked anew.
        private void Confirm()
        {
            if (question is not { } asked) { if (file is { } there) Replace(there); return; }
            if (asked.First && wrong != K2P3Wrong.ASecondCloseIsConsent) { Leave(null, asked.Texts[0]); return; }
            if (asked.Next is { } next && wrong != K2P3Wrong.AnOldYesIsForTheNextExit) { Leave(next, asked.Texts[0]); return; }
            if (asked.Next == null && asked.Now != Now && wrong != K2P3Wrong.ASecondCloseIsConsent) { Leave(null, asked.Texts[^1]); return; }
            GivesUp(asked.Texts); if (asked.Unread) GivesUpAll();
            quit = true;
        }

        public override void Do(K2P3Act act)
        {
            if (quit) return;
            switch (act)
            {
                case K2P3Act.Type: Type(); break;
                // The model's field has no history of its own; the walk over the window's classes has.
                case K2P3Act.Back: break;
                case K2P3Act.Other: if (!Stopped && shown.FirstOrDefault(doc => doc != Active) is { } other) { active = other.Id; refused = null; } break;
                case K2P3Act.Undo or K2P3Act.Reopen or K2P3Act.Foreign: if (host.Posted.Count < 2) host.Posted.Enqueue(act); break;
                case K2P3Act.Step: Read(); break;
                case K2P3Act.Crash: host.Crash = Math.Min(host.Crash + 1, 2); break;
                case K2P3Act.Refuse: host.Refuse = 1; break;
                case K2P3Act.Leave: Leave(); break;
                case K2P3Act.Confirm: Confirm(); break;
                case K2P3Act.Copy: if (refused is { } held) { Copies(held.Text); refused = held with { Copied = true }; } break;
                case K2P3Act.Take: if (refused is { } gone) { GivesUp(gone.Text); refused = null; Read(); } break;
                default: Row(act); break;
            }
        }
    }

    // The same steps with the window's own classes, behind the gate and the feed and against K2P3Host.cs. Two things are harder than in
    // the model: the field may tell of a change only with the next frame (late), and nobody tells the window of another part's edit.
    private sealed class K2P3Real : K2P3World
    {
        private static readonly Dictionary<Type, FieldInfo[]> Hidden = new[] { typeof(SessionServices), typeof(ScriptField) }.ToDictionary(type => type, type => type.GetFields(BindingFlags.Instance | BindingFlags.NonPublic));
        private static readonly FieldInfo Shown = Hidden[typeof(ScriptField)].Single(field => field.Name == "_shown");
        private readonly K2P3Host host;
        private readonly K2P3Box box;
        private readonly bool late;
        // What the last question named, by its texts, and whether it said that there may be more.
        private string[] named = Array.Empty<string>(); private bool more, quit;
        public K2P3Real(bool late = false, bool blind = false)
        {
            host = new K2P3Host(starts: solve => new[] { ("x", $"solves/{solve}x.6cs"), ("y", $"solves/{solve}y.6cs") }, files: disk => { // The two scripts of a solve have the same text at the start.
                foreach (string file in new[] { "s1x", "s1y", "s2x", "s2y" }) disk[K2P3Path(file + ".6cs")] = file[..2]; }) { Blind = blind };
            // Somebody else's text is in the file that a Save As of x names.
            host.File("s1x2.6cs", Writes("other", null));
            box = new K2P3Box(host); this.late = late; Check(box.Text == "s1" && box.Editable, "the field of the walk: " + box.Text);
        }
        public override bool Quit => quit;
        public override bool Asked => host.Question != null;
        protected override string Host => host.Picture;
        // Everything that the window's classes keep, whatever it is for, so that two states are one only where they are alike.
        protected override string Window => $"{Fields(host.Services)}{Fields(host.Services.Field)}{host.Feed.Latest}{host.Feed.Last?.Opening}{box.Text}{box.View}{box.History}{host.Asked}{host.Set.Active.Id}[{Join(host.Set.Documents.Select(doc => doc.Held))}]{host.Question?.Mark}[{Join(named)}]{more}{quit}{Join(Told)}{Join(host.Did)}";
        private static string Join(IEnumerable<object?> of) => string.Join(' ', of);
        private static string Fields(object of) => Join(Hidden[of.GetType()].Select(field => field.GetValue(of) switch { string text => text, DocumentSet or Delegate => null, IEnumerable many => "[" + Join(many.Cast<object?>()) + "]", var value => value }));
        protected override IEnumerable<string> Documents => host.Docs.Values.Select(doc => doc.Text);
        protected override IEnumerable<string> Files => host.Disk.Raw.Keys.Select(file => host.Disk[file]);
        protected override IEnumerable<string> Kept => host.Logged;
        protected override string? Refused => host.Services.Field.Kept?.Text ?? (late ? box.Text : null);
        // Each time that something was said or done is one of its own.
        private static IEnumerable<string> Counted(IEnumerable<string> words) => words.GroupBy(word => word).SelectMany(all => all.Select((word, at) => word + " " + at));
        protected override IEnumerable<string> Told => Counted(host.Said.Where(word => word.Split(' ')[0] is "opened" or "saved" or "closed"));
        protected override IEnumerable<string> Done => Counted(host.Did);

        private void Type()
        {
            if (!box.Editable) return;
            // The script that the field shows. Until the next step it may be one that the window knows to be gone.
            var doc = (HeldDocument)Shown.GetValue(host.Services.Field)!; string solve = doc.Opening == host.Opening ? host.Name : "gone", text = Writes("t", box.Text); box.Type(text, !late);
            if (host.Docs.Any(one => one.Value.Text == text && (host.Name != solve || (one.Key, one.Value.Number) != (doc.Id, doc.Number)))) Breaks($"the text {text} reached another document");
        }

        private void Back()
        {
            string had = box.Text; if (box.Back(!late) is not { } own) return;
            GivesUp(had); Again(box.Text); if (!own) Breaks($"the way back brought {box.Text} from another script");
        }

        private void Row(string row, string? argument)
        {
            if (host.Services.Reason(row, argument) != null) return;
            // Beside a refused text, copied or not, no row acts on the script.
            if (row is "file.document.close" or "file.document.save_as" && box.View!.Refused) Breaks($"{row} is of {host.Set.Active.Text}, and the field shows {box.Text}");
            if (argument == "discard") GivesUp(host.Set.Active.Text, box.Text);
            host.Run(row, argument);
        }

        // A file goes on the solver's yes for it and on nothing else.
        private void Yes()
        {
            string at = K2P3Path(host.Asked!.File["solves/".Length..]), had = host.Disk[at]; host.Yes(); if (host.Disk[at] == had) return;
            GivesUp(had); if (box.View!.Refused) Breaks($"{at} got {host.Disk[at]}, and the field shows {box.Text}");
        }

        // The question's own words say what the solver gives up with it.
        private void Leave(Func<string> closes, ToldUnsaved? next = null)
        {
            int sent = host.Sent.Count; string asked = closes(); quit = host.Question == null; if (next != null && host.Sent.Count > sent && host.Saw != Expect.Unsaved(next.Opening, next.Documents)) Breaks("the yes is not for what the question named");
            if (quit) { GivesUp(named); if (more) GivesUpAll(); return; }
            // Where the session was another one, their yes asks for the exit again, and the documents go nowhere without its answer.
            named = host.Question!.Losses.Where(loss => !loss.Saved).Select(loss => loss.SaveAs is { } id ? host.Doc(id).Text : host.Services.Field.Kept!.Value.Text).ToArray(); more = asked.Contains("more may be unsaved", StringComparison.Ordinal);
        }

        public override void Do(K2P3Act act)
        {
            if (quit) return;
            Document active = host.Set.Active; void Posts(Action does) { if (host.Posted.Count < 2) host.Posted.Enqueue((act.ToString(), does)); }
            switch (act)
            {
                case K2P3Act.Type: Type(); break;
                case K2P3Act.Back: Back(); break;
                case K2P3Act.Other: if (host.Set.Documents.FirstOrDefault(doc => doc.Kind == DocumentKind.Script && doc != active) is { } other) host.Services.Select(other.Id); break;
                case K2P3Act.Undo: Posts(() => { if (host.Name == "s1" && host.Docs.Values.All(doc => !doc.Dirty)) host.Opens("s2"); }); break;
                case K2P3Act.Reopen: Posts(() => { if (host.Docs.GetValueOrDefault("x") is { Dirty: false, File: { } file }) host.Beside(("file.document.close", """{"document":"x"}"""), ("file.document.open", $$"""{"file":"{{file}}"}""")); }); break;
                case K2P3Act.Foreign: Posts(() => { if (host.Docs.GetValueOrDefault("x") is { } first) host.Writes("x", Writes("f", first.Text)); }); break;
                case K2P3Act.Step: host.Services.Field.Read(); host.Read(); host.Services.Settle(); break;
                case K2P3Act.Close: Row("file.document.close", null); break;
                case K2P3Act.Discard: Row("file.document.close", "discard"); break;
                case K2P3Act.Open: if (new[] { "x", "y" }.FirstOrDefault(id => host.Set.Documents.All(doc => doc.Id != id)) is { } shut) Row("file.document.open", $"solves/{host.Name}{shut}.6cs"); break;
                case K2P3Act.SaveAs: if (active.Kind == DocumentKind.Script) Row("file.document.save_as", $"solves/{host.Name}{active.Id}2.6cs"); break;
                // P2's part: a refused text comes first.
                case K2P3Act.Switch: if (host.Solve.Read().Refused == null) { host.Gate.Send("session.resume", $$"""{"session":"{{(host.Name == "s1" ? "s2" : "s1")}}"}""", K2P3Press); host.Services.Settle(); } break;
                case K2P3Act.Crash: host.Crash = host.Crash == 0 ? 1 : -1; break;
                case K2P3Act.Refuse: host.Once = true; break;
                case K2P3Act.Leave: Leave(() => host.Leaves()); break;
                case K2P3Act.Confirm: if (Asked) Leave(() => host.Decides(), host.Question!.Next); else if (host.Asked != null) Yes(); break;
                case K2P3Act.Copy: host.Services.Field.Copy(Copies); break;
                case K2P3Act.Take: if (box.View!.Refused) { GivesUp(box.Text); host.Services.Take(); } break;
            }
            host.Asks();
        }
    }

    private static void K2P3TheWindowHoldsForEverySequence()
    {
        foreach (bool late in new[] { false, true })
        {
            var clock = System.Diagnostics.Stopwatch.StartNew(); var (states, walks, broken) = K2P3Walk(() => new K2P3Real(late), 4);
            Console.WriteLine($"  the window{(late ? ", told late" : "")}: {states} states, {walks} walks of up to 4 of {K2P3Acts.Length} steps, {clock.Elapsed.TotalSeconds:0.0} s"); Check(broken == null, broken ?? "");
        }
        // The walk sees it where nobody compares what the solver saw.
        string? blind = K2P3Walk(() => new K2P3Real(blind: true), 4).Broken; Console.WriteLine("  a host that compares nothing: " + blind); Check(blind != null, "the walk finds nothing");
    }

    private static void K2P3ModelHoldsForEverySequenceOfSix()
    {
        var (states, walks, broken) = K2P3Walk(() => new K2P3Model(), 6);
        Console.WriteLine($"  the model: {states} states, {walks} walks of up to 6 of {K2P3Acts.Length} steps");
        Check(broken == null, broken ?? ""); Check(states > 10000, $"the walk is too small: {states}");
    }

    private static void K2P3ModelFindsEachBrokenRule()
    {
        foreach (K2P3Wrong wrong in Enum.GetValues<K2P3Wrong>().Skip(1))
        {
            string? broken = K2P3Walk(() => new K2P3Model(wrong), 6).Broken;
            Console.WriteLine($"  {wrong}: {broken}"); Check(broken != null, $"nothing breaks with {wrong}");
        }
    }
}
