using System;
using System.Collections.Generic;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P3, the session's services: documents, recorder and views. The host's exports are declared in
/// HostLibrary.Services.cs.</summary>
internal interface IServicesAdapter : IShellAdapter
{
    /// <summary>The open documents of the session's store, one set for the window's whole life: it is empty but for the
    /// session while none is open. Sample mode has a set of its own.</summary>
    DocumentSet Set { get; }

    /// <summary>The open documents whose text is in no file, and then the texts of the editor that no open document has, which
    /// are not in <see cref="Set"/>: what a close asks about.</summary>
    IReadOnlyList<Document> Unsaved => Array.Empty<Document>();

    /// <summary>Hands the editor's text to the session (<see cref="SessionServices.HandOver"/>). Called before another document
    /// or session is shown and before a close, which stop where it says why the session does not have the text.</summary>
    string? HandOver() => null;

    /// <summary>The main views the window draws now. Called when it changes and once at the start.</summary>
    void Views(bool global, bool local) { }

    /// <summary>The editor's code field, or null when the editor is gone.</summary>
    void Edits(CodeText? field) { }

    /// <summary>One step of that field (<see cref="ScriptField.Follow"/>).</summary>
    string? Field(bool edited) => null;

    /// <summary>The solver activated a version of a module of their own: <paramref name="digest"/> is the closure that
    /// m6e_activate took. A recording names it with each step of the module.</summary>
    void Activated(string module, string digest) { }
}

internal static partial class ShellAdapters
{
    public static IServicesAdapter Services { get; } = new ServicesAdapter();
}

/// <summary>
/// The session's services in the window (K2 wiring package P3): it carries the rows of <see cref="SessionServices"/> and is
/// the one place that calls the services' exports.
/// </summary>
internal sealed class ServicesAdapter : IServicesAdapter
{
    private AdapterSeat? _seat;
    private SessionServices? _services;
    private CodeText? _code;

    public string? Missing => null;
    public DocumentSet Set { get; } = SessionServices.Documents();
    public IReadOnlyList<Document> Unsaved => _services?.Unsaved ?? Array.Empty<Document>();

    public bool Handles(string command, string? argument) => SessionServices.Handles(command);

    public string? Unavailable(string command, string? argument) =>
        _services is { } services ? services.Reason(command, argument) : SessionRows.NoSession;

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        if (ShellChrome.SampleOn || seat.Library is not { } library || seat.Host == IntPtr.Zero)
        {
            return;
        }
        var services = _services = new SessionServices(Set, seat.Feed, new ServiceHost(library, seat.Host, seat.Send));
        Edits(_code);
        services.Said += (refused, words) =>
            seat.Frame.Say(refused == null ? words : $"{seat.Registry.Commands[refused].Label}: {RowWords.Plain(words)}", refused != null);
    }

    public void Detach()
    {
        _seat = null;
        _services = null;
    }

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_services is not { } services)
        {
            return;
        }
        if (command == "file.document.open" && services.Searches(argument))
        {
            D02.ShellDocuments.Search(argument!);
            return;
        }
        services.Run(command, argument, asked);
        Show(services, DocumentSet.Handles(command));
    }

    public void Step(ulong adopted)
    {
        if (_services is not { } services)
        {
            return;
        }
        services.Settle();
        Show(services, false);
    }

    public void Views(bool global, bool local) => _services?.ViewsChanged();

    public string? HandOver() => _services?.HandOver();

    public void Edits(CodeText? field)
    {
        _code = field;
        if (_services is { } services)
        {
            services.Field = field != null ? new ScriptField(services, field) : null;
        }
    }

    public string? Field(bool edited) => _services?.Field?.Follow(edited);

    public void Activated(string module, string digest) => _services?.Activated(module, digest);

    private static void Show(SessionServices services, bool forward)
    {
        if (services.TakeChange())
        {
            D02.ShellDocuments.Refresh(forward);
            D02.ShellSession.Recorded();
        }
    }

    /// <summary>The host behind <see cref="SessionServices"/>.</summary>
    private sealed class ServiceHost : IServiceHost
    {
        private readonly HostLibrary _library;
        private readonly IntPtr _host;
        private readonly Func<string, string, UserEvent?, SentCall> _send;

        public ServiceHost(HostLibrary library, IntPtr host, Func<string, string, UserEvent?, SentCall> send) =>
            (_library, _host, _send) = (library, host, send);

        public (bool Taken, string Answer, string Why) Services() => Take("m6h_services", _library.Services(_host));

        public (bool Taken, string Answer, string Why) OpenFolder(string folder) => Take("m6h_open_folder", _library.OpenFolder(_host, folder));

        public (bool Taken, string Answer, string Why) Documents() => Take("m6h_documents", _library.Documents(_host));

        public (bool Taken, string Answer, string Why) Document(string document) => Take("m6h_document", _library.Document(_host, document));

        public (bool Taken, string Answer, string Why) Edit(string document, string contents) =>
            Done("m6h_edit_document", _library.EditDocument(_host, document, contents));

        public (bool Taken, string Answer, string Why) ActiveModule(string module, string digest) =>
            Done("m6h_active_module", _library.ActiveModule(_host, module, digest));

        public (bool Taken, string Answer, string Why) Views() => Take("m6h_views", _library.Views(_host));

        public (bool Taken, string Answer, string Why) Jobs() => Take("m6h_jobs", _library.Jobs(_host));

        public (bool Taken, string Answer, string Why) Result(string command, string request, string digest) =>
            Take("m6h_job_result", _library.JobResult(_host, command, request, digest));

        public SentCall Send(string row, string args, UserEvent? asked) => _send(row, args, asked);

        // The answer is read at once: the next call replaces it.
        private (bool Taken, string Answer, string Why) Take(string call, int code) =>
            code == HostLibrary.Ok ? (true, _library.Answer(_host), "") : Done(call, code);

        // A call that has no answer of its own: the last one is another call's and is not read.
        private (bool Taken, string Answer, string Why) Done(string call, int code)
        {
            if (code == HostLibrary.Ok)
            {
                return (true, "", "");
            }
            var why = _library.LastError(_host);
            GD.PushWarning($"{call}: {code}: {why}");
            return (false, "", why);
        }
    }
}
