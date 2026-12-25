Attribute VB_Name = "WorksheetArrayParityProbe"
Option Explicit

Public Sub WorksheetArrayParity()
    Dim items(-2 To -1) As Long
    items(-2) = 2
    items(-1) = 4
    Range("A1:C2").Value2 = items
    Debug.Print "row", Range("A1").Value2, Range("B1").Value2, IsError(Range("C1").Value2)
    Debug.Print "next-row", IsError(Range("A2").Value2), IsError(Range("B2").Value2)
    Range("E1:F1").Formula = Array("=A1+B1", "marker")
    Debug.Print "formula", Range("E1").Formula, Range("E1").Value2

    Range("H1,J1:K2").Value2 = "old"
    On Error Resume Next
    Range("H1,J1:K2").Value2 = items
    Debug.Print "multi-area", Err.Number, Range("H1").Value2, Range("J1").Value2, Range("K2").Value2
    Range("M1").Value2 = Err.Number
    Range("M2").Value2 = Range("H1").Value2
    Range("M3").Value2 = Range("J1").Value2
    Range("M4").Value2 = Range("K2").Value2
    On Error GoTo 0
End Sub

Public Sub CaptureMultiAreaArray()
    WorksheetArrayParity
    Dim matrix(3 To 4, -1 To 0) As Variant
    matrix(3, -1) = 11
    matrix(3, 0) = 12
    matrix(4, -1) = 21
    matrix(4, 0) = 22
    Range("P1:Q2,S1:T2").Value2 = "keep"
    On Error Resume Next
    Range("P1:Q2,S1:T2").Value2 = matrix
    Range("M5").Value2 = Err.Number
    Range("M6").Value2 = Range("Q2").Value2
    Range("M7").Value2 = Range("T2").Value2
    On Error GoTo 0
End Sub
