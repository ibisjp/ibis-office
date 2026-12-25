Attribute VB_Name = "FormatOptionalPlaceholdersParity"
Option Explicit

Public Sub ProbeFormatOptionalPlaceholders()
    On Error Resume Next
    Range("A1").Value2 = "[" & Format$(12, "0.##") & "]|" & Err.Number
    Err.Clear
    Range("A2").Value2 = "[" & Format$(0, "#.##") & "]|" & Err.Number
    Err.Clear
    Range("A3").Value2 = "[" & Format$(12.3, "0.") & "]|" & Err.Number
    Err.Clear
    Range("A4").Value2 = "[" & Format$(12.3, ".00") & "]|" & Err.Number
    Err.Clear
    Range("A5").Value2 = "[" & Format$(12.3, ".") & "]|" & Err.Number
    Err.Clear
    Range("A6").Value2 = "[" & Format$(12.3, "%") & "]|" & Err.Number
    Err.Clear
    Range("A7").Value2 = "[" & Format$(1234567, ",0") & "]|" & Err.Number
    Err.Clear
    Range("A8").Value2 = "[" & Format$(1234567, "0,") & "]|" & Err.Number
    Err.Clear
    Range("A9").Value2 = "[" & Format$(1234567, "0,,") & "]|" & Err.Number
    Err.Clear
    Range("A10").Value2 = "[" & Format$(1234567, "0,,0") & "]|" & Err.Number
    Err.Clear
    Range("A11").Value2 = "[" & Format$(1234567, "0,0,.00") & "]|" & Err.Number
    Err.Clear
    Range("A12").Value2 = "[" & Format$(1.2, "0.0E+##") & "]|" & Err.Number
    Err.Clear
    Range("A13").Value2 = "[" & Format$(12.3, "0.##"" kg""") & "]|" & Err.Number
    Err.Clear
    Range("A14").Value2 = "[" & Format$(12, "0.##"" kg""") & "]|" & Err.Number
    Err.Clear
    Range("A15").Value2 = "[" & Format$(1250, "0.0E+0") & "]|" & Err.Number
    Err.Clear
    Range("A16").Value2 = "[" & Format$(1250#, "0.0E+0") & "]|" & Err.Number
    Err.Clear
    Range("A17").Value2 = "[" & Format$(-1250#, "0.0E+0") & "]|" & Err.Number
    Err.Clear
    Range("A18").Value2 = "[" & Format$(-12.3, "$0.0;;""zero""") & "]|" & Err.Number
    Err.Clear
    Range("A19").Value2 = "[" & Format$(CDate(0), "General Date") & "]|" & Err.Number
    Err.Clear
    Range("A20").Value2 = "[" & Format$(CDate(0.000000001), "c") & "]|" & Err.Number
End Sub
