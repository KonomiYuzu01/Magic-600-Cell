using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// How the third pane's 3D opening stands with the core's pane table (P10.4): open, refused as a fifth view,
// outside the window, overlapping another pane, or seated in a drawer (words only, no opening).
public enum ThirdRoom { Open, NoPane, Outside, Overlaps, Drawer }

// P10.6: the projections offered in the third pane for this pane alone — ViewPresets charts plus the raw view.
public enum ThirdProjectionKind { Chain, RingSheet, HopfRings, Raw }

public sealed record ThirdProjection(ThirdProjectionKind Kind, string Id, string Name, string Words)
{
    public const string Source = "Projection";

    public static readonly IReadOnlyList<ThirdProjection> All = Array.AsReadOnly(new ThirdProjection[]
    {
        new(ThirdProjectionKind.Chain, "projection.chain", ViewPresets.Chain, "Projection: " + ViewPresets.Chain),
        new(ThirdProjectionKind.RingSheet, "projection.ring_sheet", JumbleViews.RingSheet, "Projection: " + JumbleViews.RingSheet),
        new(ThirdProjectionKind.HopfRings, "projection.hopf_rings", JumbleViews.HopfRings, "Projection: " + JumbleViews.HopfRings),
        new(ThirdProjectionKind.Raw, "projection.raw", "Raw view", "Projection: Raw view"),
    });
}

// One entry offered to the third pane (P10.1): id, words, binding, how it opens and closes.
// What is shown is a ViewBinding; a stage is OwnStageView. The pane reads no answer of the host itself.
public sealed record ThirdView(string Id, string Words, ViewBinding Binding, Func<string?> Open, Action Close)
{
    public string? Source { get; init; }
    public bool WantsOpening { get; init; } = true;
    public string? Note { get; init; }
    public OwnStageView? Stage { get; init; }
}

// P10.3: what the third pane's head says — name, source, state ("now", "step 1,204", "preview",
// "derived; reachability open"), style ink role, pin state, and optional note.
public sealed record ThirdHead(string Name, string Source, string State, string Role, bool Pinned, string? Note, ViewBinding Binding)
{
    public string StateWithPin => Pinned ? State + " \u00b7 " + ViewBinding.PinWord : State;
}

// P10.1–P10.6, P10.14 (ADR-D01.42 rev7, Q12.3): the thin chooser of the third pane (part `further`, seat `third`).
// Holds the list of offered entries and which one is chosen, and nothing else: it reads no answer of the host.
// Only an explicit act of the solver changes the choice; a late answer updates only the line below the name.
public sealed class ThirdPane
{
    public const string OpenRow = HistoryViews.OpenRow, CloseRow = HistoryViews.CloseRow;
    public const string Title = "Third view";
    public const string FifthViewWords = "Four views is the most: close one first.";
    public const string OutsideWords = "Not enough room in the window for this view. Make the window larger.";
    public const string OverlapsWords = "This opening overlaps another view and cannot be drawn here.";
    public const string DrawerWords = "In a drawer this pane has no 3D opening and shows its words only.";
    public const string PinnedRefusal = "Unpin this view before choosing another.";
    public const string UnknownEntryRefusal = "That view is not in the list.";
    public const string NothingToPinRefusal = "Choose a view before pinning it.";
    public const string NowLabel = "now";
    public const string CommittedRole = "state.committed", HistoryRole = "compare.before", PreviewRole = "state.preview", DerivedRole = "state.pending";

    private readonly List<ThirdView> _entries = new();

    public event Action? Changed;

    public bool IsOpen { get; private set; }
    public long Generation { get; private set; }
    public string? Opening { get; private set; }
    public IReadOnlyList<ThirdView> Entries => _entries;
    public int SelectedIndex { get; private set; } = -1;
    public ThirdView? Chosen { get; private set; }
    public ViewBinding? Shown => Chosen == null ? null : Chosen.Binding with { Pinned = Pinned };
    public ThirdHead? Head => Chosen is { } chosen && Shown is { } shown
        ? new ThirdHead(chosen.Words, chosen.Source ?? DefaultSource(shown), StateLabel(shown), StateRole(shown), Pinned, chosen.Note, shown)
        : null;
    public bool Pinned { get; private set; }
    public string? Refusal { get; private set; }
    public string? LateLine { get; private set; }
    public ThirdRoom Room { get; private set; } = ThirdRoom.Open;
    public bool InDrawer => Room == ThirdRoom.Drawer;
    public bool WantsOpening => IsOpen && !InDrawer && Chosen is { WantsOpening: true };
    public bool CanDraw => WantsOpening && Room == ThirdRoom.Open;

    public string? RoomLine => !IsOpen ? null : Room switch
    {
        ThirdRoom.NoPane => FifthViewWords,
        ThirdRoom.Outside => OutsideWords,
        ThirdRoom.Overlaps => OverlapsWords,
        ThirdRoom.Drawer => DrawerWords,
        _ => null,
    };

    // P10.3: exact head state words ("now", "step 1,204", "preview", "derived; reachability open").
    public static string StateLabel(ViewBinding binding) => binding.Source switch
    {
        BindingSource.Committed => NowLabel,
        BindingSource.History => string.Create(CultureInfo.InvariantCulture, $"step {binding.Position:N0}"),
        BindingSource.Preview => "preview",
        BindingSource.Derived => binding.Detail is { Length: > 0 } detail ? "derived; " + detail : "derived",
        BindingSource.Saved => "saved",
        _ => binding.SourceWords,
    };

    // P10.3: style ink role for the state chip.
    public static string StateRole(ViewBinding binding) => binding.Source switch
    {
        BindingSource.Committed => CommittedRole,
        BindingSource.Preview => PreviewRole,
        BindingSource.Derived => DerivedRole,
        _ => HistoryRole,
    };

    private static string DefaultSource(ViewBinding binding) => binding.Source switch
    {
        BindingSource.Committed => "Live",
        BindingSource.History => "Earlier step",
        BindingSource.Preview => "Preview",
        BindingSource.Derived => "Derived",
        BindingSource.Saved => "Saved",
        _ => "View",
    };

    // Offers an entry to the list. Two views never stand under one name: a different id with an existing
    // entry's words is refused so the existing entry stays whole.
    public bool Offer(ThirdView entry)
    {
        if (entry == null || string.IsNullOrWhiteSpace(entry.Id) || string.IsNullOrWhiteSpace(entry.Words)) return false;
        int sameId = _entries.FindIndex(e => string.Equals(e.Id, entry.Id, StringComparison.Ordinal));
        int sameWords = _entries.FindIndex(e => string.Equals(e.Words, entry.Words, StringComparison.Ordinal));
        if (sameWords >= 0 && sameWords != sameId) return false;
        if (sameId >= 0) _entries[sameId] = entry;
        else _entries.Add(entry);
        if (IsOpen && SelectedIndex < 0 && _entries.Count > 0) SelectedIndex = 0;
        Safe.Raise(Changed);
        return true;
    }

    public bool Remove(string id)
    {
        int index = _entries.FindIndex(e => string.Equals(e.Id, id, StringComparison.Ordinal));
        if (index < 0) return false;
        if (Chosen != null && string.Equals(Chosen.Id, id, StringComparison.Ordinal))
        {
            Chosen.Close();
            Chosen = null;
            Pinned = false;
            LateLine = null;
            Generation++;
        }
        _entries.RemoveAt(index);
        if (_entries.Count == 0) SelectedIndex = -1;
        else if (SelectedIndex >= _entries.Count) SelectedIndex = _entries.Count - 1;
        Safe.Raise(Changed);
        return true;
    }

    public bool Open()
    {
        bool changed = !IsOpen;
        IsOpen = true;
        if (_entries.Count > 0 && (SelectedIndex < 0 || SelectedIndex >= _entries.Count))
        {
            SelectedIndex = Chosen != null ? Math.Max(0, _entries.FindIndex(e => e.Id == Chosen.Id)) : 0;
            changed = true;
        }
        if (changed) Safe.Raise(Changed);
        return true;
    }

    public void Close()
    {
        bool had = IsOpen || Chosen != null || Pinned || Refusal != null || LateLine != null || Room != ThirdRoom.Open;
        Chosen?.Close();
        Chosen = null;
        Pinned = false;
        Refusal = null;
        LateLine = null;
        Room = ThirdRoom.Open;
        IsOpen = false;
        Generation++;
        if (had) Safe.Raise(Changed);
    }

    public void Select(int index)
    {
        if (_entries.Count == 0) { SelectedIndex = -1; return; }
        int clamped = Math.Clamp(index, 0, _entries.Count - 1);
        if (SelectedIndex == clamped) return;
        SelectedIndex = clamped;
        Safe.Raise(Changed);
    }

    public void MoveSelection(int delta)
    {
        if (_entries.Count == 0) { SelectedIndex = -1; return; }
        int from = SelectedIndex < 0 ? 0 : SelectedIndex;
        Select(from + delta);
    }

    public string? ChooseSelected() =>
        SelectedIndex >= 0 && SelectedIndex < _entries.Count ? Choose(_entries[SelectedIndex].Id) : UnknownEntryRefusal;

    // P10.3: an entry that did not open leaves the old one with its name and picture, and its refusal stands below.
    // Leaving an entry closes what it opened. Earlier entries stay in the list.
    public string? Choose(string id)
    {
        if (Pinned && Chosen != null && !string.Equals(Chosen.Id, id, StringComparison.Ordinal))
        {
            Refusal = PinnedRefusal;
            Safe.Raise(Changed);
            return Refusal;
        }
        int index = _entries.FindIndex(e => string.Equals(e.Id, id, StringComparison.Ordinal));
        if (index < 0)
        {
            Refusal = UnknownEntryRefusal;
            Safe.Raise(Changed);
            return Refusal;
        }
        ThirdView next = _entries[index];
        if (Chosen != null && string.Equals(Chosen.Id, next.Id, StringComparison.Ordinal))
        {
            bool changed = !IsOpen || Refusal != null || SelectedIndex != index;
            IsOpen = true;
            Refusal = null;
            SelectedIndex = index;
            if (changed) Safe.Raise(Changed);
            return null;
        }
        if (next.Open() is { } why)
        {
            Refusal = why;
            Safe.Raise(Changed);
            return why;
        }
        Chosen?.Close();
        Chosen = next;
        IsOpen = true;
        SelectedIndex = index;
        Refusal = null;
        LateLine = null;
        if (!next.WantsOpening && Room != ThirdRoom.Drawer) Room = ThirdRoom.Open;
        Generation++;
        Safe.Raise(Changed);
        return null;
    }

    public string? SetPin(bool on)
    {
        if (on && Chosen == null)
        {
            Refusal = NothingToPinRefusal;
            Safe.Raise(Changed);
            return Refusal;
        }
        if (Pinned == on) return null;
        Pinned = on;
        if (!on && Refusal == PinnedRefusal) Refusal = null;
        Safe.Raise(Changed);
        return null;
    }

    public string? ReturnToNow()
    {
        bool hadPin = Pinned;
        Pinned = false;
        if (Refusal == PinnedRefusal) Refusal = null;
        if (_entries.FirstOrDefault(e => e.Binding.Source == BindingSource.Committed) is { } now)
            return Choose(now.Id);
        if (Chosen != null || hadPin)
        {
            Chosen?.Close();
            Chosen = null;
            LateLine = null;
            Generation++;
            Safe.Raise(Changed);
        }
        return null;
    }

    public void SetRoom(ThirdRoom room)
    {
        if (Room == room) return;
        Room = room;
        Safe.Raise(Changed);
    }

    // P10.14: an answer that comes late changes the line below the name and nothing else,
    // and only when it belongs to the active generation and solve opening.
    public void OnLateAnswer(long generation, string? opening, string? line)
    {
        if (!IsOpen || Chosen == null || generation != Generation || !string.Equals(opening, Opening, StringComparison.Ordinal)) return;
        string? normalized = string.IsNullOrWhiteSpace(line) ? null : line;
        if (LateLine == normalized) return;
        LateLine = normalized;
        Safe.Raise(Changed);
    }

    public void OpenSolve(string? opening) => Opening = opening;

    // P10.14: closing a solve empties the pane, pins too; the next solve begins without an entry.
    public void CloseSolve()
    {
        Chosen?.Close();
        Chosen = null;
        Pinned = false;
        Refusal = null;
        LateLine = null;
        Room = ThirdRoom.Open;
        IsOpen = false;
        _entries.Clear();
        SelectedIndex = -1;
        Opening = null;
        Generation++;
        Safe.Raise(Changed);
    }

    public void SwitchSolve(string? opening)
    {
        CloseSolve();
        Opening = opening;
    }
}
