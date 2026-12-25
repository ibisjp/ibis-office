Attribute VB_Name = "ProjectRowMajor"
Option Explicit

' Import into a blank disposable workbook in an isolated Excel instance.
' Do not run alongside workbooks with volatile or externally linked formulas.
Private calls As String

Public Function ProbeStepUp(ByVal n As Long) As Long
    calls = calls & CStr(n)
    ProbeStepUp = n + 1
End Function

Public Sub ProjectRowMajorParity()
    Dim priorCalculation As Long, priorEvents As Boolean
    priorCalculation = Application.Calculation
    priorEvents = Application.EnableEvents
    On Error GoTo Failed
    Application.EnableEvents = False
    Application.Calculation = xlCalculationManual
    Range("A1").Value2 = 1
    Range("B1").Formula = "=ProbeStepUp(A1)"
    Range("C1").Formula = "=ProbeStepUp(B1)"
    Range("D1").Formula = "=ProbeStepUp(E1)"
    Range("E1").Formula = "=ProbeStepUp(A1)"
    Application.CalculateFull
    Range("A1").Value2 = 4
    calls = ""
    Range("B1:E1").CalculateRowMajorOrder
    Debug.Print calls, Range("C1").Value2, Range("D1").Value2
    Range("B1:E1").Calculate
    Debug.Print Range("C1").Value2, Range("D1").Value2
RestoreSettings:
    On Error GoTo 0
    Application.Calculation = priorCalculation
    Application.EnableEvents = priorEvents
    Exit Sub
Failed:
    Debug.Print "error", Err.Number, Err.Description
    Resume RestoreSettings
End Sub
