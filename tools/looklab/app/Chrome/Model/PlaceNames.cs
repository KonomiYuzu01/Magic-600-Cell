using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// K2: a piece and a place of the open solve by the names that the program reads and writes everywhere (docs: notation-names):
// O33.C64.d is a piece, @O33.C64.d the place that is its home, C64.0 a centre. The name is the lowest cell that holds the
// place and the letters of its region there; every cell has the same regions in the same order, so the letters are one table
// (host_names.json has the host's own, and a test there holds it against every place).
public static class PlaceNames
{
    public const int Regions = 433;
    private static readonly string[] Letters = (
        "0 acd abc ac acb abd ad ab abd abc ab a abd abc ab acb abc abc adb adb abd abd ab abc abd ab acd ac acd ac acb abc abc " +
        "abc abc adc adc ad ad adb abd abd abd abd acd acd ac acb acb acb acd ac acb adc ad adb adb adb adc ad adb acd adc acd a " +
        "abc acb abc abd ab abc adb abd abd ab ab adc adc adc ad adb abd abd abd acd acd acd ac acb abc abc abc acd acd ac ac " +
        "acb acb adc acd acd acd ad adb adc a ab ac abc ad adb adc ad abd acd a a bcd cd bc bca bcd bc c cba cbd cb cab cab cba " +
        "bd bdc bda bd d dbc dba db b bad bac ba bca bac bac bcd bc bca bac bdc bcd bcd bc bca bcd bc bca bca bca bda bad bad ba " +
        "bac bad ba bac bac bac bd bda bad bad bad bad bdc bd bda bdc bd bda bda bda bcd bdc bdc bdc bcd bcd bcd b bac bca bac " +
        "bad ba bac bda bad bad ba ba bdc bd bda bad bad bad bcd bc bca bac bac bac bcd bcd bc bc bca bca bdc bcd bcd bcd bd bda " +
        "bdc b ba bc bac bd bda bdc bd bad bcd b b dab dab dba cda cda dca cad ca cab cab cad cad ca cab cab cab cad ca cab dac " +
        "da dab dab dac dac da dab dab dab dac da dab cdb cdb cbd cbd cb cba cbd cb dcb dbc dbc db dba dbc db cd cd cdb cbd cbd " +
        "cbd cbd dc dcb dbc dbc dbc dbc cba cba cba cda cd cdb cdb cdb cad cad cda c cba cab cab cbd cb cba cdb cbd cbd cb cb " +
        "cda cd cdb cda cda cda cd cdb cbd cbd cbd cad cad cad ca cab cab cba cba cad cad ca ca cab cab cda cad cad cad cd cdb " +
        "cda c cb ca cab cd cdb cda cd cbd cad c c dba dba dba dca dc dcb dcb dcb dac dca dac d dba dab dab dbc db dba dcb dbc " +
        "dbc db db dac dac dac da dab dab dba dba dca dc dcb dca dca dca dc dcb dbc dbc dbc dac dac da da dab dab dca dac dac " +
        "dac dc dcb dca d db da dab dc dcb dca dc dbc dac d d").Split(' ');

    // The places of the open solve. Look Lab, the sample and a watched run have none, and say numbers.
    private static StripPlaces? places;
    public static void Take(StripPlaces? of) => places = of;

    public static string Spell(int? orbit, int lowest) => $"{(orbit is { } of ? OrbitAtlas.Name(of) + "." : "")}{CapNaming.Cell(lowest / Regions)}.{Letters[lowest % Regions]}";

    // The name, or the number while the places are not read.
    public static string Piece(int piece) => Known(piece) ?? piece.ToString(CultureInfo.InvariantCulture);
    public static string Place(int position) => Known(position) is { } name ? "@" + name : position.ToString(CultureInfo.InvariantCulture);
    public static string Listed(int piece) => Known(piece) ?? OrbitAtlas.Piece(piece);
    // The names of an orbit's places in the order of their cells, or none while the places are not read.
    public static IReadOnlyList<string> Of(int orbit)
    {
        if (places is not { } of) return Array.Empty<string>();
        if (named.Places != of || named.Orbit != orbit) named = (of, orbit, of.Positions(orbit).Select(at => of.Lowest(at)!.Value).Order().Select(slot => Spell(orbit, slot)).ToArray());
        return named.Names;
    }
    private static (StripPlaces? Places, int Orbit, IReadOnlyList<string> Names) named;
    public static string? Known(int piece) => places is { } of && of.Lowest(piece) is { } slot ? Spell(of.Orbit(piece), slot) : null;
}
