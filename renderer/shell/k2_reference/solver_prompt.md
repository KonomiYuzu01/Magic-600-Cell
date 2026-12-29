# The solver's messages, the same for all units

The driver sends the text between the markers and nothing else of this file. The prompt is the system prompt in both channels,
and the first message with a picture is that of the window with what is left of the limits. The driver fills the three placeholders:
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

## The last line of the prompt in run1 and run2

A line of its own behind the prompt, in the two formal runs only (owner, 26 December 2026).

<!-- formal:start -->
Use no macro from a file: a solve with an imported macro in it does not count here.
<!-- formal:end -->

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

## The entry: the prompt of the free time before the tasks

It is a conversation of its own, on a copy of the same session, and it is the same for every level but for the cards.

<!-- entry:start -->
You have just opened a desktop program for a twisty puzzle. What you know: {cards of your level}. Nobody has given you a task, and there is
nothing that you have to reach. Do what you would do if you had come to this program by yourself. Use only the program's window, through the
actions listed. You may stop at any time. When you have done what you wanted, use `finish` and state what you see.
<!-- entry:end -->

## The first message of the subscription's channel

Its client shows its tools only when a conversation has begun. This turn comes before the first picture, and nothing of it counts.

<!-- greeting:start -->
The first picture comes with the next message. Answer this one with the word "ready", and use no tool.
<!-- greeting:end -->

## The questions about how the program feels

They come after the entry or the task has ended, when nothing can be done any more: first about each of its fixed moments, with the picture of
that moment, and then about all of it. Each is one of the first two texts with the third behind it. The answers go into the evidence and
nowhere else.

<!-- moment:start -->
The picture shows the window at one moment of what you have just done.
<!-- moment:end -->

<!-- whole:start -->
This is about all that you have just done.
<!-- whole:end -->

<!-- questions:start -->
Answer in words, and use no tool. What did you expect? What happened? How was it? What would you do now?
<!-- questions:end -->

## The report on how the program feels

The last question of a task, the same for every level; the entry has none. `feel.json` holds the form, and `feel.py` takes the answer back. An
answer that does not fit is asked for once more, with what is wrong with it in place of `{what}`, in words that quote nothing of it.

<!-- report:start -->
One last thing, for the people who build this program: a report on how it feels in the hands. Think of a person who knew what you knew when
you began. Use no tool, and answer with one JSON object and nothing else. It has three lists.
`suggestions` holds at most 10 changes to the design, the weightiest first: how the window is laid out, how one finds one's way, what hands
and keys do, what is shown and said, and the rules behind these. Large changes are welcome, also one that would rebuild a whole part or turn
a rule of the design round. Each has `moment` (when it was), `seen` (what the picture showed, or a number or a note of yours), `feels` (what
this person feels there: "lost", "slowed", "tired", "bored" or "pleased"), `cause` (the likely cause), `change` (what you would change),
`size` ("large" if it rebuilds a part or changes a rule of the design, "small" if not), `rule` (the rule of the design that would have to
give way, in your own words, or "none"), `helped` (how one would see that it helped) and `gives_up` (true if this person would give up
there, false if not).
`broken` holds at most 20 things that are plainly broken; they take no place among the changes. Each has `moment`, `seen` and `expected`.
`keep` holds at most 20 things that feel right already and must not change. Each has `moment`, `seen` and `why`.
A list may be empty.
<!-- report:end -->

<!-- again:start -->
That is not the form yet: {what}. Answer once more with the whole JSON object and nothing else.
<!-- again:end -->
