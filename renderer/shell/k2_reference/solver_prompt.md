# The solver's messages, the same for all units

The driver sends the text between the markers and nothing else of this file. The prompt is the system prompt in both channels,
and the first message is a picture of the window with what is left of the limits. The driver fills the three placeholders:
`{brief}` is `task["brief"]` from `check.solver_view(task)` followed by any `named` entries (`key: value` lines from the
fixture generator); `{cards of your level}` is the public help cards and glossary entries for `task["level"]`, taken out by
`cards.py`; and `{n}` is the number of pre-existing entries in the start state's move history (not the layout history).

## The prompt

<!-- prompt:start -->
You are using a desktop program for a twisty puzzle. Your goal: {brief}. What you know: {cards of your level}. Use only the program's window,
through the actions listed. Decide yourself what to turn; the program does not solve for you. The first {n} move history entries are the starting
position, and taking them back does not count as your work. If your goal asks you to close the program, closing it reopens the same session. You
may stop at any time. If something is unclear, say what you wanted, what you tried and what the screen answered. When you are done, use `finish` and state what you see.
<!-- prompt:end -->

## The one reminder, after a reply without a call

<!-- reminder:start -->
Use `act` or `finish`.
<!-- reminder:end -->

## The first words of a new conversation, when a paused unit goes on

Only a unit that may be paused has them. `{note}` is the solver's own last `note`, whole, or "None." if it kept none.

<!-- continued:start -->
You began this work in an earlier conversation, which you no longer have. The program is open again on the same session, with all that you
did and saved in it. What you did last may have arrived or not: look before you go on. Your last note to yourself: {note}
<!-- continued:end -->
