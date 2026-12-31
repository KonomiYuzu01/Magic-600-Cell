# K2: the host's half of "Import from 0.4"

Status: in work. The window's half (the menu row and its words) is another package.

## What must never happen

Written before the code. Each line has a test of its number in `renderer/bridge/host/tests/import.rs`.

| No. | Never |
| --- | --- |
| N1 | A byte, a time or a name in the 0.4 folder changes, whatever ends the import. |
| N2 | A part of a solve stands at the new place, or anything is left beside it or in the temporary folder: after a stop at any step, a refusal, a write that fails or a full disk. |
| N3 | The new solve differs from the head of the 0.4 solve in a label or a protected orbit, or offers an undo to before the import. |
| N4 | An import has no receipt or two, or its receipt says other than what stands on the disk. A stop that comes too late says so. |
| N5 | The open solve is changed, closed or made to wait. |
| N6 | Anything that is there is replaced, or a solve is made in the 0.4 folder, in the open solve or in a research session. |
| N7 | A foreign or damaged file, or a solve that 0.4 has open, gives a solve. |
| N8 | The same solve is imported a second time without the solver's word. |
| N9 | Something is told as taken over that the new solve only keeps in its record. |
