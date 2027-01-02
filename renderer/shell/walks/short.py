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
    see("commit.make", enabled=False)
    see("commit.cancel", enabled=False)
    see("steps.step.0")
    see("steps.step.1")

    # History has the turn, undone, above the start of the session, and no row that the refusal left behind. To go there is refused by the closed
    # layer as the turn was, and nothing moves.
    press("window.dockRail_history")
    words("history.row.0", "Turn")
    words("history.row.1", "Start of the session")
    gone("history.row.2")
    press("history.row.0")
    see("history.row.0", focused=True)
    key("Enter")
    words("window.frameNotice", "Pieces is closed")
    see("session.undo", enabled=False)
    shot("the turn stands undone in History and stays so; the two steps stand in Steps")

    close()
