Attribute VB_Name = "NativeRelativeRange"
Option Explicit
Public Sub ProbeRelativeRange()
    Dim baseRange As Range
    Set baseRange = Range("C3:D4")
    Cells(1, 1) = baseRange.Range("A1").Address
    Cells(2, 1) = baseRange.Range("C3,E5").Address
    Cells(3, 1) = baseRange.Range("A1", "B2").Address
    Cells(4, 1) = baseRange.Range(Range("B2"), Range("C3")).Address
    Cells(5, 1) = baseRange.Range("A1", Range("E5")).Address
    Cells(6, 1) = baseRange.Range(Range("B2"), "C3").Address
    Cells(7, 1) = Range("C3,E5").Range("B2").Address
    Cells(8, 1) = baseRange.Parent.Name
    Cells(9, 1) = baseRange.Worksheet.Name
    On Error Resume Next
    Cells(10, 1) = baseRange.Range(baseRange.Cells(1, 1)).Address
    Cells(10, 2) = Err.Number
    Err.Clear
    Cells(11, 1) = baseRange.Range("XFD1048576").Address
    Cells(11, 2) = Err.Number
End Sub
