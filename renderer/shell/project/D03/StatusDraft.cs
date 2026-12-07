using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>
/// ADR-D03 C3 (D03-C-13, D03-P-10 part): the sample draft's preview as a feed of the status patterns, through the
/// sample status map (the staged samples/d03/, beside samples/jumble/), in sample mode on the bound sample state the
/// map names. ShellStatus asks it for a feed when no repair preview feeds the patterns, and labels what it fed as
/// "sample". The feed is kept while the preview and its scrub stay the same, so an unchanged draft never re-encodes
/// the channel. It reads the sample mount and changes nothing.
/// </summary>
public static class StatusDraft
{
    public const string MapFile = "status-sample-map.json";
    public const string SampleSource = "sample";

    private static StatusPatterns.SampleMap? _map;
    private static bool _read;
    private static (Preview? Preview, int Scrub, StatusPatterns.PreviewFeed Feed) _last;

    /// <summary>Forgets the map and the last feed (ShellStatus.Load).</summary>
    public static void Reset() => (_map, _read, _last) = (null, false, default);

    public static string MapPath() => Path.Combine(Path.GetDirectoryName(ShellJumble.JumbleFolder()) ?? "", "d03", MapFile);

    /// <summary>
    /// The sample draft's feed, or none outside sample mode, before the map is read or off its state. The map is read
    /// once; its file's named failures are reported and leave the patterns to the other sources, as ShellJumble does
    /// with the files it reads.
    /// </summary>
    public static StatusPatterns.PreviewFeed? Feed()
    {
        if (!ShellChrome.SampleOn || RowsC.Sample?.Invoke() is not { } mount) return null;
        if (Map() is not { } map) return null;
        var model = mount.Demo.Preview;
        if (!ReferenceEquals(_last.Preview, model.Pending) || _last.Scrub != model.Scrub)
            _last = (model.Pending, model.Scrub, StatusPatterns.SampleFeed(map, model.Pending, model.Scrub, CorePlaces.Pieces));
        return _last.Feed;
    }

    /// <summary>
    /// The sample status map on the bound sample state it names, else none. C14 reads the pieces a History entry's
    /// moves stand for from it, as the draft's preview does.
    /// </summary>
    public static StatusPatterns.SampleMap? Map()
    {
        if (!ShellChrome.SampleOn) return null;
        if (!_read)
        {
            _read = true;
            try { _map = StatusPatterns.ReadSampleMap(File.ReadAllText(MapPath()), CorePlaces.Pieces); }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException or JsonException
                or InvalidDataException or KeyNotFoundException or InvalidOperationException or FormatException)
            {
                Safe.Report(error);
            }
        }
        return _map is { } map && map.State == ShellJumble.Bound ? map : null;
    }

    /// <summary>A pattern's source in the dump: "sample" for a pattern the sample draft fed (never Protected), else "fed".</summary>
    public static string Source(bool fromSample, bool fed, int pattern) =>
        fromSample && fed && pattern != StatusPatterns.Protected - 1 ? SampleSource : "fed";
}
