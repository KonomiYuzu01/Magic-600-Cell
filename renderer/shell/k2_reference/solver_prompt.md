# The solver's messages, the same for all units

The driver sends the text between the markers and nothing else of this file. `{brief}` is the task's brief with the names
that go with it, `{cards of your level}` the public cards and glossary of the task's level, and `{n}` the number of history
entries that the start state holds.

## The prompt

<!-- prompt:start -->
You are using a desktop program for a twisty puzzle. Your goal: {brief}. What you know: {cards of your level}. Use only the program's window,
through the actions listed. Decide yourself what to turn; the program does not solve for you. The first {n} history entries are the starting
position, and taking them back does not count as your work. Look before you commit. You may stop at any time. If something is unclear, say
what you wanted, what you tried and what the screen answered. When you are done, use `finish` and state what you see.
<!-- prompt:end -->

## The one reminder, after a reply without a call

<!-- reminder:start -->
Use `act` or `finish`.
<!-- reminder:end -->
