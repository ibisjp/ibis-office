Attribute VB_Name = "WorksheetEventsParityProbe"
Option Explicit

Public Sub PrepareCalculationParity()
    Range("A1") = 2
    Range("B1").Formula = "=A1*2"
End Sub

Public Sub ApplicationCalculationParity()
    Dim previousMode As Long
    previousMode = Application.Calculation
    Application.Calculation = xlCalculationManual
    Range("A1") = 8
    Debug.Print "calculation-mode", Application.Calculation
    Application.Calculate
    Debug.Print "application-calculate", Range("B1").Value2, Range("D1").Value2
    On Error Resume Next
    Application.Calculation = 12345
    Debug.Print "invalid-calculation-mode", Err.Number, Application.Calculation
    Err.Clear
    On Error GoTo 0
    Application.Calculation = previousMode
End Sub

Public Sub WorksheetCalculationParity()
    Dim previousEvents As Boolean
    previousEvents = Application.EnableEvents
    On Error GoTo RestoreEvents

    ActiveSheet.Calculate
    Debug.Print Range("D1").Value2
    Application.EnableEvents = False
    Range("A1") = 7
    ActiveSheet.Calculate
    Debug.Print Range("B1").Value2, Range("D1").Value2

RestoreEvents:
    Application.EnableEvents = previousEvents
    If Err.Number <> 0 Then Debug.Print "event error", Err.Number, Err.Description
End Sub
