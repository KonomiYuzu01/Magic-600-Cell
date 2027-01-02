using System;
using Godot;

namespace Magic600.Chrome;

// What the frame has of its bar when a style lays it: the two tracks with what stands in them, `Row` at the left and `Right` with the tools of the host in it. All
// of it is made anew with each bar but `ChromeFrame.BarTools`, whose controls stand in every bar that follows.
public readonly record struct BarParts(ChromeFrame Frame, PanelContainer Bar, Control Tracks, HBoxContainer Row, HBoxContainer Right);

// The form of the part `bar` for a style that wants more than another look of each control. It is asked after the bar is made, takes no control away, and what it
// returns takes everything back before the next bar or the next style.
public interface IBarForm : IPartForm { IDisposable Lay(BarParts bar); }
