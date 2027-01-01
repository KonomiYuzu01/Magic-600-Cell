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

    # Two steps are kept in the row, and Esc gives the keys back to the view and keeps them.
    key("F3")
    key("L")
    see("steps.loose")
    key("Shift+Equal")
    gone("steps.loose")
    see("steps.step.0")
    key("L")
    see("steps.loose")
    key("Shift+Equal")
    gone("steps.loose")
    key("Ctrl+K")
    write("> operation.phase.edit")
    key("Enter")
    key("End")
    see("steps.step.1", focused=True)
    key("Escape")
    see("steps.step.1", focused=False)

    press("window.dockRail_history")
    see("window.dockRail_history", on=True)
    see("history.show", words="Moves")
    shot("History has the turn and its undo; the two steps stand in Steps")

    close()
