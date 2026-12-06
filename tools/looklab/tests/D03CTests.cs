using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// ADR-D03, track C (canvas and views): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03CTests() => new (string, Action)[]
    {
        ("D03CAnchorPlacesFollowTheStrip", D03CAnchorPlacesFollowTheStrip),
    };

    // C1 (D03-C-18, D03-C-02): the dump's anchors are the strip's anchors as the view's own projection places them, in
    // name order, each with the slot its position stands for; a view that draws nothing, or no projection, lists none;
    // listing them changes nothing.
    private static void D03CAnchorPlacesFollowTheStrip()
    {
        var demo = new SolvingDemo(Atlas);
        SolvingState state = demo.State;
        var project = CoreModel.Projector(() => CoreView.Default(1.5));
        var (target, a, b, wanted) = (state.Target, state.BufferA, state.BufferB, state.WantedAt);
        var listed = CoreModel.AnchorPlaces(state, project);
        var drawn = StripAnchors.Of(state, project);
        Check(drawn.Count > 0, "the sample strip draws no anchor in the default view");
        Equal(string.Join(",", listed.Select(anchor => anchor.Name)), string.Join(",", drawn.Keys.OrderBy(k => k, StringComparer.Ordinal)), "the listed anchors");
        foreach (var anchor in listed)
        {
            var (x, y, onPiece) = drawn[anchor.Name];
            Check(anchor.X == x && anchor.Y == y && anchor.OnPiece == onPiece, $"{anchor.Name}: listed at {anchor.X}, {anchor.Y}, drawn at {x}, {y}");
            Check(anchor.X is >= 0 and <= 1 && anchor.Y is >= 0 and <= 1, $"{anchor.Name} is off the view");
            int? position = anchor.Name switch
            {
                "target" => state.Target, "buffer_a" => state.BufferA, "buffer_b" => state.BufferB, "wanted" => state.WantedAt,
                "next" => state.Next is { } next ? state.Where(next.Piece) : null, _ => null,
            };
            Check(position != null, $"{anchor.Name} has no position");
            Equal(anchor.Slot, CoreModel.Slot(state.Orbit, position!.Value), anchor.Name + "'s slot");
            Check(anchor.Slot is >= 0 and < CorePlaces.Slots, $"{anchor.Name} names slot {anchor.Slot}");
        }
        if (state.Target is int t && project(state.Orbit, t) != null)
            Check(listed.Any(anchor => anchor.Name == "target"), "the Target's anchor is drawn but not listed");
        Check(CoreModel.AnchorPlaces(state, null).Count == 0, "anchors are listed with no projection");
        Check(CoreModel.AnchorPlaces(state, CoreModel.Projector(() => null)).Count == 0, "anchors are listed for a view that is not drawn");
        Check(CoreModel.AnchorPlaces(state, CoreModel.Projector(() => new CoreView(CoreView.Identity, .76, .82, 1.18, 400, 1))).Count == 0,
            "anchors are listed off the pane");
        Check(state == demo.State && state.Target == target && state.BufferA == a && state.BufferB == b && state.WantedAt == wanted,
            "listing the anchors changed the strip");
    }
}
