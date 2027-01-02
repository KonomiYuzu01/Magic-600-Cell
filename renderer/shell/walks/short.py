"""The short walk through the real window, after each join (renderer/shell/walk.py): a turn and its undo, a lock that refuses, two kept steps, History,
and the end. Every step says what has to stand on the screen after it, so that a picture is only needed at its end."""
STATE = "M1"
LIMIT = 90


def walk():
    press("bar.workspace.solve")
    # The finder chooses the piece; its cell is the cap that the keys turn.
    key("Ctrl+K")
    write("O01.C1.ab")
    words("commandPalette.paletteQuery", "O01.C1.ab")
    key("Enter")
    words("frame.top.inspectorStrip", "O01.C1.ab")

    # One turn by key: the first press shows it, the second makes it. Undo takes it back.
    key("F3")
    see("session.undo", enabled=False)
    key("J")
    see("steps.loose")
    see("session.undo", enabled=False)
    key("J")
    gone("steps.loose")
    press("session.undo")
    see("session.undo", enabled=False)
    see("session.redo", enabled=True)

    # A closed layer that holds the piece refuses the same turn, and the refusal names it.
    key("Ctrl+K")
    write("> protection.layer.save Pieces")
    key("Enter")
    see("locks.layer.Pieces", closed=True)
    key("F3")
    key("J")
    see("steps.loose")
    key("J")
    words("steps.says", "Pieces is closed")
    see("session.undo", enabled=False)
    # One press of Esc does one thing: the panel over the views goes, then the turn that was refused.
    key("Escape")
    gone("locks.layer.Pieces")
    see("steps.loose")
    key("Escape")
    gone("steps.loose")

    # Two steps are kept in the row; Esc puts their preview away and keeps them.
    key("F3")
    key("L")
    see("steps.loose")
    key("Shift+Equal")
    gone("steps.loose")
    see("steps.step.0")
    # In a window of 1280x720 the row lies below the panel's edge from here on; the second step is looked for once the keys are in the row.
    key("L")
    key("Shift+Equal")
    key("Ctrl+K")
    write("> operation.phase.edit")
    key("Enter")
    key("End")
    see("steps.step.1", focused=True)
    key("Escape")
    words("commit.bar", "no preview")
    see("steps.step.0")
    see("steps.step.1")

    # History has the one turn, undone, and no step that the refusal left behind. Its state stands beside the present one.
    press("window.dockRail_history")
    words("history.entry.1.entryWords", "Turn 1 \u00b7 undone")
    gone("history.entry.2.entryWords")
    shot("History has the turn and its undo; the two steps stand in Steps")
    press("history.entry.1.entry.1")
    shot("the puzzle after the turn stands beside the present one")

    close()
