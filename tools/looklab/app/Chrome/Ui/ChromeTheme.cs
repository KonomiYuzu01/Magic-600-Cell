using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The Godot Theme generated at run time from one resolved token set (ADR-D01.33). Product code and Look Lab
// name tokens only; no colour, size or face is written anywhere else. In `plain` it is made of the tokens alone. In any other style the same
// names ask that style (Wear), and the boxes of the shared controls are its forms (Style/Forms/Controls.cs), which also follows a change of the style.
public static class ChromeTheme
{
    public static Color C(this TokenSet t, string token, float alpha = 1)
    {
        Rgb c = t.Colour(token);
        return new Color((float)c.R, (float)c.G, (float)c.B, alpha);
    }

    public static int Px(this TokenSet t, string token) => (int)t.Size(token);

    public static Font Face(TokenSet t, string role, bool bold = false)
    {
        TypeRole type = t.System.Type[role];
        if (ChromeFonts.Face(type, bold) is { } installed)
            return type.Tabular ? new FontVariation { BaseFont = installed, OpentypeFeatures = new Godot.Collections.Dictionary { { TextServerManager.GetPrimaryInterface().NameToTag("tnum"), 1 } } } : installed;
        var system = new SystemFont { FontNames = type.Faces.ToArray(), FontWeight = bold ? 600 : 400, AllowSystemFallback = true,
            Antialiasing = TextServer.FontAntialiasing.Gray, Hinting = TextServer.Hinting.Light, SubpixelPositioning = TextServer.SubpixelPositioning.Auto };
        if (!type.Tabular) return system;
        // Number fields use tabular figures (ADR-D01.47).
        var features = new Godot.Collections.Dictionary { { TextServerManager.GetPrimaryInterface().NameToTag("tnum"), 1 } };
        return new FontVariation { BaseFont = system, OpentypeFeatures = features };
    }

    // What the theme is made of: the tokens, or a style that answers in front of them. The names are the tokens' in both.
    internal readonly record struct Wear(TokenSet Tokens, StyleLook? Look)
    {
        public bool Lines => Look?.Lines ?? Tokens.Lines;
        public bool HighContrast => Tokens.HighContrast;
        // The style draws the ground of the window itself: what lies on it has no ground of its own.
        public bool Ground => Look is { Below.Count: > 0 };
        // "cut" and "square" have no flat box that is cut: a style that draws it has a form.
        public bool Square => Look != null ? Look.Corner == "square" : Tokens.Lines;
        public Color C(string token, float alpha = 1)
        {
            if (Look == null) return Tokens.C(token, alpha);
            Rgb c = Look.Ink(token); return new Color((float)c.R, (float)c.G, (float)c.B, alpha);
        }
        public int Px(string token) => Look == null ? Tokens.Px(token) : (int)Look.Size(token);
        public double TypeSize(string role, string step) => Look == null ? Tokens.TypeSize(role, step) : Look.Type($"{role}.{step}").Size;
    }
    private static Font Face(Wear t, string role, bool bold = false) => Face(t.Tokens, role, bold);
    private static Font Face(Wear t, TextRole role)
    {
        TextLook look = t.Look!.Type(role); Font font = Face(t.Tokens, look.Face, look.Weight >= 600); int between = (int)Math.Round(t.Look.Spacing(role) * look.Size);
        return between == 0 ? font : new FontVariation { BaseFont = font, SpacingGlyph = between };
    }

    public static StyleBoxFlat Box(TokenSet t, string background, string? border = null, string radius = "radius.control", int pad = -1, int borderWidth = -1) => Box(new Wear(t, null), background, border, radius, pad, borderWidth);

    private static StyleBoxFlat Box(Wear t, string background, string? border = null, string radius = "radius.control", int pad = -1, int borderWidth = -1)
    {
        // Lines: every cell has a hairline and square corners. Tone: no border on a plain surface, depth from the tone step, soft corners.
        bool plain = !t.Lines && !t.HighContrast && borderWidth < 0 && border is "control.border" or "panel.border";
        if (plain && background == "panel.background") background = "control.background";
        if (plain) border = null;
        var box = new StyleBoxFlat { BgColor = t.C(background), AntiAliasing = !t.Lines };
        int width = border == null ? 0 : borderWidth >= 0 ? borderWidth : t.Px("border.width");
        box.SetBorderWidthAll(width);
        if (border != null) box.BorderColor = t.C(border);
        box.SetCornerRadiusAll(t.Square ? 0 : t.Px(radius) * 2);
        int p = pad >= 0 ? pad : t.Px("space.2");
        box.ContentMarginLeft = p + t.Px("space.1"); box.ContentMarginRight = p + t.Px("space.1"); box.ContentMarginTop = p; box.ContentMarginBottom = p;
        return box;
    }

    private static StyleBoxFlat Edge(Wear t, string background, string border, Side side)
    {
        var box = new StyleBoxFlat { BgColor = t.C(background), BorderColor = t.C(border), AntiAliasing = false };
        box.SetBorderWidth(side, t.Lines || t.HighContrast ? t.Px("border.width") : 0);
        box.SetContentMarginAll(0);
        return box;
    }

    public static Theme Build(TokenSet t) => ControlWear.Made(t);

    // Every box as it is without a form.
    internal static Theme Flat(Wear t)
    {
        ChromeIcons.EmptySize = t.Px("icon.large") * 2;
        var theme = new Theme { DefaultFont = Face(t, "ui"), DefaultFontSize = (int)t.TypeSize("ui", "body") };
        int s1 = t.Px("space.1"), s2 = t.Px("space.2"), s3 = t.Px("space.3"), control = t.Px("control.height");
        Color text = t.C("text"), dim = t.C("text.dim"), off = t.C("text.off");

        // Borders before shadows, no nested cards: a panel is a flat surface with one line.
        theme.SetStylebox("panel", "Panel", Box(t, "panel.background", null, "radius.panel", 0));
        theme.SetStylebox("panel", "PanelContainer", Box(t, "panel.background", null, "radius.panel", 0));
        foreach ((string name, Side side) in new[] { ("BarTop", Side.Bottom), ("BarBottom", Side.Top), ("DockLeft", Side.Right), ("DockRight", Side.Left), ("DockBottom", Side.Top) })
        {
            theme.SetTypeVariation(name, "PanelContainer");
            theme.SetStylebox("panel", name, Edge(t, !t.Lines && name.StartsWith("Bar", StringComparison.Ordinal) ? "control.background" : "panel.background", "panel.border", side));
        }
        theme.SetTypeVariation("FrameGround", "PanelContainer"); theme.SetStylebox("panel", "FrameGround", Box(t, "window.background", null, "radius.panel", 0));
        theme.SetTypeVariation("ViewFrame", "PanelContainer"); theme.SetStylebox("panel", "ViewFrame", Box(t, "window.background", "panel.border", "radius.panel", 0));
        theme.SetTypeVariation("StripGround", "PanelContainer"); theme.SetStylebox("panel", "StripGround", Box(t, "strip.ground", "panel.border", "radius.panel", 0, t.Px("border.width")));
        theme.SetTypeVariation("RailGround", "PanelContainer"); theme.SetStylebox("panel", "RailGround", Box(t, "rail.ground", "panel.border", "radius.panel", 0, t.Px("border.width")));
        theme.SetTypeVariation("FrameOpen", "PanelContainer"); theme.SetStylebox("panel", "FrameOpen", new StyleBoxEmpty());
        // A seat of a plan, one that is a single line (the bar, the keys), and one that is open over others.
        foreach (string name in new[] { "SeatGround", "SeatLine" }) { theme.SetTypeVariation(name, "PanelContainer"); theme.SetStylebox("panel", name, Box(t, "panel.background", null, "radius.panel", 0)); }
        theme.SetTypeVariation("SeatDrawer", "PanelContainer"); theme.SetStylebox("panel", "SeatDrawer", Edge(t, "panel.background", "panel.border", Side.Left));
        foreach ((string open, string edge) in new[] { ("ViewFrameOpen", "panel.border"), ("ViewFrameOpenFocus", "control.focus") })
        {
            StyleBoxFlat box = Box(t, "window.background", edge, "radius.panel", 0, t.Px("border.width")); box.DrawCenter = false;
            theme.SetTypeVariation(open, "PanelContainer"); theme.SetStylebox("panel", open, box);
        }
        theme.SetTypeVariation("ViewFrameFocus", "PanelContainer"); theme.SetStylebox("panel", "ViewFrameFocus", Box(t, "window.background", "control.focus", "radius.panel", 0));
        // The two tracks of the bar cut off what stands out of them.
        theme.SetTypeVariation("BarTrack", "ScrollContainer"); theme.SetStylebox("panel", "BarTrack", new StyleBoxEmpty());
        // On the style's own ground each of them leaves what stands in it where it is, and a part keeps a little of the ground round itself.
        if (t.Ground)
        {
            foreach (string name in new[] { "SeatGround", "SeatLine", "BarTop", "BarBottom", "RailGround", "StripGround", "ViewFrame", "ViewFrameFocus", "ViewFrameOpen", "ViewFrameOpenFocus" })
            {
                var clear = new StyleBoxEmpty(); foreach (Side side in new[] { Side.Left, Side.Top, Side.Right, Side.Bottom }) clear.SetContentMargin(side, theme.GetStylebox("panel", name).GetContentMargin(side)); theme.SetStylebox("panel", name, clear);
            }
            // A key has its slot and its shadow round it, which the edge of a track would cut off.
            StyleBox tracks = theme.GetStylebox("panel", "BarTrack"); tracks.ContentMarginTop = tracks.ContentMarginBottom = (int)Math.Round(3 * t.Tokens.DisplayScale);
            // So has a cap in the line of the keys, and its words stand that much further from it than the letters of a flat one (KeyRowBar).
            theme.SetConstant("separation", KeyRowBar.Part, t.Px("space.3")); theme.SetConstant("between", KeyRowBar.Part, 2 * t.Px("space.3"));
            int beside = (int)t.Look!.Size("gap"); StyleBox seat = theme.GetStylebox("panel", "SeatGround"), low = theme.GetStylebox("panel", "SeatLine");
            seat.ContentMarginLeft = seat.ContentMarginRight = low.ContentMarginLeft = low.ContentMarginRight = beside; seat.ContentMarginTop = seat.ContentMarginBottom = beside * 2 / 3;
        }
        // ADR-D01.77: each surface the design system's layers name has a style of its own, so the art line repaints it alone.
        // They draw as their parts drew before: the key map's body as an overlay, the others on their parents' ground.
        theme.SetTypeVariation("KeyMapBody", "PanelContainer"); theme.SetStylebox("panel", "KeyMapBody", Box(t, "popup.background", "popup.border", "radius.control", s3));
        foreach (string clear in new[] { "HelpPlate", "LearnGround", "EmptyState" }) { theme.SetTypeVariation(clear, "PanelContainer"); theme.SetStylebox("panel", clear, new StyleBoxEmpty()); }
        // A cap of a key, the clock of the bar and a sign on a view are chips, the finder, the number of changes and the way to a part are tools, and the band is a line of
        // the window, until a style gives them a form.
        foreach ((string name, string kin) in new[] { ("KeyCap", "Chip"), ("BarClock", "Chip"), ("BarFinder", "ToolButton"), ("BarChanges", "ToolButton"), ("ToolKey", "ToolButton"), (ControlSlots.SmallKey, "ToolButton"), ("ViewMark", "Chip"), ("BandGround", "BarTop"), ("KeyCapLabel", "CodeLabel"), ("BarClockLabel", "CodeLabel"), ("SheetTitle", "TitleLabel"), ("QuestionTitle", "TitleLabel") }) theme.SetTypeVariation(name, kin);
        theme.SetTypeVariation("Chip", "PanelContainer"); theme.SetStylebox("panel", "Chip", Box(t, "panel.background", "panel.border", "radius.control", s1));
        var rowBox = Box(t, t.Lines ? "panel.background" : "popup.background", null, "radius.control", s1);
        if (t.Lines) { rowBox.BorderColor = t.C("separator"); rowBox.SetBorderWidth(Side.Bottom, t.Px("border.width")); }
        theme.SetTypeVariation("Row", "PanelContainer"); theme.SetStylebox("panel", "Row", rowBox);
        // A readout cell of the instrument strip: an inset cell with a caption glyph and a number in the code face.
        var cell = Box(t, "field.background", "control.border", "radius.control", 0); cell.ContentMarginLeft = s2; cell.ContentMarginRight = s2;
        theme.SetTypeVariation("ReadoutCell", "PanelContainer"); theme.SetStylebox("panel", "ReadoutCell", cell);
        theme.SetTypeVariation("GalleryCell", "PanelContainer"); theme.SetStylebox("panel", "GalleryCell", Box(t, "window.background", "panel.border", "radius.panel", s2));
        var rowOn = Box(t, "control.pressed", null, "radius.control", s1); rowOn.BorderColor = t.C("accent.base"); rowOn.SetBorderWidth(Side.Left, t.Px("focus.width"));
        theme.SetTypeVariation("RowSelected", "PanelContainer"); theme.SetStylebox("panel", "RowSelected", rowOn);
        theme.SetTypeVariation("OverlayBox", "PanelContainer"); theme.SetStylebox("panel", "OverlayBox", Box(t, "popup.background", "popup.border", "radius.control", s3));
        // Every script-drawn area carries a frame by its recorded author class (ADR-D01.4 item 4): a built-in tool
        // the mark alone, the solver's own script a thin border, anything else a patterned border (ScriptFrames).
        theme.SetTypeVariation("ScriptFrame", "PanelContainer"); theme.SetStylebox("panel", "ScriptFrame", Box(t, "panel.background", "script.frame", "radius.panel", s2, t.Px("border.width")));
        theme.SetTypeVariation("ScriptFrameBuiltIn", "PanelContainer"); theme.SetStylebox("panel", "ScriptFrameBuiltIn", Box(t, "panel.background", null, "radius.panel", s2));
        theme.SetTypeVariation("ScriptFrameOther", "PanelContainer"); theme.SetStylebox("panel", "ScriptFrameOther", Box(t, "panel.background", null, "radius.panel", s2));

        foreach (string type in new[] { "Button", "OptionButton", "MenuButton", "CheckButton", "CheckBox" })
        {
            bool flat = type is "CheckButton" or "CheckBox";
            theme.SetStylebox("normal", type, flat ? new StyleBoxEmpty() : Box(t, "control.background", "control.border"));
            theme.SetStylebox("hover", type, flat ? new StyleBoxEmpty() : Box(t, "control.hover", "control.border"));
            theme.SetStylebox("pressed", type, flat ? new StyleBoxEmpty() : Box(t, "control.pressed", "accent.base"));
            theme.SetStylebox("hover_pressed", type, flat ? new StyleBoxEmpty() : Box(t, "control.pressed", "accent.base"));
            theme.SetStylebox("disabled", type, flat ? new StyleBoxEmpty() : Box(t, "panel.background", "control.border"));
            var focus = Box(t, "panel.background", "control.focus", "radius.control", -1, t.Px("focus.width")); focus.DrawCenter = false;
            theme.SetStylebox("focus", type, focus);
            theme.SetColor("font_color", type, text); theme.SetColor("font_hover_color", type, text); theme.SetColor("font_pressed_color", type, text);
            theme.SetColor("font_hover_pressed_color", type, text); theme.SetColor("font_focus_color", type, text); theme.SetColor("font_disabled_color", type, off);
            theme.SetConstant("h_separation", type, s2);
        }
        // A tool button: no box at rest, the accent line when it is the active choice.
        foreach (string name in new[] { "ToolButton", "TabButton" })
        {
            theme.SetTypeVariation(name, "Button");
            var rest = new StyleBoxFlat { DrawCenter = false }; rest.SetContentMarginAll(s2); rest.ContentMarginLeft = s3; rest.ContentMarginRight = s3;
            var hover = Box(t, "control.hover", null); hover.ContentMarginLeft = s3; hover.ContentMarginRight = s3;
            var on = new StyleBoxFlat { BgColor = t.C("control.background"), BorderColor = t.C("accent.base"), AntiAliasing = false };
            on.SetContentMarginAll(s2); on.ContentMarginLeft = s3; on.ContentMarginRight = s3;
            on.SetBorderWidth(name == "TabButton" ? Side.Bottom : Side.Left, t.Px("focus.width"));
            theme.SetStylebox("normal", name, rest); theme.SetStylebox("hover", name, hover); theme.SetStylebox("pressed", name, on);
            theme.SetStylebox("hover_pressed", name, on); theme.SetStylebox("disabled", name, rest);
            theme.SetColor("font_color", name, dim); theme.SetColor("font_pressed_color", name, text); theme.SetColor("font_hover_color", name, text);
        }

        // Inspector fields: a caption that resets on a click, and a value that is dragged or typed.
        foreach (string name in new[] { "FieldCaption", "FieldFact", "FieldValue" })
        {
            theme.SetTypeVariation(name, "Button");
            StyleBoxFlat rest = name == "FieldValue" ? Box(t, "field.background", null, "radius.control", s1) : new StyleBoxFlat { DrawCenter = false };
            if (name != "FieldValue") rest.SetContentMarginAll(s1);
            StyleBoxFlat over = name == "FieldFact" ? rest : Box(t, "control.hover", null, "radius.control", s1);
            theme.SetStylebox("normal", name, rest); theme.SetStylebox("hover", name, over); theme.SetStylebox("pressed", name, over); theme.SetStylebox("disabled", name, rest);
            theme.SetColor("font_color", name, name == "FieldCaption" ? dim : text); theme.SetColor("font_hover_color", name, text); theme.SetColor("font_pressed_color", name, text);
        }

        // An entry of a radial menu: a raised box that takes the accent border under the pointer.
        theme.SetTypeVariation("RadialButton", "Button");
        // The one button that starts the work of its part: a button like the others, until a style gives it a form.
        theme.SetTypeVariation(ControlSlots.MainButton, "Button"); theme.SetTypeVariation(ControlSlots.MainTool, "ToolButton");
        theme.SetStylebox("normal", "RadialButton", Box(t, "popup.background", "panel.border", "radius.control", s2));
        theme.SetStylebox("hover", "RadialButton", Box(t, "control.hover", "accent.base", "radius.control", s2));
        theme.SetStylebox("pressed", "RadialButton", Box(t, "control.pressed", "accent.base", "radius.control", s2));

        foreach (string type in new[] { "LineEdit", "TextEdit", "CodeEdit" })
        {
            theme.SetStylebox("normal", type, Box(t, "field.background", "control.border"));
            theme.SetStylebox("focus", type, Box(t, "field.background", "control.focus"));
            theme.SetStylebox("read_only", type, Box(t, "panel.background", "control.border"));
            theme.SetColor("font_color", type, text); theme.SetColor("font_placeholder_color", type, off); theme.SetColor("caret_color", type, t.C("accent.strong"));
            theme.SetColor("selection_color", type, t.C("selection.background", .45f)); theme.SetColor("font_uneditable_color", type, dim);
        }
        foreach (string type in new[] { "TextEdit", "CodeEdit" })
        {
            theme.SetFont("font", type, Face(t, "code")); theme.SetFontSize("font_size", type, (int)t.TypeSize("code", "body"));
            // The outside review's U-3: a document that is only read is still read. A text box names its read-only colour
            // font_readonly_color (a line edit's is font_uneditable_color), so without it the engine's half-clear grey
            // was drawn, pale on the panel's ground. The read-only ground and the pane's own line say that it is not edited.
            theme.SetColor("font_readonly_color", type, text);
            // Where a key stands out far brighter than what is read, the line of the caret is no key's ground: its words would be lost on it.
            theme.SetColor("background_color", type, t.C("field.background")); theme.SetColor("current_line_color", type, t.Ground ? ChromeBody.Engine(t.Look!.Ink("accent.line")) with { A = .12f } : t.C("control.background"));
            theme.SetColor("line_number_color", type, off);
        }
        theme.SetConstant("minimum_character_width", "LineEdit", 4);

        theme.SetColor("font_color", "Label", text);
        foreach ((string name, string colour, string role, string step, bool bold) in new[] {
            ("DimLabel", "text.dim", "ui", "small", false), ("MicroLabel", "text.dim", "ui", "micro", false), ("TitleLabel", "text", "ui", "title", true),
            ("HeadingLabel", "text", "ui", "heading", true), ("ContentLabel", "text", "content", "body", false), ("CodeLabel", "text", "code", "body", false),
            ("AccentLabel", "accent.strong", "ui", "small", true), ("ReadoutLabel", "text", "code", "small", false) })
        {
            theme.SetTypeVariation(name, "Label"); theme.SetColor("font_color", name, t.C(colour));
            theme.SetFont("font", name, Face(t, role, bold)); theme.SetFontSize("font_size", name, (int)t.TypeSize(role, step));
        }
        // A style may give the eight roles of text another face, weight and spacing, and a title another size.
        if (t.Look is { } worn)
        {
            theme.DefaultFont = Face(t, TextRole.Value);
            foreach ((string name, TextRole role) in new[] { ("DimLabel", TextRole.Label), ("MicroLabel", TextRole.Hint), ("TitleLabel", TextRole.Title), ("HeadingLabel", TextRole.Heading), ("ContentLabel", TextRole.Body), ("CodeLabel", TextRole.Code), ("TextEdit", TextRole.Code), ("CodeEdit", TextRole.Code) })
            {
                theme.SetFont("font", name, Face(t, role)); theme.SetFontSize("font_size", name, (int)worn.Type(role).Size);
            }
            // A sheet has its own title, and a question stands in the face of what is read, where the style says how large they are.
            foreach ((string name, string element, TextRole role) in new[] { ("SheetTitle", "el.sheet", TextRole.Title), ("QuestionTitle", "el.question", TextRole.Body) })
                if (worn.Form(element) is IControlForm { Letters: { } letters }) { theme.SetFont("font", name, Face(t, role)); theme.SetFontSize("font_size", name, letters); }
        }

        var slider = new StyleBoxFlat { BgColor = t.C("field.background"), BorderColor = t.C("control.border"), AntiAliasing = false };
        slider.SetBorderWidthAll(t.Px("border.width")); slider.ContentMarginTop = t.Px("slider.height") / 2f; slider.ContentMarginBottom = t.Px("slider.height") / 2f;
        var fill = new StyleBoxFlat { BgColor = t.C("slider.fill"), AntiAliasing = false };
        foreach (string type in new[] { "HSlider", "VSlider" })
        {
            theme.SetStylebox("slider", type, slider); theme.SetStylebox("grabber_area", type, fill); theme.SetStylebox("grabber_area_highlight", type, fill);
        }
        theme.SetStylebox("background", "ProgressBar", slider); theme.SetStylebox("fill", "ProgressBar", fill);

        var grabber = new StyleBoxFlat { BgColor = t.C("scrollbar.grabber"), AntiAliasing = false };
        grabber.SetContentMarginAll(t.Px("scrollbar.width") / 2f);
        // The outside review's clipping findings (U-4 and the like): a bar is as wide as its track's margins, not as its
        // grabber's, so an empty track left every bar with no width and what scrolled looked cut. The track stays
        // undrawn and keeps scrollbar.width across for the grabber.
        var track = new StyleBoxEmpty(); track.SetContentMarginAll(t.Px("scrollbar.width") / 2f);
        foreach (string type in new[] { "HScrollBar", "VScrollBar" })
        {
            theme.SetStylebox("scroll", type, track); theme.SetStylebox("grabber", type, grabber);
            theme.SetStylebox("grabber_highlight", type, grabber); theme.SetStylebox("grabber_pressed", type, fill);
        }

        var line = new StyleBoxLine { Color = t.C("separator"), Thickness = t.Px("border.width") };
        theme.SetStylebox("separator", "HSeparator", line); theme.SetConstant("separation", "HSeparator", s2);
        theme.SetStylebox("separator", "VSeparator", new StyleBoxLine { Color = t.C("separator"), Thickness = t.Px("border.width"), Vertical = true });
        theme.SetConstant("separation", "VSeparator", s2);
        foreach (string type in new[] { "HSplitContainer", "VSplitContainer" })
        {
            theme.SetConstant("separation", type, t.Px("border.width")); theme.SetConstant("minimum_grab_thickness", type, s3);
            theme.SetConstant("autohide", type, 1);
            theme.SetStylebox("split_bar_background", type, new StyleBoxFlat { BgColor = t.C(t.Lines ? "panel.border" : "window.background") });
            if (!t.Lines) theme.SetConstant("separation", type, s1);
        }
        theme.SetConstant("separation", "VBoxContainer", s2); theme.SetConstant("separation", "HBoxContainer", s2);
        if (t.Ground)
        {
            int apart = Math.Max(s2, (int)t.Look!.Size("gap")); theme.SetConstant("separation", "HBoxContainer", apart); theme.SetConstant("h_separation", "HFlowContainer", apart); theme.SetConstant("v_separation", "HFlowContainer", apart);
        }
        // Words that are cut into the ground have its shadow on their upper edge.
        if (!t.HighContrast) (t.Look?.Form("window") as GraphiteBlock)?.Engrave(theme);
        foreach (string side in new[] { "margin_left", "margin_right", "margin_top", "margin_bottom" }) theme.SetConstant(side, "MarginContainer", s3);

        foreach (string type in new[] { "PopupMenu", "PopupPanel", "TooltipPanel" })
            theme.SetStylebox("panel", type, Box(t, type == "TooltipPanel" ? "tooltip.background" : "popup.background", "popup.border", "radius.control", s2));
        theme.SetStylebox("hover", "PopupMenu", Box(t, "selection.background", null, "radius.control", 0));
        theme.SetColor("font_color", "PopupMenu", text); theme.SetColor("font_hover_color", "PopupMenu", t.C("selection.text"));
        theme.SetColor("font_color", "TooltipLabel", text);
        foreach (string type in new[] { "Tree", "ItemList" })
        {
            theme.SetStylebox("panel", type, Box(t, "panel.background", null, "radius.panel", 0));
            theme.SetStylebox("selected", type, Box(t, "selection.background", null, "radius.control", 0));
            theme.SetStylebox("selected_focus", type, Box(t, "selection.background", null, "radius.control", 0));
            theme.SetStylebox("cursor", type, new StyleBoxEmpty()); theme.SetStylebox("cursor_unfocused", type, new StyleBoxEmpty());
            theme.SetStylebox("hovered", type, Box(t, "control.hover", null, "radius.control", 0));
            // K2 gap 26w: a row that is selected and under the pointer has a box and a colour of its own. Without them the engine drew
            // white words on a half-clear white, which nobody reads on a light panel; so with the words of a row under the pointer.
            foreach (string box in new[] { "hovered_selected", "hovered_selected_focus" }) theme.SetStylebox(box, type, Box(t, "selection.background", null, "radius.control", 0));
            theme.SetColor("font_hovered_selected_color", type, t.C("selection.text"));
            foreach (string colour in new[] { "font_hovered_color", "font_hovered_dimmed_color" }) theme.SetColor(colour, type, text);
            theme.SetColor("font_color", type, text); theme.SetColor("font_selected_color", type, t.C("selection.text"));
            theme.SetColor("guide_color", type, t.C("separator", .5f));
            theme.SetConstant("v_separation", type, Math.Max(0, t.Px("row.height") - (int)t.TypeSize("ui", "body") - s2));
        }
        theme.SetConstant("minimum_height", "ControlRow", control);
        return theme;
    }
}
