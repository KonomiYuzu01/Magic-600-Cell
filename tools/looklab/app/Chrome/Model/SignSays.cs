namespace Magic600.Chrome;

/// <summary>What a button with a sign says to a screen reader, which reads the name of a button and, where that is empty, its words. `drawn`: the sign has a
/// drawing; else the button has its words.</summary>
public static class SignSays
{
    // Words beside the sign, such as a number.
    public static string Beside(bool drawn, string sign, string words) => drawn ? sign + " " + words : "";
}
