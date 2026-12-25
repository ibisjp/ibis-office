Attribute VB_Name = "ProjectCellProbe"
Option Explicit

' Run in a fresh disposable workbook with no other workbooks open.
' Import this module and run ProjectCellsParity. Capture the Immediate window.
Private hits As Long

Public Function ProbeDoubleInput(ByVal n As Long) As Long
    hits = hits + 1
    ProbeDoubleInput = n * 2
End Function

Public Sub ProjectCellsParity()
    Dim priorEvents As Boolean, priorCalculation As Long
    priorEvents = Application.EnableEvents
    priorCalculation = Application.Calculation
    On Error GoTo Failed
    Application.EnableEvents = False
    Application.Calculation = xlCalculationAutomatic
    hits = 0
    Range("A1").Value2 = 3
    Range("C1").Formula = "=B1+1"
    Range("B1").Formula = "=ProbeDoubleInput(A1)"
    Debug.Print "entered", hits, Range("B1").Value2, Range("C1").Value2
    Range("A2").Value2 = 99
    Debug.Print "unrelated", hits
    Range("A1").Value2 = 5
    Debug.Print "changed", hits, Range("B1").Value2, Range("C1").Value2
    Application.Calculation = xlCalculationManual
    Range("A1").Value2 = 6
    Debug.Print "manual", hits, Range("B1").Value2, Range("C1").Value2
    Range("B1").Calculate
    Debug.Print "range", hits, Range("B1").Value2, Range("C1").Value2
    Application.CalculateFull
    Debug.Print "full", hits, Range("B1").Value2, Range("C1").Value2
RestoreSettings:
    On Error GoTo 0
    Application.Calculation = priorCalculation
    Application.EnableEvents = priorEvents
    Exit Sub
Failed:
    Debug.Print "error", Err.Number, Err.Description
    Resume RestoreSettings
End Sub
