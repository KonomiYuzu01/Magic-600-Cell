using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

// The ADR-D02 fix round, group A3 (D02-18, R5 row 4): the heads that G1's, G9's and G8's twist sweeps adopt are sample
// states, so the contact-class tint binds and draws at every head, as the host binds it (JumbleHost.SetContact).
internal static partial class Program
{
    // Each sweep's base, the cap its K turns, and its two heads with their digests (make_d02_samples.py's SWEEPS and
    // SWEEP_DIGEST): K has order 3 at both caps, so a sweep cycles base, k1, k2, base.
    private static readonly (string Base, int Cap, (string State, string Digest)[] Heads)[] SweepHeads =
    {
        ("deep-2", 2, new[]
        {
            ("deep-2-k1", "5800244bef1ee96736caa6f1484c9e75314d0863361ffbcb0bfb28e59c0c7ec8"),
            ("deep-2-k2", "0f036ea7b5a8b121f6d5bdb8cf8527430a432639b4a6435bc2fa1de530630f45"),
        }),
        ("wj-ia-300", 91, new[]
        {
            ("wj-ia-300-k1", "bd67de8c22c645184924a2a0f2542ecd41531634e07df1293cce0b62f2c7bc61"),
            ("wj-ia-300-k2", "bf799456ede807dbffd5f5b6f9c366e9d899341d9431ac1265721d8b9cd0abce"),
        }),
    };

    // One full pass of a sweep (base, k1, k2, base, k1): each head binds by the digests the session gives (its state
    // digest and its two pose-array digests are a sample's), its pose ids are its style's, its contact graph is its own,
    // and the contact tint draws its pieces with a legend of entries, the class memory carried from head to head.
    private static void D02SweepHeadsBindAndTint()
    {
        using JsonDocument index = JsonDocument.Parse(Read("data/samples/jumble/states.json"));
        var listed = index.RootElement.GetProperty("states").EnumerateArray()
            .Select(s => (State: s.GetProperty("state").GetString()!, Digest: s.GetProperty("digest").GetString()!)).ToList();
        foreach (var (based, cap, heads) in SweepHeads)
        {
            var memory = new ContactClasses();
            var cycle = new[] { (based, "") }.Concat(heads).Concat(new[] { (based, "") }).Concat(heads.Take(1));
            foreach (var (state, pinned) in cycle)
            {
                string folder = "data/samples/jumble/" + state + "/";
                using JsonDocument header = JsonDocument.Parse(Read(folder + "state.json"));
                JsonElement digests = header.RootElement.GetProperty("digests");
                string digest = digests.GetProperty("adapter").GetString()!;
                if (pinned.Length > 0)
                {
                    Equal(digest, pinned, state + ": the head's digest");
                    Equal(header.RootElement.GetProperty("expected_digest").GetString(), pinned, state + ": the digest the builder checked");
                }
                // ShellJumble.Bind: the head's state digest names one sample (its key adds the two pose digests).
                Equal(listed.Count(s => s.Digest == digest), 1, state + ": samples with the head's digest");
                Equal(listed.Single(s => s.Digest == digest).State, state, state + ": the sample the head binds");
                PoseStyle style = PoseStyle.Read(Read(folder + "style.json"));
                ContactGraph contact = ContactGraph.Read(Read(folder + "contact.json"));
                string poses = Read(folder + "poses.json");
                using (JsonDocument read = JsonDocument.Parse(poses))
                {
                    Equal(read.RootElement.GetProperty("digest").GetString(), style.Digest, state + ": the pose ids' state");
                    Equal(read.RootElement.GetProperty("sha256").GetString(), digests.GetProperty("pose_ids_sha256").GetString(),
                        state + ": the pose ids the bind key names");
                }
                int[] poseOf = JumbleTint.Poses(poses, style.RowCount);
                // JumbleHost.Reclass: the graph is the bound style's, so the head has classes.
                Check(style.Digest == digest && contact.Digest == style.Digest && contact.Domains == style.Domains.Count,
                    state + ": the contact graph is not the bound style's");
                int[] classes = memory.Assign(contact, style.Domains);
                ProperColouring(contact, classes, state + " after " + based + "'s sweep");
                var (outline, fill) = JumbleTint.PerPose(TintMode.ContactClass, style, classes);
                byte[] pieces = JumbleTint.PerPiece(outline, poseOf);
                int tinted = pieces.Count(b => b != 0);
                Check(fill.All(b => b == 0), state + ": the contact tint wrote the fill channel");
                IReadOnlyList<TintLegendEntry> legend = JumbleTint.Legend(TintMode.ContactClass, style, classes);
                Check(tinted > 0 && legend.Count(e => e.Slot != null) > 0, state + ": the contact tint draws nothing");
                Equal((long)tinted, legend.Where(e => e.Slot != null).Sum(e => e.Pieces), state + ": the tinted pieces and the legend's classes");
                Equal(legend.Sum(e => e.Pieces), (long)poseOf.Length, state + ": the legend's pieces");
                string line = JumbleTint.Line(TintMode.ContactClass, legend);
                Check(line.StartsWith("Contact classes · 1 ", StringComparison.Ordinal) && line != JumbleTint.Unavailable(TintMode.ContactClass, true)
                    && line != JumbleTint.Unavailable(TintMode.ContactClass, false), state + ": the legend reads " + line);
            }
        }
    }
}
