using System.Globalization;
using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.Editor;

namespace Magic600.Shell;

/// <summary>The runs of the cells (<see cref="CellRunner"/>) as the page has them.</summary>
internal sealed partial class NotebookAdapter
{
    private CellRunner? _runner;
    private SolveNow? _solve;

    private void Runs(AdapterSeat seat, EditorPanel panel, NotebookField field)
    {
        var runner = _runner = panel.Runner(() => _solve, job =>
        {
            if (seat.Feed.Jobs.Named(job.ToString(CultureInfo.InvariantCulture)) is { } one) seat.Feed.Jobs.Stop(one);
        });
        field.Host = runner;
        runner.Ended += Ended;
        runner.Changed += Told;
        runner.Knows += Knows;
        // Another way ran the cell's command: its controls, its key. The result is the cell's as long as it has that text.
        runner.Takes = (cell, digest) => field.All.Select(sheet => sheet.Page.Runs.Took(cell, digest)).FirstOrDefault(run => run != null);
        seat.Feed.Received += Turned;
        seat.Feed.Closed += NoSolve;
        ShellAdapters.Overlay.Session.Changed += Imports;
        Pictures(panel, field);
        Imports();
        if (seat.Feed.Last is { } last) Turned(last);
    }

    private void RunsNoMore()
    {
        PicturesNoMore();
        if (_runner is { } runner)
        {
            runner.Ended -= Ended;
            runner.Changed -= Told;
            runner.Knows -= Knows;
            runner.Takes = null;
        }
        if (_seat is { } seat)
        {
            seat.Feed.Received -= Turned;
            seat.Feed.Closed -= NoSolve;
        }
        ShellAdapters.Overlay.Session.Changed -= Imports;
        (_runner, _solve, _stands, _found) = (null, null, null, null);
    }

    private void Ended(CellEnd end)
    {
        if (_found is { } found && found.Run.Id == end.Id)
        {
            _found = null;
            if (end.Text is { } text) Say($"{found.Of.Name}: {text.Split('\n')[0]}", false); else Opens(found.Of, end.Why ?? CellRunner.Kept);
            return;
        }
        foreach (var sheet in _field?.All.ToArray() ?? []) sheet.Page.Runs.Ended(end);
    }

    // A script that the finder runs, as a cell runs: the host gets its text, and the row goes by the session.
    private (CellRun Run, Document Of)? _found;
    private int _finds;

    public string? RunScript(string word)
    {
        var open = ShellAdapters.Services.Set.Documents.Where(one => one.Kind == DocumentKind.Script && (one.Id == word || string.Equals(one.Name, word, System.StringComparison.OrdinalIgnoreCase))).ToArray();
        if (open.Length != 1) return open.Length == 0 ? $"no open script is called {word}" : $"{open.Length} open scripts are called {word}";
        if (_runner is not { } runner || _solve is not { } solve) return SessionRows.NoSession;
        if (open[0].Held?.Text is not { } text) return "its text is not read yet";
        var run = new CellRun($"finder {++_finds}", open[0].Id, OwnModules.NameOf(text) ?? "", text, ServiceAnswers.Hash(text), solve, false);
        if (runner.Start(run) is { } why) { Opens(open[0], why == NotebookDesk.Foreign ? "another author wrote it: press Activate to see what it asks for" : why); return null; }
        _found = (run, open[0]);
        return null;
    }

    public bool? Paused
    {
        get => _field?.Now?.Page.Runs.Paused;
        set
        {
            if (value is not { } now || _field?.Now?.Page is not { } page) return;
            page.Runs.Paused = now;
            _view?.Again();
            Say(now ? "Cells wait for you now." : "Cells that only read run again after your edit.", false);
        }
    }

    private void Opens(Document script, string why)
    {
        ShellAdapters.Services.Select(script.Id);
        _seat?.Frame.ShowPart(Parts.Notebook);
        Say($"{script.Name} did not run: {why}", true);
    }

    // Asked for and answered at one number of imports: a change between the two makes the answer none.
    private long _asked;
    private void Knows(string digest, CellDoes does)
    {
        foreach (var sheet in _field?.All.ToArray() ?? []) sheet.Page.Runs.Checked(digest, does, _asked);
    }

    // An own copy or a module that an import uses has another text by now.
    private string? _stands;
    private void Imports()
    {
        if (_panel is not { } panel || panel.Stands is var now && now == _stands) return;
        bool first = _stands == null;
        _stands = now;
        if (!first) CellSitting.Window.ImportsChanged();
    }

    // Whatever a script can read has its number in the moment. One more change than that dims a result too soon, and never leaves an old one fresh.
    private void Turned(CommandReceipt receipt)
    {
        if (receipt.Moment is not { } at) return;
        // A script that the finder started ends in the solve where it was started, or nowhere.
        if (_solve?.Opening != at.Opening) _found = null;
        _solve = new SolveNow(at.Opening, $"{at.Mode} {at.State} {at.Workspace} {at.Protection} {at.Digest}", receipt.Moves.Cursor, at.Digest);
        _field?.Turned(_solve);
    }

    private void NoSolve()
    {
        _solve = null;
        _field?.Turned(null);
    }

    /// <summary>One step of the window: a cell that the solver edited and that nobody knows of is asked about.</summary>
    public void Step(ulong adopted)
    {
        _pictures?.Step();
        if (_runner is not { } runner || _field is not { } field || ShellAdapters.Services.Held() != null) return;
        foreach (var sheet in field.All)
        {
            if (sheet.Page.Runs.Unchecked is not { } cell) continue;
            _asked = sheet.Page.Runs.Imports;
            runner.Look(cell);
            return;
        }
    }

    public string? NoRun => ShellAdapters.Surfaces.Refuses(Surfaces.Editor, EditorPanel.CheckEntry);
    public CellAsks? Asks(string cell) => _runner?.Asks(cell);
    public void More(string cell) { if (_runner?.Share(cell) is { } why) Say(RowWords.Plain(why) ?? why, true); }

    // ----- the pictures (P7.22) -----

    private NotebookPictures? _pictures;

    private void Pictures(EditorPanel panel, NotebookField field)
    {
        var pictures = _pictures = new NotebookPictures(panel.Pictures(), field, Decoded, Say);
        field.Coming = () => pictures.Waits;
        pictures.Came += Told;
        ((SceneTree)Engine.GetMainLoop()).Root.FilesDropped += Dropped;
    }

    private void PicturesNoMore()
    {
        if (_pictures is not { } pictures) return;
        _pictures = null;
        if (_field is { } field) field.Coming = null;
        pictures.Came -= Told;
        pictures.Close();
        ((SceneTree)Engine.GetMainLoop()).Root.FilesDropped -= Dropped;
    }

    // Beside the window: the kind is the bytes' own. A picture wider than any page is made smaller here, not in each frame.
    private static object? Decoded(byte[] bytes)
    {
        var image = new Image();
        var read = bytes switch
        {
            [0x89, 0x50, 0x4e, 0x47, ..] => image.LoadPngFromBuffer(bytes),
            [0xff, 0xd8, ..] => image.LoadJpgFromBuffer(bytes),
            [0x52, 0x49, 0x46, 0x46, ..] => image.LoadWebpFromBuffer(bytes),
            [0x42, 0x4d, ..] => image.LoadBmpFromBuffer(bytes),
            _ => Error.FileUnrecognized,
        };
        if (read != Error.Ok || image.IsEmpty()) return null;
        int most = System.Math.Max(image.GetWidth(), image.GetHeight());
        if (most > 2048) image.Resize(System.Math.Max(1, image.GetWidth() * 2048 / most), System.Math.Max(1, image.GetHeight() * 2048 / most), Image.Interpolation.Lanczos);
        return image;
    }

    private readonly System.Runtime.CompilerServices.ConditionalWeakTable<Image, Texture2D> _textures = new();

    public CellPicture Look(PageCell cell)
    {
        if (_pictures is not { } pictures || _field?.Now is not { } sheet) return new(null, NotebookDesk.MissingPicture);
        var (picture, why) = pictures.Look(sheet, cell);
        return new(picture is Image image ? _textures.GetValue(image, ImageTexture.CreateFromImage) : null, why);
    }

    public void Picture(int at)
    {
        if (_seat is not { } seat || _field?.Now is not { } sheet) return;
        FileDialogs.Ask(seat, OpenRow, new FileQuestion(FileAsk.OpenMany, "Pictures for the notebook", null, new FileKind("Pictures", NotebookPictures.Ends)), files => Add(sheet, at, files));
    }

    // The answer comes later: the solver may have another notebook in hand by then, and the files were for this one.
    private void Add(NotebookField.Sheet sheet, int at, System.Collections.Generic.IReadOnlyList<string> files)
    {
        if (_field is not { } field || _pictures is not { } pictures) return;
        if (!field.All.Contains(sheet)) { Say($"{sheet.Name} was closed, so nothing was added.", true); return; }
        if (sheet.Why is { } why) { Say(why, true); return; }
        pictures.Add(sheet, at, files);
    }

    private void Dropped(string[] files)
    {
        if (_view is not { } view || _field?.Now is not { } sheet || view.PlaceUnder(view.GetGlobalMousePosition()) is not { } at) return;
        Add(sheet, at, files);
    }
}
