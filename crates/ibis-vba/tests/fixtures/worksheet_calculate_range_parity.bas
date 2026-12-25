Attribute VB_Name = "WorksheetCalculateRangeProbe"
Option Explicit

' Run on a new disposable worksheet. This writes A1:E1.
Public Sub WorksheetCalculateRangeParity()
    Dim originalCalculation As XlCalculation
    originalCalculation = Application.Calculation
    On Error GoTo ReportFailure
    Application.Calculation = xlCalculationAutomatic
    Range("A1").Value2 = 1
    Range("B1").Formula = "=C1+1"
    Range("C1").Formula = "=A1+1"
    Range("D1").Formula = "=B1*10"
    Range("E1").Formula = "=C1*2"
    Application.Calculation = xlCalculationManual
    Range("A1").Value2 = 10
    Range("B1").Calculate
    Debug.Print "single", Range("B1").Value2, Range("C1").Value2, Range("D1").Value2
    Range("B1:C1").CalculateRowMajorOrder
    Debug.Print "row-major", Range("B1").Value2, Range("C1").Value2, Range("D1").Value2
    Range("A1").Value2 = 11
    Range("C1,B1,E1").Calculate
    Debug.Print "dependency", Range("B1").Value2, Range("C1").Value2, Range("D1").Value2, Range("E1").Value2
    Application.Calculate
    Debug.Print "workbook", Range("D1").Value2
    Application.Calculation = originalCalculation
    Exit Sub
ReportFailure:
    Debug.Print "error", Err.Number, Err.Description
    Application.Calculation = originalCalculation
End Sub
