# K2 owner stretch

You have **at most 30 minutes, including setup**. Play at your normal pace, even
if you are tired. You can stop at any time. A helper prepares a disposable
session, operates the recorder and shows you the results. You only use the
program window. The recorder still needs wiring and a rehearsal.

| Time | What to do |
| --- | --- |
| 0-2 min | The helper opens the disposable session, prepares a tiny scratch script with a planted error and starts recording. |
| 2-9 min | Read short help passages and type notes in separate bursts. Type and edit the script. Switch between keyboard and pointer, point to controls, press buttons, scroll and drag. |
| 9-23 min | Plan a small correction and a script idea. Run the script, wait for its output and fix the error. Switch to a new orbit, compare geometry, consider the end of its buffers, read the previews and commit once. |
| 23-30 min | Repeat the short actions as needed at your normal pace. The helper stops recording by minute 30 and closes the disposable session. |

Aim for five separately measured rows for each simple class the run may need.
Waits need none, because the run's own waits are measured. One complete episode suffices for each thinking class. The helper shows you the
longest measured row of every recorded class when you set the table. Review
those times, fill the needed null charges with generous seconds per unit, and
approve the SHA-256 of the complete table before the agent plays. Keep the
record as captured, including slow rows. If you stop early, any class with
insufficient evidence leaves a run that uses it **not provable**.

The helper records only the sequence number, class, unit count and measured
seconds. One unit is one character typed (including deletions), one word of
ordinary prose read, or one complete episode for any other class. Measure
typing and prose reading in natural bursts and keep each other action in its
own row. Keep private text, key identities and names out of the record.

The run and stretch are UTF-8 JSON Lines. Each action has `n` (starting at 1),
`class` and `units`. Every stretch row and every run `wait` row also has numeric
`seconds`. End each record with a footer containing `rows` (the action count)
and `sha256` (the digest of the bytes before the footer). At the end of the
run, the driver records its whole-file SHA-256 independently. Record genuine
product waits. Model latency, screenshots and driver pauses have no rows.

The helper gives the judge the approved table digest, the driver's run digest
and the host's counts of commits, previews and script starts. Each commit and
script start needs its own press or key row. The judge charges preview reading
from the host count and checks every stretch row of every used class against
the charge for that row's units. Waits use their measured duration. The report
gives exact hours as fractions or whole numbers, with the hours based on your
charges shown separately. It labels the result "played by an agent, timed by a
model of a person". It is a sum of charges with no predictive claim.
