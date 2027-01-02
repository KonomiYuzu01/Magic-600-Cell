using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 P7: the part <c>box</c>, the files of the open solve on their shelves (<see cref="FileBox"/>). The services have the list and send
/// its row; every other press runs a row of the documents.</summary>
internal interface IBoxAdapter : IShellAdapter
{
    /// <summary>The part, or null in sample mode, whose window has no solve. Made once for a frame.</summary>
    IPartControl? Part(ChromeFrame frame);
}

internal static partial class ShellAdapters
{
    public static IBoxAdapter Box { get; } = new BoxAdapter();
}

internal sealed class BoxAdapter : IBoxAdapter, IBoxHost
{
    private AdapterSeat? _seat;
    private FileBox? _box;
    private FileBoxPanel? _view;

    public string? Missing => null;

    public IPartControl? Part(ChromeFrame frame)
    {
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving) return null;
        _box = new FileBox(this);
        return _view = new FileBoxPanel(_box, () => frame.Tokens);
    }

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        if (_box is not { } box || _view is not { } view) return;
        ShellAdapters.Services.Listed += Told;
        seat.Frame.OnLook(view.Dress);
        box.Take();
    }

    public void Detach()
    {
        if (_seat is { } seat && _view is { } view)
        {
            ShellAdapters.Services.Listed -= Told;
            seat.Frame.OffLook(view.Dress);
        }
        (_seat, _box, _view) = (null, null, null);
    }

    // Another solve has another box, and where the part is in sight its files are looked at now.
    private void Told()
    {
        if (_view is not { } view || !GodotObject.IsInstanceValid(view)) return;
        if (view.On) _box?.Shown();
        _box?.Take();
    }

    private static SessionServices? Services => ShellAdapters.Services.Now;
    public IReadOnlyList<BoxFile> Files => Services?.Box ?? Array.Empty<BoxFile>();
    public IReadOnlyList<Document> Open => Services?.Set.Documents ?? Array.Empty<Document>();
    public string? Opening => Services?.Opening;
    public void Look() => Services?.LookAtBox();
    public string? Run(string row, string args, UserEvent by) => Services is { } services ? services.SetBox(args, by) : SessionRows.NoSession;
    public void Document(string row, string? argument, UserEvent by) => _seat?.Run(row, argument, by);
    public void ToCell(string file, string cell) => _seat?.Run("file.document.open", file, UserEvent.Click("box"));
    public void Say(string words, bool warns) => _seat?.Frame.Say(words, warns);
}
