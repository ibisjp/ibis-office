Attribute VB_Name = "WorkbookAutomationProbe"
Option Explicit

' Run with the virtual endpoint printed by ibis-office-com serve.
Public Sub VerifyWorkbookAutomation(ByVal endpoint As String, ByVal expectedNumber As Double, Optional ByVal sheetIndex As Long = 1, Optional ByVal rowIndex As Long = 1, Optional ByVal columnIndex As Long = 1)
    If StrComp(Right$(endpoint, 8), ".ibiscom", vbTextCompare) <> 0 Then
        Err.Raise 5, "WorkbookAutomationProbe", "Use a virtual .ibiscom endpoint"
    End If

    Dim workbookView As Object
    Set workbookView = GetObject(endpoint)
    Dim actual As Variant
    actual = workbookView.ReadCell(sheetIndex, rowIndex, columnIndex)
    If VarType(actual) <> vbDouble Then
        Err.Raise 13, "WorkbookAutomationProbe", "ReadCell did not return Double"
    End If
    If actual <> expectedNumber Then
        Err.Raise 5, "WorkbookAutomationProbe", "Unexpected cached cell value"
    End If
    Debug.Print "ReadCell", sheetIndex, rowIndex, columnIndex, actual, TypeName(actual)
    Set workbookView = Nothing
End Sub
