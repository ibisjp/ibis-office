Attribute VB_Name = "RoundParityProbe"
Option Explicit

Public Sub ProbeRoundSubtypes()
    On Error Resume Next
    Range("A1").Value2 = TypeName(Round(CInt(3), 4))
    Range("A2").Value2 = TypeName(Round(CSng(1.25), 1))
    Range("A3").Value2 = TypeName(Round(1.225@, 2))
    Range("A5").Value2 = TypeName(Round(#1/2/2024 12:00:00 PM#))
    Range("A6").Value2 = TypeName(Round(Empty))
    Range("A7").Value2 = TypeName(Round(True))
    Range("A8").Value2 = TypeName(Round(Null))
    Err.Clear
    Range("B1").Value2 = Round(1E+300, 300)
    Range("B2").Value2 = Err.Number
    Err.Clear
    Range("B3").Value2 = Round(1.25, -1)
    Range("B4").Value2 = Err.Number
    Err.Clear
    Range("B5").Value2 = Round(1.23456789, 256)
    Range("B6").Value2 = Err.Number
    On Error GoTo 0
    Range("C1").Value2 = FirstRoundPrecisionError(1.25)
    Range("C2").Value2 = FirstRoundPrecisionError(CSng(1.25))
    Range("C3").Value2 = FirstRoundPrecisionError(1.25@)
    Range("C4").Value2 = FirstRoundPrecisionError(#1/2/2024 12:00:00 PM#)
    Range("C5").Value2 = FirstRoundPrecisionError(CInt(3))
    Range("C6").Value2 = FirstRoundPrecisionError(Empty)
    Range("C7").Value2 = FirstRoundPrecisionError(True)
End Sub

Private Function FirstRoundPrecisionError(ByVal number As Variant) As Long
    Dim precision As Long, result As Variant
    On Error Resume Next
    For precision = 0 To 310
        result = Round(number, precision)
        If Err.Number <> 0 Then
            FirstRoundPrecisionError = precision
            Exit Function
        End If
    Next precision
    FirstRoundPrecisionError = -1
End Function
