Attribute VB_Name = "WorksheetValueTextProbe"
Option Explicit

Public Sub VerifyVbaValueStrings()
    Probe 1, "value formula", "=1+1", False
    Probe 2, "value2 formula", "=1+1", True
    Probe 3, "value invalid", "=1+", False
    Probe 4, "value2 invalid", "=1+", True
    Probe 5, "value numeric", "00123", False
    Probe 6, "value2 numeric", "00123", True
    Probe 7, "value date", "2024-01-02", False
    Probe 8, "value2 date", "2024-01-02", True
    Probe 9, "value2 literalfmt", "=1+1", True, "@"
    Probe 10, "value2 apostrophe", "'=1+1", True
    Probe 11, "value2 signed", "+1+1", True
    Probe 12, "value2 spaces", " =1+1", True
    Probe 13, "value2 bool", "TRUE", True
    Probe 14, "value2 error", "#N/A", True
    Probe 15, "value2 equal", "=", True
    Probe 16, "value2 empty", "", True
    Probe 17, "value2 numericfmt", "00123", True, "@"
End Sub

Private Sub Probe(ByVal n As Long, ByVal label As String, ByVal text As String, ByVal extended As Boolean, Optional ByVal format As String = "General")
    Dim destination As Range, observedError As Long
    Set destination = Cells(n, 12)
    destination.Value2 = "before"
    destination.NumberFormat = format
    On Error Resume Next
    If extended Then
        destination.Value2 = text
    Else
        destination.Value = text
    End If
    observedError = Err.Number
    On Error GoTo 0
    Cells(n, 1).Value2 = label & "|" & CStr(destination.Value2) & "|" & CStr(destination.Formula) & "|" & VarType(destination.Value2) & "|" & VarType(destination.Value) & "|" & CStr(destination.HasFormula) & "|" & CStr(destination.NumberFormat) & "|" & observedError
End Sub

Public Sub VerifyVbaArrayValueStrings()
    Dim v(1 To 7, 1 To 2) As Variant
    Dim i As Long
    For i = 1 To 2
        v(1, i) = "=1+1"
        v(2, i) = "00123"
        v(3, i) = "2024-01-02"
        v(4, i) = "'=1+1"
        v(5, i) = "TRUE"
        v(6, i) = ""
        v(7, i) = "+1+1"
    Next i
    Range("K1:K7").NumberFormat = "@"
    Range("J1:K7").Value2 = v
    For i = 1 To 7
        Cells(i, 1).Value2 = "array " & i & "|" & ReadOne(Cells(i, 10)) & "|" & ReadOne(Cells(i, 11))
    Next i
    Range("J9:K9").Value2 = Array("00123", "=1+1")
    Cells(8, 1).Value2 = "onedim|" & ReadOne(Range("J9")) & "|" & ReadOne(Range("K9"))
    Range("J10:K10").Value2 = "before"
    On Error Resume Next
    Range("J10:K10").Value2 = Array("written", "=1+")
    Cells(9, 1).Value2 = "invalid|" & Err.Number & "|" & CStr(Range("J10").Value2) & "|" & CStr(Range("K10").Value2)
End Sub
Private Function ReadOne(ByVal r As Range) As String
    ReadOne = CStr(r.Value2) & "|" & VarType(r.Value2) & "|" & CStr(r.HasFormula) & "|" & CStr(r.NumberFormat)
End Function

Public Sub ProbeRangeDefaultValue()
    Dim target As Range, textValue As Variant
    Set target = Range("B1")
    target.Value2 = True
    Range("A2").Value2 = VarType(32767 - target)
    Range("A3").Value2 = VarType(32767 - Range("B1"))
    target.Value2 = 7
    textValue = "2"
    With ThisWorkbook.Worksheets(1)
        Range("A4").Value2 = (.Range("B1") > textValue)
        Range("A5").Value2 = (target.Value2 > textValue)
    End With
End Sub
